//! The bounds on the long legendary reads (91.2 D-51, IN-04 of the 91.1 review), over the stand-in legendary binary.
//!
//! A `legendary info` or `legendary list` child that prints nothing for the idle bound is ended through the runner's
//! abort seam and the op answers a fixed text ending `:idle-timeout`; a child that keeps printing is never cut off (the
//! bound measures silence, not total time); two identical unobserved runs joined into one spawn share one watch, as do
//! two install-info callers in one single flight above the runner (quick 261220-gss); and `extra_info` ends a request,
//! or the whole op, with `legendary_extra_info:timeout`.
//!
//! The bounds the tests pass are short (the production ones are [`ReadBounds::DEFAULT`]); every test is wrapped in a
//! generous outer limit so a regression fails instead of hanging the run.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::extra::{self, ExtraInfoError};
use gamelib_legendary::library::{self, LaunchOptionsError, ReadBounds, UpdateCheckError};
use gamelib_legendary::runner::RunError;
use gamelib_legendary::testing::golden_dir;
use gamelib_testutil::FakeHome;
use serde_json::json;
use tokio_util::sync::CancellationToken;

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

/// A case that prints a line every few milliseconds (the stub sleeps `delayMs`, capped at 5 ms) for well over a second,
/// then exits 0: a slow first-sign-in refresh. Synthetic: no transcript prints for that long.
fn streaming_case(dir: &Path) -> PathBuf {
    let case = dir.join("streaming");
    std::fs::create_dir_all(&case).unwrap();
    let chunks: Vec<_> = (0..300)
        .map(|n| json!({ "pipe": "stdout", "text": format!("line {n}\n"), "delayMs": 5 }))
        .collect();
    std::fs::write(
        case.join("chunks.json"),
        serde_json::to_string(&chunks).unwrap(),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "synthetic": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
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

/// Two concurrent `get_install_info` callers share one single flight (quick 261220-gss), so a silent child is spawned
/// once and both callers get the same `legendary_info:idle-timeout`. The second caller never reaches the runner; the
/// runner's own join is proved by the test below.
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

/// The probe edge (concurrency): two identical unobserved runs joined into one spawn share one watch, so ending the
/// shared child answers both callers with the same text. The update check has no coalescing of its own, so both
/// callers reach the runner.
#[tokio::test]
async fn joined_runs_below_the_single_flight_share_one_idle_watch() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    rig.sign_in();
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let bounds = bounds(500);

    let (first, second) = within("the joined runs", async {
        tokio::join!(
            library::list_updateable_bounded(&rig.ctx, &host, &bounds),
            library::list_updateable_bounded(&rig.ctx, &host, &bounds),
        )
    })
    .await;

    let timed_out = Err(UpdateCheckError::Run(RunError::IdleTimeout(
        "legendary_list:idle-timeout".to_string(),
    )));
    assert_eq!(first, timed_out);
    assert_eq!(second, timed_out);
    assert_eq!(rig.spawn_count(), 1, "the identical runs spawned twice");
    wait_gone(rig.spawned_pids()[0]).await;
}

/// The bound measures silence, not time: a child that prints a line every few milliseconds for well over the idle bound
/// is never cut off (a slow first-sign-in refresh), and the refresh finishes normally.
#[tokio::test]
async fn refresh_never_cuts_off_a_child_that_keeps_printing() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    rig.sign_in();
    let case = streaming_case(rig.tmp.path());
    let host = runner_host(&rig, &case);
    let bounds = bounds(500);

    let started = Instant::now();
    let answer = within(
        "refresh",
        library::refresh_bounded(&rig.ctx, &host, &bounds),
    )
    .await;

    assert_eq!(answer, Ok(()));
    // It ran longer than the bound, so the bound is silence, not total time.
    assert!(
        started.elapsed() > Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(rig.spawn_count(), 1);
}

/// A silent `legendary list` ends `refresh` before anything is reloaded or stored.
#[tokio::test]
async fn refresh_ends_a_silent_child_with_an_idle_timeout() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    rig.sign_in();
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);

    let answer = within(
        "refresh",
        library::refresh_bounded(&rig.ctx, &host, &bounds(500)),
    )
    .await;

    assert_eq!(
        answer,
        Err(RunError::IdleTimeout(
            "legendary_list:idle-timeout".to_string()
        ))
    );
    wait_gone(rig.spawned_pids()[0]).await;
}

/// The update check over a silent `legendary list` answers the run's idle timeout (not an empty list: a wedged child
/// is a failure the caller sees).
#[tokio::test]
async fn list_updateable_ends_a_silent_child_with_an_idle_timeout() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    rig.sign_in();
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);

    let answer = within(
        "list_updateable",
        library::list_updateable_bounded(&rig.ctx, &host, &bounds(500)),
    )
    .await;

    assert_eq!(
        answer,
        Err(UpdateCheckError::Run(RunError::IdleTimeout(
            "legendary_list:idle-timeout".to_string()
        )))
    );
    wait_gone(rig.spawned_pids()[0]).await;
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// `launch_options` of an installed title asks `legendary info`; a silent child ends it with the idle timeout, worded as
/// `getInstallInfo`'s error (the caller sees the one text).
#[tokio::test]
async fn launch_options_ends_a_silent_child_with_an_idle_timeout() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    copy_tree(
        &golden_dir("library_runner")
            .join("seed")
            .join("move-installed"),
        &rig.ctx.paths.config_dir,
    );
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    let case = silent_case(rig.tmp.path());
    let host = runner_host(&rig, &case);

    let answer = within(
        "launch_options",
        library::launch_options_bounded(&rig.ctx, &host, "OracleNormal", &bounds(500)),
    )
    .await;

    assert_eq!(
        answer,
        Err(LaunchOptionsError::InstallInfo(
            "legendary_info:idle-timeout".to_string()
        ))
    );
    wait_gone(rig.spawned_pids()[0]).await;
}

/// A store fetch that never answers.
struct NeverAnswers;

impl Fetch for NeverAnswers {
    fn get(&self, _req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        Box::pin(std::future::pending())
    }

    fn download<'a>(
        &'a self,
        _req: FetchRequest,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(Progress) + Send + Sync),
        _cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        Box::pin(async { Err(FetchError::Io) })
    }
}

/// A context over a title with a namespace (the `game-live` seed of `golden/extra`) whose store never answers.
fn never_answering_ctx() -> (FakeHome, LegendaryCtx) {
    let home = FakeHome::new("legendary-idle-bound-");
    let root = home.root().to_path_buf();
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    copy_tree(
        &golden_dir("extra").join("seed").join("game-live"),
        &paths.config_dir,
    );
    let launch = launch_ctx_with(&root, Shutdown::new(), |engine| {
        engine.with_fetch(Arc::new(NeverAnswers))
    });
    let ctx = LegendaryCtx::new(launch, paths, Platform::Linux, false);
    library::load_games_in_account(&ctx);
    (home, ctx)
}

/// One request that does not answer ends `extra_info` with the fixed timeout text, well inside the overall bound.
#[tokio::test]
async fn extra_info_ends_a_request_that_never_answers() {
    let (_home, ctx) = never_answering_ctx();
    let bounds = ReadBounds {
        idle: Duration::from_secs(5),
        request: Duration::from_millis(150),
        overall: Duration::from_secs(20),
    };

    let started = Instant::now();
    let answer = within(
        "extra_info",
        extra::extra_info_bounded(&ctx, "Fortnite", &bounds),
    )
    .await;

    assert_eq!(answer, Err(ExtraInfoError::Timeout));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

/// The overall bound ends the op when the requests together run long, even when each is within its own.
#[tokio::test]
async fn extra_info_ends_at_the_overall_bound() {
    let (_home, ctx) = never_answering_ctx();
    let bounds = ReadBounds {
        idle: Duration::from_secs(5),
        request: Duration::from_secs(20),
        overall: Duration::from_millis(150),
    };

    let answer = within(
        "extra_info",
        extra::extra_info_bounded(&ctx, "Fortnite", &bounds),
    )
    .await;

    assert_eq!(answer, Err(ExtraInfoError::Timeout));
}

/// Through the op the caller sees `legendary_extra_info:timeout` (the sidecar rejects with it).
#[tokio::test]
async fn the_op_answers_the_fixed_timeout_text() {
    assert_eq!(
        ExtraInfoError::Timeout.answer("legendary_extra_info"),
        "legendary_extra_info:timeout"
    );
    assert_eq!(
        ExtraInfoError::Thrown.answer("legendary_extra_info"),
        "legendary_extra_info:failed"
    );
}
