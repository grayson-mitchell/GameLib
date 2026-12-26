//! A Windows game launch shows no console window of its own (quick 261227-czv, 99-UAT item 57): which runs ask the
//! game spawner for none, and that a console window the player closes ends the run as a stop, not as a failure.
//! Windows only: the runs are real, of the system's own `cmd.exe`.
#![cfg(windows)]

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::game::spawn::{GameSpawn, GameSpawner, ProcGameSpawner};
use gamelib_launch::runner::call_runner::{call_runner, ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use serde_json::json;

/// The production spawner, noting what each run asked for.
#[derive(Default)]
struct NotingSpawner(Mutex<Vec<bool>>);

impl GameSpawner for NotingSpawner {
    fn spawn(&self, spec: &GameSpawn<'_>) -> std::io::Result<gamelib_proc::GameHandle> {
        lock(&self.0).push(spec.hide_console);
        ProcGameSpawner.spawn(spec)
    }
}

fn system32() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").expect("SystemRoot")).join("System32")
}

/// Runs `cmd.exe /c exit <code>` as a game of `runner`; answers the result and whether its console was hidden.
fn run(runner: &str, code: i32, game_program: Option<PathBuf>) -> (ExecResult, bool) {
    let mut args: RunnerCallArgs = serde_json::from_value(json!({
        "commandParts": ["/d", "/c", "exit", code.to_string()],
        "runner": { "name": runner, "bin": "cmd.exe", "dir": system32(), "logPrefix": "Backend" },
        "abortId": "console-window",
        "spawnClass": "game",
        "skipErrorHandler": true,
    }))
    .expect("a call");
    args.game_program = game_program;
    let rig = Rig::new();
    let spawner = Arc::new(NotingSpawner::default());
    let ctx = rig
        .launch_ctx(
            Platform::Windows,
            Arc::new(CaseRunner::new(Vec::new())),
            Arc::new(RecordingLog::new()),
        )
        .with_game_spawner(spawner.clone());
    let host = RunnerHost {
        env: rig.pinned_env(),
        path: String::new(),
    };
    let result = runtime().block_on(call_runner(&ctx, args, &host, Arc::new(NullSink)));
    let hidden = lock(&spawner.0).clone();
    assert_eq!(hidden.len(), 1, "one spawn");
    (result, hidden[0])
}

#[test]
fn a_store_launch_hides_its_console_unless_the_game_is_a_console_program() {
    let console_game = system32().join("cmd.exe");
    let gui_game = system32().join("notepad.exe");
    for runner in ["gog", "legendary", "nile"] {
        assert!(run(runner, 0, None).1, "{runner}: unknown game");
        assert!(run(runner, 0, Some(gui_game.clone())).1, "{runner}: GUI");
        assert!(
            !run(runner, 0, Some(console_game.clone())).1,
            "{runner}: console"
        );
    }
    // A sideloaded game is the runner itself.
    assert!(!run("sideload", 0, None).1);
}

#[test]
fn a_closed_console_window_is_a_stop_and_another_exit_code_an_error() {
    let (closed, _) = run("gog", -1073741510, None);
    assert_eq!((closed.abort, closed.error), (Some(true), None));
    let (failed, _) = run("gog", 3, None);
    assert_eq!(failed.abort, None);
    assert_eq!(failed.error.as_deref(), Some("Process exited with code 3"));
}
