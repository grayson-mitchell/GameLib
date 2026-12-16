//! The idle bound of `run_nile` (92.2-15, D-17), over the stand-in nile binary.
//!
//! A nile child that prints nothing for the run's idle bound is ended through the runner's abort seam and the call
//! answers the fixed `nile_<subcommand>:idle-timeout`; a child that keeps printing is never cut off (the bound measures
//! silence, not total time); two identical unobserved runs joined into one spawn share one watch; and a run with no
//! bound (`None`, the TS behaviour) never times out. No op sets a bound in 92.2, so the tests call `run_nile`.
//!
//! The bounds the tests pass are short; every test is wrapped in a generous outer limit so a regression fails instead
//! of hanging the run.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gamelib_launch::runner::call_runner::{run_abort, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_nile::command::NileCommand;
use gamelib_nile::runner::{run_nile, RunError, RunOptions};
use serde_json::json;

/// The outer limit on a test: far above the bounds it passes.
const OUTER: Duration = Duration::from_secs(30);

/// The bound a silent child must hit. Only a lower bound on the elapsed time is asserted, so a loaded runner cannot fail it.
const SILENT_BOUND: Duration = Duration::from_millis(500);

/// The bound a printing child must never hit. The child prints every few milliseconds, so the bound is the scheduling
/// stall a loaded CI runner may take between two lines without a false timeout (WR-13): three times the old 500 ms.
const STREAMING_BOUND: Duration = Duration::from_millis(1500);

/// How many lines the printing child prints: at the stub's 5 ms cap per line, well over [`STREAMING_BOUND`] in total.
const STREAMED_LINES: usize = 600;

fn runner_host(rig: &Rig, script: &Path) -> RunnerHost {
    serde_json::from_value(rig.host(script)).unwrap()
}

fn options(idle: Option<Duration>) -> RunOptions {
    RunOptions {
        idle_timeout: idle,
        ..RunOptions::default()
    }
}

/// A script the stub replays with no output at all and then holds until it is killed: a wedged child.
fn silent_script(dir: &Path) -> PathBuf {
    script_file(dir, "silent-hold", json!({ "chunks": [], "hold": true }))
}

/// Runs the stub once outside the crate, so the first exec of a freshly built binary (the OS scans it, which can take
/// hundreds of milliseconds) is not counted against a test's idle bound. It names no spawn file, so it is not counted.
fn warm_up_the_stub(dir: &Path) {
    let script = script_file(dir, "warm-up", json!({ "code": 0 }));
    let status = std::process::Command::new(STUB)
        .env_clear()
        .env("NILE_STUB_SCRIPT", &script)
        .status()
        .expect("the stub did not start");
    assert!(status.success());
}

/// A script that prints a line every few milliseconds (the stub sleeps `delayMs`, capped at 5 ms) for well over the
/// idle bound, then exits 0. Synthetic: no transcript prints for that long.
fn streaming_script(dir: &Path) -> PathBuf {
    let chunks: Vec<_> = (0..STREAMED_LINES)
        .map(|n| json!({ "pipe": "stdout", "text": format!("line {n}\n"), "delayMs": 5 }))
        .collect();
    script_file(dir, "streaming", json!({ "chunks": chunks, "code": 0 }))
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

/// A nile child that prints nothing is ended after the idle bound: the call answers a text ending `:idle-timeout` (no
/// path, no argument), and the child is gone.
#[tokio::test]
async fn a_silent_child_is_ended_with_an_idle_timeout() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let script = silent_script(rig.tmp.path());
    let host = runner_host(&rig, &script);

    let started = Instant::now();
    let answer = within(
        "the silent run",
        run_nile(
            &rig.ctx,
            &NileCommand::Version,
            options(Some(SILENT_BOUND)),
            &host,
            Arc::new(NullSink),
        ),
    )
    .await;

    let error = answer.expect_err("a silent child answered");
    assert_eq!(
        error,
        RunError::IdleTimeout("nile_version:idle-timeout".to_string())
    );
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(rig.spawn_count(), 1, "a silent run was asked again");
    wait_gone(rig.spawned_pids()[0]).await;
}

/// The bound measures silence, not time: a child that prints a line every few milliseconds for well over the idle
/// bound is never cut off, and the run finishes normally.
#[tokio::test]
async fn a_child_that_keeps_printing_is_never_cut_off() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let script = streaming_script(rig.tmp.path());
    let host = runner_host(&rig, &script);

    let started = Instant::now();
    let answer = within(
        "the streaming run",
        run_nile(
            &rig.ctx,
            &NileCommand::Version,
            options(Some(STREAMING_BOUND)),
            &host,
            Arc::new(NullSink),
        ),
    )
    .await
    .expect("the run answered");

    assert!(answer.error.is_none(), "{:?}", answer.error);
    // The measured quantity: every line the child printed arrived, so the run was never cut off.
    let last = format!("line {}", STREAMED_LINES - 1);
    assert!(answer.stdout.contains(&last), "the whole run printed");
    assert_eq!(answer.stdout.lines().count(), STREAMED_LINES);
    // It ran longer than the bound, so the bound is silence, not total time.
    assert!(
        started.elapsed() > STREAMING_BOUND,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(rig.spawn_count(), 1);
}

/// The probe edge (concurrency): two identical unobserved runs joined into one spawn share one watch, so ending the
/// shared child answers both callers with the same text.
#[tokio::test]
async fn joined_runs_share_one_idle_watch() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let script = silent_script(rig.tmp.path());
    let host = runner_host(&rig, &script);
    let idle = Some(SILENT_BOUND);

    let (first, second) = within("the joined calls", async {
        tokio::join!(
            run_nile(
                &rig.ctx,
                &NileCommand::Version,
                options(idle),
                &host,
                Arc::new(NullSink)
            ),
            run_nile(
                &rig.ctx,
                &NileCommand::Version,
                options(idle),
                &host,
                Arc::new(NullSink)
            ),
        )
    })
    .await;

    assert_eq!(
        first,
        Err(RunError::IdleTimeout(
            "nile_version:idle-timeout".to_string()
        ))
    );
    assert_eq!(second, first);
    assert_eq!(rig.spawn_count(), 1, "the identical runs spawned twice");
    wait_gone(rig.spawned_pids()[0]).await;
}

/// `None` is the TS behaviour: a silent child is never timed. It outlives any bound the other tests pass and ends only
/// when the abort id ends it, answering `abort` and not the idle timeout.
#[tokio::test]
async fn no_bound_never_times_out() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let script = silent_script(rig.tmp.path());
    let host = runner_host(&rig, &script);

    let run = run_nile(
        &rig.ctx,
        &NileCommand::Version,
        options(None),
        &host,
        Arc::new(NullSink),
    );
    let ender = async {
        // Wait (polling, under the outer limit) for the child to start, then let it stay silent for three times the bound a
        // silent child hits: a measured window from the spawn, not a fixed sleep from the call.
        while rig.spawn_count() == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(SILENT_BOUND * 3).await;
        assert_eq!(rig.spawn_count(), 1, "the stub is running");
        assert!(
            run_abort(&rig.ctx.launch, "nile-version"),
            "still in flight"
        );
    };
    let (answer, ()) = within("the unbounded run", async { tokio::join!(run, ender) }).await;

    let result = answer.expect("an abort is a result, not an idle timeout");
    assert_eq!(result.abort, Some(true));
    wait_gone(rig.spawned_pids()[0]).await;
}
