//! The bounds on the long legendary reads (91.2 D-51, IN-04 of the 91.1 review), over the stand-in legendary binary.
//!
//! A `legendary info` or `legendary list` child that prints nothing for the idle bound is ended through the runner's
//! abort seam and the op answers a fixed text ending `:idle-timeout`; a child that keeps printing is never cut off (the
//! bound measures silence, not total time); two identical unobserved runs joined into one spawn share one watch;
//! and `extra_info` ends a request, or the whole op, with `legendary_extra_info:timeout`.
//!
//! The bounds the tests pass are short (the production ones are [`ReadBounds::DEFAULT`]); every test is wrapped in a
//! generous outer limit so a regression fails instead of hanging the run.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_legendary::library::{self, ReadBounds};
use serde_json::json;

/// The outer limit on a test: far above the bounds it passes.
const OUTER: Duration = Duration::from_secs(30);

fn bounds(idle_ms: u64) -> ReadBounds {
    ReadBounds {
        idle: Duration::from_millis(idle_ms),
        request: Duration::from_secs(5),
        overall: Duration::from_secs(10),
    }
}

fn runner_host(rig: &Rig, case: &Path) -> RunnerHost {
    serde_json::from_value(rig.host(case)).unwrap()
}

/// A case the stub replays with no output at all and then holds until it is killed: a wedged child.
fn silent_case(dir: &Path) -> PathBuf {
    let case = dir.join("silent-hold");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// Runs the stub once outside the crate, so the first exec of a freshly built binary (the OS scans it, which can take
/// hundreds of milliseconds) is not counted against a test's idle bound. It names no spawn file, so it is not counted.
fn warm_up_the_stub(dir: &Path) {
    let case = dir.join("warm-up");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    let status = std::process::Command::new(STUB)
        .env_clear()
        .env("GAMELIB_LEGENDARY_STUB_CASE", &case)
        .status()
        .expect("the stub did not start");
    assert!(status.success());
}

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(OUTER, future)
        .await
        .unwrap_or_else(|_| panic!("{what} did not answer within {OUTER:?}"))
}

async fn wait_gone(pid: u32) {
    let started = Instant::now();
    while pid_alive(pid) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the stub {pid} is still running"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A `legendary info` child that prints nothing is ended after the idle bound: the call answers a text ending
/// `:idle-timeout` (no path, no argument), and the child is gone.
#[tokio::test]
async fn get_install_info_ends_a_silent_child_with_an_idle_timeout() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let bounds = bounds(500);

    let started = Instant::now();
    let answer = within(
        "get_install_info",
        library::get_install_info_bounded(&rig.ctx, &host, APP, "Windows", &bounds),
    )
    .await;

    let error = answer.expect_err("a silent child answered");
    assert_eq!(error, "legendary_info:idle-timeout");
    assert!(started.elapsed() >= Duration::from_millis(300), "{error}");
    assert_eq!(rig.spawn_count(), 1, "a silent run was asked again");
    let pids = rig.spawned_pids();
    wait_gone(pids[0]).await;
}

/// The probe edge (concurrency): two identical unobserved runs joined into one spawn share one watch, so ending the
/// shared child answers both callers with the same text.
#[tokio::test]
async fn joined_callers_share_one_idle_watch() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let bounds = bounds(500);

    let (first, second) = within("the joined calls", async {
        tokio::join!(
            library::get_install_info_bounded(&rig.ctx, &host, APP, "Windows", &bounds),
            library::get_install_info_bounded(&rig.ctx, &host, APP, "Windows", &bounds),
        )
    })
    .await;

    assert_eq!(first, Err("legendary_info:idle-timeout".to_string()));
    assert_eq!(second, first);
    assert_eq!(rig.spawn_count(), 1, "the identical runs spawned twice");
    wait_gone(rig.spawned_pids()[0]).await;
}
