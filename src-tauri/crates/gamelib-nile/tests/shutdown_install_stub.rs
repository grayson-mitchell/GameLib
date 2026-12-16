//! The process-wide shutdown token ends an install in flight and leaves no orphan and no install state (92.2-18, T-92.2-32, D-17).
//!
//! `SpecProcRunner` (what the runner spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be
//! reset, so this is the only test of this binary. The test holds a real `gamelib-nile-stub` install in flight (`NILE_STUB_HANG=1`
//! after the real install transcript has printed), begins the exit drain the way `run_exit` does (`drain` with the budget's drain
//! share), and proves from outside that the op answered `shutdown` inside the bound, every registrant (the op's, the runner's) was
//! released in time, the child process is gone, and nothing was written: no install state and no store write. Once shutdown has
//! begun an op starts no work at all.
#![cfg(feature = "harness")]

mod replay;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_nile::dispatch;
use gamelib_nile::library;
use gamelib_nile::runner::CallRunnerSeam;
use gamelib_nile::testing::golden_cases;
use serde_json::{json, Value};

use replay::*;

const STUB: &str = env!("CARGO_BIN_EXE_gamelib-nile-stub");

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_an_install_in_flight_ends_with_the_token_and_leaves_no_orphan() {
    let cases = golden_cases("install");
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == "install-real--darwin")
        .expect("the tracer golden is on disk");
    let case = json!({
        "case": "shutdown-install",
        "platform": "linux",
        "input": { "seed": golden["input"]["seed"].clone() },
        "delivered": golden["delivered"].clone(),
    });
    let mut w = world_with(
        "shutdown-install",
        &case,
        Script {
            replies: Vec::new(),
            answers: Vec::new(),
            max_workers: None,
            no_dialogs: false,
        },
        global().clone(),
    )
    .expect("the world is built");
    // The user's alternative nile: the stub.
    std::fs::write(
        w.ctx.paths.app_folder.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altNileBin": STUB } }).to_string(),
    )
    .unwrap();
    w.ctx = w
        .ctx
        .clone()
        .with_runner(Arc::new(CallRunnerSeam::new(w.ctx.launch.clone())));

    // The real install transcript, printed whole, then the child never exits.
    let dir = tempfile::tempdir().unwrap();
    let chunks: Vec<Value> = delivered_chunks(&case, 0)
        .into_iter()
        .map(|(pipe, text)| {
            json!({
                "pipe": if pipe == gamelib_core::process::Pipe::Stdout { "stdout" } else { "stderr" },
                "text": text,
                "delayMs": 1,
            })
        })
        .collect();
    let script = dir.path().join("script.json");
    std::fs::write(&script, json!({ "chunks": chunks, "code": 0 }).to_string()).unwrap();
    let spawns = dir.path().join("spawns.txt");
    let mut env = serde_json::Map::new();
    for key in ["PATH", "SystemRoot"] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_string(), json!(value));
        }
    }
    env.insert("NILE_STUB_SCRIPT".into(), json!(script.to_string_lossy()));
    env.insert("NILE_STUB_SPAWNS".into(), json!(spawns.to_string_lossy()));
    env.insert("NILE_STUB_HANG".into(), json!("1"));
    let host = json!({ "env": env, "path": "" });
    let args = [
        json!({
            "appName": APP,
            "path": w.roots.home.join("Games").to_string_lossy(),
            "platformToInstall": "Windows",
        }),
        host,
    ];
    let spawned = || -> Vec<u32> {
        std::fs::read_to_string(&spawns)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    };

    let install = dispatch("nile_install", &args, &w.ctx);
    let driver = async {
        let waited = Instant::now();
        while spawned().is_empty() {
            assert!(
                waited.elapsed() < Duration::from_secs(30),
                "the stub never started"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = spawned()[0];
        assert!(
            gamelib_proc::probe::is_alive(pid),
            "the stub is not running before the exit"
        );
        let started = Instant::now();
        // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
        let still_held =
            tokio::task::spawn_blocking(|| global().drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (pid, still_held, started.elapsed())
    };
    let (answer, (pid, still_held, elapsed)) = tokio::join!(install, driver);

    assert_eq!(answer, Err("nile_install:shutdown".to_string()));
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");
    // No orphan: the helper's process is gone once the exit drain finished.
    let waited = Instant::now();
    while gamelib_proc::probe::is_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the stub (pid {pid}) outlived the shutdown"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // No install state: nile's record of the game was never written, and no store changed.
    assert!(library::installed_records(&w.ctx).is_empty());
    assert!(w.writes.seen.lock().unwrap().is_empty());

    // Once shutdown has begun an op starts no work at all: no second spawn.
    let late = dispatch("nile_install", &args, &w.ctx).await;
    assert_eq!(late, Err("nile_install:shutdown".to_string()));
    assert_eq!(spawned().len(), 1);
}
