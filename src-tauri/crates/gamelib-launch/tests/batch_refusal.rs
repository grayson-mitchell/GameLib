//! The direct Windows path refuses a batch file the way Node does (88.2-14, T-88.2-20): Node 18.20.2 and later (the
//! project needs 22) will not start a `.bat` or `.cmd` without a shell and throws `spawn EINVAL`, where
//! Rust's std would run it through cmd.exe and its argument rules. `windows_quoting.rs` proves the Node side on the
//! Windows leg; this file proves the Rust side on every host, by running the op as a Windows context over the
//! scripted spawn seam, so a refusal is told from a spawn by the seam's record. Since quick 261204-qmr a refusal
//! also writes an explanation, which names the batch file by its file name, to the general log and the caller's
//! writers, and this file asserts it.

mod common;

use std::sync::Arc;

use common::*;
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::runner::call_runner::{
    batch_refusal_explanation, call_runner, ExecResult, RunnerCallArgs, RunnerHost,
};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use serde_json::json;

fn call(bin: &str, parts: &[&str], class: &str) -> RunnerCallArgs {
    serde_json::from_value(json!({
        "commandParts": parts,
        "runner": { "name": "sideload", "bin": bin, "dir": "C:\\Games", "logPrefix": "Sideload" },
        "abortId": "batch-test",
        "spawnClass": class,
        "skipErrorHandler": true,
    }))
    .expect("a call")
}

/// [`call`], plus one caller's writer: the game's launch log.
fn call_logged(bin: &str, parts: &[&str], class: &str) -> RunnerCallArgs {
    serde_json::from_value(json!({
        "commandParts": parts,
        "runner": { "name": "sideload", "bin": bin, "dir": "C:\\Games", "logPrefix": "Sideload" },
        "abortId": "batch-test",
        "spawnClass": class,
        "skipErrorHandler": true,
        "logTargets": [
            {
                "target": { "kind": "game", "appName": "sideload-app", "runner": "sideload", "type": "launch" },
                "rotate": true,
            }
        ],
    }))
    .expect("a call")
}

/// Whether the batch-file explanation reached the general log or any of the caller's writers.
fn mentions_batch_explanation(sink: &RecordingLogSink) -> bool {
    const PHRASE: &str = "batch-file launch targets";
    let in_general = lock(&sink.general)
        .iter()
        .any(|(_, _, msg)| msg.contains(PHRASE));
    let in_frames = lock(&sink.frames).iter().any(|frame| {
        frame["line"]["message"]
            .as_str()
            .is_some_and(|msg| msg.contains(PHRASE))
    });
    in_general || in_frames
}

/// Runs `args` as a Windows context; answers the result and how many spawns the seam saw.
fn run(platform: Platform, path: &str, args: RunnerCallArgs) -> (ExecResult, usize) {
    let (result, spawns, _sink) = run_logged(platform, path, args);
    (result, spawns)
}

/// [`run`], also answering the log sink, so a test can read what the run wrote to the logs.
fn run_logged(
    platform: Platform,
    path: &str,
    args: RunnerCallArgs,
) -> (ExecResult, usize, Arc<RecordingLogSink>) {
    let rig = Rig::new();
    let runner = Arc::new(CaseRunner::new(vec![Step::default()]));
    let sink = Arc::new(RecordingLogSink::default());
    let ctx = rig
        .launch_ctx(platform, runner.clone(), Arc::new(RecordingLog::new()))
        .with_log_sink(sink.clone());
    let host = RunnerHost {
        env: rig.pinned_env(),
        path: path.to_string(),
    };
    let result = runtime().block_on(call_runner(&ctx, args, &host, Arc::new(NullSink)));
    let spawns = lock(&runner.specs).len();
    (result, spawns, sink)
}

#[test]
fn a_batch_file_is_refused_with_nodes_text_and_never_spawned() {
    for bin in ["echo.bat", "echo.cmd", "ECHO.BAT", "Setup.Cmd"] {
        let (result, spawns) = run(Platform::Windows, "", call(bin, &["a b", "c"], "helper"));
        assert_eq!(result.error.as_deref(), Some("spawn EINVAL"), "{bin}");
        assert_eq!(result.stderr, "spawn EINVAL");
        assert_eq!(result.abort, None, "a refusal is an error, not an abort");
        assert_eq!(spawns, 0, "{bin} reached the spawn seam");
    }
}

#[test]
fn a_batch_file_is_refused_for_a_game_run_too() {
    let (result, spawns) = run(Platform::Windows, "", call("run.cmd", &[], "game"));
    assert_eq!(result.error.as_deref(), Some("spawn EINVAL"));
    assert_eq!(spawns, 0);
}

#[test]
fn an_executable_is_not_refused() {
    let (result, spawns, sink) = run_logged(
        Platform::Windows,
        "",
        call_logged("echo.exe", &["x"], "helper"),
    );
    assert_eq!(spawns, 1);
    assert!(result.error.is_none(), "{result:?}");
    assert!(!mentions_batch_explanation(&sink));
}

#[test]
fn only_windows_refuses() {
    // Off Windows a `.bat` is a file with an odd name, never a batch file: no refusal.
    let (result, spawns, sink) =
        run_logged(Platform::Linux, "", call_logged("echo.bat", &[], "helper"));
    assert_eq!(spawns, 1);
    assert!(result.error.is_none(), "{result:?}");
    assert!(!mentions_batch_explanation(&sink));
}

#[test]
fn the_powershell_form_runs_a_batch_file_so_it_is_not_refused() {
    // `Start-Process` starts a batch file; the program here is `powershell`, with the batch file in its argument
    // string. The probe looks for `powershell.exe` in the host's `PATH`.
    let dir = Rig::new();
    let bin = dir.root().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("powershell.exe"), b"").unwrap();
    let path = bin.to_string_lossy().into_owned();
    let (result, spawns, sink) = run_logged(
        Platform::Windows,
        &path,
        call_logged("echo.bat", &["x"], "helper"),
    );
    assert_eq!(spawns, 1, "{result:?}");
    assert!(result.error.is_none(), "{result:?}");
    assert!(!mentions_batch_explanation(&sink));
}

#[test]
fn a_refused_batch_file_is_explained_in_the_general_log() {
    for (bin, name) in [
        ("echo.bat", "echo.bat"),
        ("ECHO.BAT", "ECHO.BAT"),
        ("Setup.Cmd", "Setup.Cmd"),
        ("D:\\Users\\alice\\Tools\\Setup.Cmd", "Setup.Cmd"),
    ] {
        let (result, spawns, sink) =
            run_logged(Platform::Windows, "", call(bin, &["a b"], "helper"));
        assert_eq!(result.error.as_deref(), Some("spawn EINVAL"), "{bin}");
        assert_eq!(result.stderr, "spawn EINVAL", "{bin}");
        assert_eq!(result.abort, None, "{bin}");
        assert_eq!(spawns, 0, "{bin} reached the spawn seam");

        let general = lock(&sink.general).clone();
        let explanation = batch_refusal_explanation(bin);
        let at: Vec<usize> = general
            .iter()
            .enumerate()
            .filter(|(_, (_, _, msg))| *msg == explanation)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(at.len(), 1, "{bin}: {general:?}");
        let (level, _, msg) = &general[at[0]];
        assert_eq!(*level, Level::Error, "{bin}");
        assert!(msg.contains(&format!("\"{name}\"")), "{msg}");
        assert!(msg.contains("batch-file launch targets"), "{msg}");
        assert!(
            msg.contains("not supported on the direct launch path"),
            "{msg}"
        );
        assert!(!msg.contains("alice") && !msg.contains("Tools"), "{msg}");

        let (_, _, next) = general
            .get(at[0] + 1)
            .expect("the error line follows the explanation");
        assert!(next.starts_with("Error running command"), "{next}");
        assert!(next.ends_with(": spawn EINVAL"), "{next}");
    }
}

#[test]
fn a_refused_batch_file_is_explained_in_the_callers_log_too() {
    let (result, spawns, sink) =
        run_logged(Platform::Windows, "", call_logged("run.cmd", &[], "game"));
    assert_eq!(result.error.as_deref(), Some("spawn EINVAL"));
    assert_eq!(spawns, 0);

    let frames = lock(&sink.frames).clone();
    let explanation = batch_refusal_explanation("run.cmd");
    let explained: Vec<&serde_json::Value> = frames
        .iter()
        .filter(|frame| frame["line"]["message"].as_str() == Some(explanation.as_str()))
        .collect();
    assert_eq!(explained.len(), 1, "{frames:#?}");
    let frame = explained[0];
    assert_eq!(frame["line"]["level"], "ERROR");
    assert_eq!(frame["target"]["kind"], "game");
    assert_eq!(
        frames.last(),
        Some(frame),
        "the explanation is the last frame"
    );
}
