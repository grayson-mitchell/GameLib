//! The process-wide shutdown token ends an install in flight and leaves no orphan (91-14, T-91-31, D-17).
//!
//! `SpecProcRunner` (what the runner spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled token
//! cannot be reset, so this is the only test of this binary (the same reason as `shutdown_stub.rs`; the install tests
//! that need a live process are in `flows_stub.rs`). The test holds a real `gamelib-legendary-stub` install in flight,
//! begins the exit drain the way `run_exit` does, and proves from outside that `legendary_install` answered inside the
//! drain bound, every registrant (the op's, the runner's) was released in time, and the stub process no longer exists.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_legendary::testing::fixtures_root;
use gamelib_legendary::{dispatch, library, stores};
use serde_json::json;

/// The real install transcript's chunks, then held until killed.
fn held_install_case(dir: &Path) -> PathBuf {
    let case = dir.join("held-install");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("install-capture-title").join("chunks.json"),
        case.join("chunks.json"),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

#[tokio::test]
async fn shutdown_an_install_in_flight_ends_with_the_token_and_leaves_no_orphan() {
    let rig = Rig::with_shutdown(global().clone());
    // The capture title is in the library and its install info is cached, so the install is the only spawn.
    let seed = fixtures_root()
        .join("golden")
        .join("flows")
        .join("seed")
        .join("game")
        .join("metadata");
    let metadata = rig.ctx.paths.metadata_dir.clone();
    std::fs::create_dir_all(&metadata).unwrap();
    for entry in std::fs::read_dir(&seed).unwrap().filter_map(Result::ok) {
        std::fs::copy(entry.path(), metadata.join(entry.file_name())).unwrap();
    }
    stores::set_install_info(&rig.ctx, APP, stdout_json("info-json-installed").into()).unwrap();
    library::init(&rig.ctx);
    let case = held_install_case(rig.tmp.path());
    let args = [
        json!({
            "appName": APP,
            "path": rig.home.root().join("Games").to_string_lossy(),
            "platformToInstall": "Windows",
        }),
        rig.host(&case),
    ];

    let install = dispatch("legendary_install", &args, &rig.ctx);
    let driver = async {
        let waited = Instant::now();
        while rig.spawn_count() < 1 {
            assert!(
                waited.elapsed() < Duration::from_secs(30),
                "the stub never started"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = rig.spawned_pids()[0];
        assert!(pid_alive(pid), "the stub is not running before the exit");
        let started = Instant::now();
        // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
        let still_held =
            tokio::task::spawn_blocking(|| global().drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (pid, still_held, started.elapsed())
    };
    let (answer, (pid, still_held, elapsed)) = tokio::join!(install, driver);

    assert_eq!(answer, Err("legendary_install:shutdown".to_string()));
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");
    // No orphan: the helper's process is gone once the exit drain finished.
    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the stub (pid {pid}) outlived the shutdown"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Once shutdown has begun an op starts no work at all: no second spawn.
    let late = dispatch("legendary_install", &args, &rig.ctx).await;
    assert_eq!(late, Err("legendary_install:shutdown".to_string()));
    assert_eq!(rig.spawn_count(), 1);
}
