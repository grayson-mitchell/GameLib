//! The process-wide shutdown token ends a legendary run and leaves no orphan (91-13, T-91-29, D-17).
//!
//! `SpecProcRunner` (what the runner spawns through) watches `gamelib_core::shutdown::global()`, and a cancelled
//! token cannot be reset, so this is the only test of this binary: after it, the process refuses to start a run. The
//! engine's own shutdown is the global one, as in the shell. The test holds a real `gamelib-legendary-stub` run in
//! flight, begins the exit drain the way `run_exit` does (`drain` with the budget's drain share), and proves from
//! outside that the op answered inside the bound, every registrant (the op's, the runner's) was released in time,
//! and the stub process no longer exists.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_legendary::dispatch;

#[tokio::test]
async fn shutdown_a_held_run_ends_with_the_token_and_leaves_no_orphan() {
    let rig = Rig::with_shutdown(global().clone());
    rig.sign_in();
    let case = held_list_case(rig.tmp.path());
    let host = rig.host(&case);

    let op = dispatch(
        "legendary_list_updateable",
        std::slice::from_ref(&host),
        &rig.ctx,
    );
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
    let (answer, (pid, still_held, elapsed)) = tokio::join!(op, driver);

    assert_eq!(
        answer,
        Err("legendary_list_updateable:shutdown".to_string())
    );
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
    let late = dispatch(
        "legendary_list_updateable",
        std::slice::from_ref(&host),
        &rig.ctx,
    )
    .await;
    assert_eq!(late, Err("legendary_list_updateable:shutdown".to_string()));
    assert_eq!(rig.spawn_count(), 1);
}
