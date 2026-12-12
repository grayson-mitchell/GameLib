//! The process-wide shutdown token ends an in-flight `gogdl auth` and leaves no orphan (92-15, T-92-74, D-17).
//!
//! The credential fetch is a spawned task holding a `gog-credentials` registrant. `SpecProcRunner` (what the runner
//! spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be reset, so this is the
//! only test of this binary: after it, the process refuses to start a run. The test holds a real `gamelib-gog-stub`
//! run in flight under two waiters, begins the exit drain the way `run_exit` does (`drain` with the budget's drain
//! share) and proves from outside that both waiters were answered (no credentials, `unknown`), every registrant (the
//! fetch's and the runner's) was released in time, and the stub process no longer exists.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_gog::auth::credentials::get_with_verdict;
use gamelib_gog::auth::probe::ProbeVerdict;
use gamelib_gog::dispatch;
use gamelib_launch::runner::call_runner::RunnerHost;
use serde_json::json;

/// A case directory that replays the real `auth-refresh` output and then holds until it is killed, so the run has
/// printed its credentials before anything ends it.
fn held_auth_case(dir: &std::path::Path) -> std::path::PathBuf {
    let case = dir.join("held-auth");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        transcript("auth-refresh").join("chunks.json"),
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
async fn shutdown_a_held_fetch_ends_with_the_token_and_leaves_no_orphan() {
    let rig = Rig::with_shutdown(global().clone());
    let case = held_auth_case(rig.tmp.path());
    let host: RunnerHost = serde_json::from_value(rig.host(&case)).unwrap();

    let first = get_with_verdict(&rig.ctx, &host);
    let second = get_with_verdict(&rig.ctx, &host);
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
    let (a, b, (pid, still_held, elapsed)) = tokio::join!(first, second, driver);

    // Both waiters were answered by the one fetch, which the token ended: no credentials, an `unknown` verdict.
    for answer in [&a, &b] {
        assert!(answer.credentials.is_none());
        assert_eq!(answer.verdict, ProbeVerdict::Unknown);
    }
    assert_eq!(rig.spawn_count(), 1, "the waiters shared one run");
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

    // Once shutdown has begun the op starts no work at all, and a direct caller's fetch is refused by the runner:
    // no second spawn either way.
    let late = dispatch("gog_credentials", &[rig.host(&case)], &rig.ctx).await;
    assert_eq!(late, Err("gog_credentials:shutdown".to_string()));
    let direct = get_with_verdict(&rig.ctx, &host).await;
    assert!(direct.credentials.is_none());
    assert_eq!(rig.spawn_count(), 1);
}
