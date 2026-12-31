//! The production runner seam end to end (92.2-15, D-02, D-17): a nile command run by the crate through
//! `CallRunnerSeam` (so `gamelib_launch::runner::call_runner` over a `SpawnClass::Helper` child) against
//! `gamelib-nile-stub`, the stand-in binary that replays a script.
//!
//! The stub is the user's alternative binary (`altNileBin` of the global settings, the way a real user points GameLib
//! at their own nile), so the crate resolves it exactly as it resolves the real one. The script it replays and the
//! files it writes reach it through the runner host's environment, which is the environment a real child inherits.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Mutex};

use common::*;
use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_nile::command::{NileCommand, Secret};
use gamelib_nile::dispatch;
use gamelib_nile::library;
use gamelib_nile::runner::{run_nile, RunError, RunOptions};
use gamelib_nile::testing::load_transcript_named;
use serde_json::json;

/// The trimmed stdout of the real `version` transcript: what the op answers.
fn version_answer() -> String {
    load_transcript_named("version")
        .pipe_text(Pipe::Stdout)
        .trim()
        .to_string()
}

/// The version transcript as the stub replays it: one stdout chunk, exit 0.
fn version_script(rig: &Rig) -> std::path::PathBuf {
    let transcript = load_transcript_named("version");
    scripted(
        rig.tmp.path(),
        "version",
        &transcript.pipe_text(Pipe::Stdout),
        &transcript.pipe_text(Pipe::Stderr),
        0,
    )
}

fn runner_host(rig: &Rig, script: &std::path::Path) -> RunnerHost {
    serde_json::from_value(rig.host(script)).unwrap()
}

/// The tracer: `nile_version` runs the stub through `run_nile` and `CallRunnerSeam` and answers what the real
/// transcript printed.
#[tokio::test]
async fn nile_version_runs_the_stub_through_the_production_seam() {
    let rig = Rig::new();
    let script = version_script(&rig);

    let answer = dispatch("nile_version", &[rig.host(&script)], &rig.ctx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, json!(version_answer()));
    assert_eq!(answer, json!("1.2.0 Robert Speedwagon"));
    // The stub saw the argv `runRunnerCommand` sends and the config folder of the context as `NILE_CONFIG_PATH`
    // (the parent of nile's own config folder: nile appends `nile` to it, D-02).
    let record = rig.recorded();
    assert_eq!(record["argv"], json!(["--version"]));
    assert_eq!(
        record["nileConfigPath"],
        json!(rig.ctx.paths.config_dir.to_string_lossy())
    );
    assert_eq!(rig.spawn_count(), 1);
}

/// The caller's own variables reach the child, and `NILE_CONFIG_PATH` replaces one the caller set (the TS assigns
/// the key last).
#[tokio::test]
async fn the_config_path_is_the_contexts_even_when_the_caller_sets_one() {
    let rig = Rig::new();
    let script = version_script(&rig);
    let options = RunOptions {
        env: vec![("NILE_CONFIG_PATH".to_string(), "/elsewhere".to_string())],
        ..RunOptions::default()
    };
    run_nile(
        &rig.ctx,
        &NileCommand::Version,
        options,
        &runner_host(&rig, &script),
        Arc::new(NullSink),
    )
    .await
    .expect("the run started");
    assert_eq!(
        rig.recorded()["nileConfigPath"],
        json!(rig.ctx.paths.config_dir.to_string_lossy())
    );
}

/// No `altNileBin` and no bundled binary: the op answers `invalid` (the TS `getNileVersion` did on an error) and the
/// run reports the resolver's fixed text, never a path.
#[tokio::test]
async fn nile_version_without_a_binary_answers_invalid() {
    let rig = Rig::without_binary();
    let script = version_script(&rig);

    let answer = dispatch("nile_version", &[rig.host(&script)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(answer, json!("invalid"));
    assert_eq!(rig.spawn_count(), 0, "nothing was spawned");

    let err = run_nile(
        &rig.ctx,
        &NileCommand::Version,
        RunOptions::default(),
        &runner_host(&rig, &script),
        Arc::new(NullSink),
    )
    .await
    .unwrap_err();
    assert_eq!(err, RunError::Binary("runner binary not found".to_string()));
    assert!(!err.text().contains('/'), "{}", err.text());
}

/// A failing `nile_version` (the stub exits non-zero) answers `invalid` too.
#[tokio::test]
async fn nile_version_of_a_failing_run_answers_invalid() {
    let rig = Rig::new();
    let script = scripted(rig.tmp.path(), "failing", "", "boom\n", 3);

    let answer = dispatch("nile_version", &[rig.host(&script)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(answer, json!("invalid"));
    assert_eq!(rig.spawn_count(), 1, "the run did start");
}

/// Keeps what a run's caller is handed.
#[derive(Default)]
struct Printed {
    text: Mutex<String>,
}

impl OutputSink for Printed {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_str(text);
    }
}

/// T-92.2-31: a failed `auth` run that printed its PKCE login data and a `register` run whose code, verifier, serial
/// and client id are on the argv, and which printed Amazon's reply, put none of those literals in a log line or the
/// result's `error`. The argv redaction follows the command, and the seam's runner log takes no output at all
/// (quick 261229-c3i), so the caller passes neither.
#[tokio::test]
async fn a_failed_auth_run_leaks_no_login_data_and_no_register_values() {
    let (rig, log) = Rig::logged();
    let login_data = scripted(
        rig.tmp.path(),
        "login-data",
        "{\"url\":\"https://example.invalid/PLANTED-url\",\"client_id\":\"client-PLANTED-1\",\
         \"code_verifier\":\"verifier-PLANTED-2\",\"serial\":\"serial-PLANTED-3\"}\n",
        "",
        1,
    );
    let printed_auth = Arc::new(Printed::default());
    let auth = run_nile(
        &rig.ctx,
        &NileCommand::LoginData,
        RunOptions::default(),
        &runner_host(&rig, &login_data),
        printed_auth.clone(),
    )
    .await
    .expect("the run started");
    assert!(auth.error.is_some(), "the stub exited 1");

    let register_script = scripted(
        rig.tmp.path(),
        "register",
        "",
        "[API] ERROR: {'access_token': 'Atna|PLANTED-8', 'customer_info': {'user_id': \
         'amzn1.account.PLANTED-9', 'given_name': 'PLANTED-name'}}\n",
        1,
    );
    let printed_register = Arc::new(Printed::default());
    let registered = run_nile(
        &rig.ctx,
        &NileCommand::Register {
            code: Secret::new("code-PLANTED-4"),
            code_verifier: Secret::new("verifier-PLANTED-5"),
            serial: Secret::new("serial-PLANTED-6"),
            client_id: Secret::new("client-PLANTED-7"),
        },
        RunOptions::default(),
        &runner_host(&rig, &register_script),
        printed_register.clone(),
    )
    .await
    .expect("the run started");
    assert!(registered.error.is_some(), "the stub exited 1");
    // The stub did receive the values (the run is real), so the redaction below is not vacuous.
    let argv = rig.recorded()["argv"].to_string();
    for planted in [
        "code-PLANTED-4",
        "verifier-PLANTED-5",
        "serial-PLANTED-6",
        "client-PLANTED-7",
    ] {
        assert!(argv.contains(planted), "{planted} never reached the child");
    }

    // Each stub run did print its planted text, so the check below is not vacuous.
    for (printed, planted) in [
        (&printed_auth, "verifier-PLANTED-2"),
        (&printed_register, "Atna|PLANTED-8"),
    ] {
        let text = printed.text.lock().unwrap_or_else(|e| e.into_inner());
        assert!(text.contains(planted), "{planted} was not printed: {text}");
    }
    // The runner log holds each run's command line, and how each run ended.
    let lines = log.all().join("\n");
    let runner: Vec<String> = log
        .all()
        .into_iter()
        .filter(|line| line.contains("target: Runner(Nile)"))
        .collect();
    let runner = runner.join("\n");
    for expected in ["auth --login", "register --code <redacted>"] {
        assert!(runner.contains(expected), "{expected} missing: {runner}");
    }
    assert_eq!(
        runner.matches("Process exited with code 1").count(),
        2,
        "{runner}"
    );
    for planted in [
        "PLANTED-url",
        "client-PLANTED-1",
        "verifier-PLANTED-2",
        "serial-PLANTED-3",
        "code-PLANTED-4",
        "verifier-PLANTED-5",
        "serial-PLANTED-6",
        "client-PLANTED-7",
        "PLANTED-8",
        "PLANTED-9",
        "PLANTED-name",
    ] {
        assert!(!lines.contains(planted), "{planted} reached a log: {lines}");
        for result in [&auth, &registered] {
            assert!(
                !result
                    .error
                    .as_deref()
                    .unwrap_or_default()
                    .contains(planted),
                "{planted} reached the error"
            );
        }
    }
}

/// The failure signal of a nile run is its exit status (92.2-15, carry-forward from 92.2-13): a run that exits 0 and
/// prints an `ERROR [...]` line is handed back without an error, as `golden/install` `install-error-line` pins it
/// (`status: done`), while a non-zero exit is an error. The runner adds no reading of its own to the line; the one flow
/// that reads an ERROR line (`importGame`, `ERROR [IMPORT]`) does so from the text the run returns.
#[tokio::test]
async fn an_error_line_on_an_exit_zero_run_is_not_a_failure_but_a_non_zero_exit_is() {
    let rig = Rig::new();
    let command = NileCommand::Install {
        base_path: "/games".to_string(),
        max_workers: None,
        app: "oracle-app-0001".to_string(),
    };
    let line = "ERROR [DOWNLOAD]:\tsynthetic: one file failed\n";

    let clean = scripted(rig.tmp.path(), "error-line-clean-exit", "", line, 0);
    let ok = run_nile(
        &rig.ctx,
        &command,
        RunOptions::default(),
        &runner_host(&rig, &clean),
        Arc::new(NullSink),
    )
    .await
    .expect("the run started");
    assert_eq!(ok.error, None, "the exit status is the failure signal");
    assert!(ok.stderr.contains("ERROR [DOWNLOAD]"), "{:?}", ok.stderr);

    let failed = scripted(rig.tmp.path(), "error-line-bad-exit", "", line, 1);
    let bad = run_nile(
        &rig.ctx,
        &command,
        RunOptions::default(),
        &runner_host(&rig, &failed),
        Arc::new(NullSink),
    )
    .await
    .expect("the run started");
    assert_eq!(bad.error.as_deref(), Some("Process exited with code 1"));
}

/// A launch names the program nile starts (`fuel.json`'s `Main.Command`), which decides whether a Windows launch keeps
/// its console window (quick 261227-czv); no other command names one, and a game without the file names none.
#[tokio::test]
async fn a_launch_names_the_games_own_program() {
    let rig = Rig::new();
    let game = rig.tmp.path().join("game");
    std::fs::create_dir_all(&game).unwrap();
    let entry =
        json!({ "app_name": "amzn.x", "install": { "install_path": game.to_string_lossy() } });
    rig.ctx
        .library()
        .lock()
        .library
        .insert("amzn.x".to_string(), serde_json::from_value(entry).unwrap());
    let program = |command: &NileCommand| {
        gamelib_nile::runner::call_args(&rig.ctx, command, RunOptions::default())
            .unwrap()
            .game_program
    };
    let launch = NileCommand::Launch {
        argv: vec!["launch".into(), "amzn.x".into()],
        app: "amzn.x".into(),
        title: "X".into(),
    };
    assert_eq!(program(&launch), None);
    std::fs::write(
        game.join("fuel.json"),
        "{ // the publisher's\n \"Main\": { \"Command\": \"bin/x.exe\" } }",
    )
    .unwrap();
    assert_eq!(program(&launch), Some(game.join("bin/x.exe")));
    assert_eq!(program(&NileCommand::Version), None);
}

/// What nile 1.2.0 prints when a server's certificate is refused (seen live, cut to the lines that matter).
const CERTIFICATE_TRACEBACK: &str = "Traceback (most recent call last):\n  File \"urllib3/connectionpool.py\", line 1, in _make_request\nssl.SSLCertVerificationError: [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1131)\n\nDuring handling of the above exception, another exception occurred:\n\nTraceback (most recent call last):\n  File \"nile/cli.py\", line 1, in <module>\nrequests.exceptions.SSLError: HTTPSConnectionPool(host='gaming.amazon.com', port=443): Max retries exceeded with url: /api/distribution/v2/public (Caused by SSLError(SSLCertVerificationError(1, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1131)')))\n";

/// Puts one game into nile's library: a game the library does not know never runs nile.
fn seed_game(rig: &Rig, app: &str) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(
        &rig.ctx.paths.library_json,
        json!([{ "product": { "id": app, "title": "Oracle Game" } }]).to_string(),
    )
    .unwrap();
    library::reload(&rig.ctx);
}

/// `nile_install_info` over a stub that prints `stdout` and `stderr` and exits with `code`: the answer, and every
/// line the run logged.
async fn install_info(
    stdout: &str,
    stderr: &str,
    code: i64,
) -> (Result<serde_json::Value, String>, String) {
    let (rig, log) = Rig::logged();
    seed_game(&rig, "oracle-app-0001");
    let script = scripted(rig.tmp.path(), "install-info", stdout, stderr, code);
    let answer = dispatch(
        "nile_install_info",
        &[json!("oracle-app-0001"), rig.host(&script)],
        &rig.ctx,
    )
    .await;
    assert_eq!(rig.spawn_count(), 1, "nile ran");
    (answer, log.all().join("\n"))
}

/// Quick 261231-dm2: a run that gave no answer and printed a refused certificate answers the fixed word, and none of
/// nile's text reaches a log line.
#[tokio::test]
async fn an_install_info_run_refused_for_a_certificate_answers_the_fixed_word() {
    let (answer, lines) = install_info("", CERTIFICATE_TRACEBACK, 1).await;
    assert_eq!(
        answer,
        Err("nile_install_info:certificate-rejected".to_string())
    );
    for text in [
        "CERTIFICATE_VERIFY_FAILED",
        "gaming.amazon.com",
        "Max retries",
    ] {
        assert!(!lines.contains(text), "{text} reached a log: {lines}");
    }
}

#[tokio::test]
async fn any_other_failed_install_info_run_answers_bad_output() {
    let traceback = "Traceback (most recent call last):\n  File \"nile/cli.py\", line 1, in <module>\nKeyError: 'download_size'\n";
    let (answer, _) = install_info("", traceback, 1).await;
    assert_eq!(answer, Err("nile_install_info:bad-output".to_string()));
}

/// The certificate line is read only when the run gave no usable answer.
#[tokio::test]
async fn an_install_info_answer_wins_over_a_certificate_line() {
    let (answer, _) = install_info("{\"download_size\": 5}\n", CERTIFICATE_TRACEBACK, 0).await;
    let info = answer.expect("the answer nile printed");
    assert_eq!(info["manifest"]["download_size"], json!(5));
}
