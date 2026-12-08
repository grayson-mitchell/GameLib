//! The process-wide shutdown token ends a wine step started through the production seam and leaves no
//! orphan (95.1-03, T-95.1-03, T-95.1-04, SC2 seam half).
//!
//! `ProcWineRunner` runs gamelib-wine's `run_wine_command`, which spawns through gamelib-proc's `SpecProcRunner`
//! (helper class); that runner watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be
//! reset, so this is the only test of this binary (the `gamelib-legendary` `shutdown_stub.rs` shape). The wine
//! context's shutdown is the global one, as in the shell. The test holds a real long child in flight under a
//! held `steambridge` registrant (as `ops::dispatch` does), begins the exit drain the way `run_exit` does
//! (`drain` with the budget's drain share), and proves from outside that the drain returned inside the bound
//! with nothing still held, the runner answered `cancelled`, and the child process no longer exists.
//!
//! The stand-in wine is `/bin/sleep` as a `crossover` installation: `valid_wine` checks that the binary
//! exists, and the prefix check is skipped, so the step runs `sleep <marker>`. 95.1-16 upgrades this binary to
//! drive the whole op.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::ports::WineRunner;
use gamelib_steambridge::prod::ProcWineRunner;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::json;

/// A sleep length no other process on the machine uses, so a `pgrep -f` on it finds this child only.
const MARKER: &str = "61.7391";

fn wine_ctx(root: &Path) -> Arc<WineCtx> {
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        global().clone(),
    )
    // The production spawn seam: gamelib-proc, helper class.
    .with_proc(Arc::new(SpecProcRunner));
    Arc::new(WineCtx::new(Arc::new(engine), root.join("runtime")))
}

/// The pid of the one process running `sleep MARKER`, polled for at most `limit`.
fn find_child(limit: Duration) -> Option<u32> {
    let started = Instant::now();
    while started.elapsed() < limit {
        let out = Command::new("pgrep")
            .args(["-f", &format!("sleep {MARKER}")])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pid) = text.lines().find_map(|l| l.trim().parse::<u32>().ok()) {
            return Some(pid);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Whether process `pid` exists (a zombie counts: the runner reaps its child before it answers).
fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[test]
fn shutdown_a_held_wine_step_ends_with_the_token_and_leaves_no_orphan() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let ctx = wine_ctx(&root);
    let runner = ProcWineRunner::new(
        {
            let ctx = ctx.clone();
            move || Some(ctx.clone())
        },
        WineHost::default,
    );
    let command = json!({
        "gameSettings": {
            "winePrefix": root.join("prefix").to_string_lossy(),
            "wineVersion": { "bin": "/bin/sleep", "name": "stand-in", "type": "crossover" },
        },
        "commandParts": [MARKER],
        "skipPrefixCheckIKnowWhatImDoing": true,
    });

    // The op's thread: holds the `steambridge` registrant for the whole step, as `ops::dispatch` does, and
    // runs a long bound so only the cancel can end it.
    let op = std::thread::spawn(move || {
        let _registrant = global().register("steambridge");
        runner.run(&command, Duration::from_secs(300), &CancelToken::new())
    });

    let pid = find_child(Duration::from_secs(30)).expect("the wine step never started");
    assert!(pid_alive(pid), "the child is not running before the exit");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let still_held = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();

    let outcome = op.join().expect("the op thread");
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");
    assert!(outcome.cancelled, "the step was not reported cancelled");
    assert!(!outcome.timed_out, "the step was reported timed out");

    // No orphan: the child is gone once the exit drain finished.
    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the child (pid {pid}) outlived the shutdown"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
