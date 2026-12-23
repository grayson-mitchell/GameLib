//! The bounds on the long legendary reads (91.2 D-51, IN-04 of the 91.1 review), over the stand-in legendary binary.
//!
//! A `legendary info` or `legendary list` child that prints nothing for the idle bound is ended through the runner's
//! abort seam and the op answers a fixed text ending `:idle-timeout`; a child that keeps printing is never cut off (the
//! bound measures silence, not total time); two identical unobserved runs joined into one spawn share one watch, as do
//! two install-info callers in one single flight above the runner (quick 261220-gss); and `extra_info` ends a request,
//! or the whole op, with `legendary_extra_info:timeout`.
//!
//! The bounds the tests pass are short (the production ones are [`ReadBounds::DEFAULT`]); every test is wrapped in a
//! generous outer limit so a regression fails instead of hanging the run. A test that pauses the clock keeps that limit
//! in real time ([`on_a_paused_clock`]).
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
use gamelib_legendary::eos::{self, EosError};
use gamelib_legendary::extra::{self, ExtraInfoError};
use gamelib_legendary::game::save_path::{default_save_path, SavePathWine};
use gamelib_legendary::library::{self, LaunchOptionsError, ReadBounds, UpdateCheckError};
use gamelib_legendary::runner::{RunError, SeamFuture};
use gamelib_legendary::testing::golden_dir;
use gamelib_testutil::{copy_tree, FakeHome};
use serde_json::json;
use tokio_util::sync::CancellationToken;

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

/// A case that prints a line every few milliseconds (the stub sleeps `delayMs`, capped at 5 ms) for about three seconds,
/// then exits 0: a slow first-sign-in refresh. Synthetic: no transcript prints for that long.
fn streaming_case(dir: &Path) -> PathBuf {
    let case = dir.join("streaming");
    std::fs::create_dir_all(&case).unwrap();
    let chunks: Vec<_> = (0..600)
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
    // Wide enough that a stalled CI runner is not read as silence, and still shorter than the stream.
    let bounds = bounds(2000);

    let started = Instant::now();
    let answer = within(
        "refresh",
        library::refresh_bounded(&rig.ctx, &host, &bounds),
    )
    .await;

    assert_eq!(answer, Ok(()));
    // It ran longer than the bound, so the bound is silence, not total time.
    assert!(
        started.elapsed() > Duration::from_millis(2000),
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

/// Runs `test` on a paused clock, on its own thread, and fails if it has not ended within [`OUTER`] of real time. A tokio
/// timeout cannot give that limit: it runs on the paused clock. On Windows tokio reads a child's pipes on its blocking
/// pool, and a blocking task in flight stops a paused clock from moving itself, so over a silent child no tokio timer
/// there ever fires.
fn on_a_paused_clock<F: std::future::Future<Output = ()>>(
    test: impl FnOnce() -> F + Send + 'static,
) {
    let (done, ended) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(test());
        let _ = done.send(());
    });
    // A test thread that panicked drops the sender unused, and the join hands its panic on.
    if ended.recv_timeout(OUTER) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
        panic!("the test did not end within {OUTER:?} of real time");
    }
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

/// The overlay check sits on the Linux launch path: a silent `eos-overlay info` is ended at the production bound (91.2
/// review WR-06), and says that it timed out. The bound is 120 s, so the clock is paused, and moved by hand once the
/// child runs: it does not move by itself on every host ([`on_a_paused_clock`]).
#[test]
fn the_overlay_check_ends_a_silent_child_with_a_timeout() {
    on_a_paused_clock(|| async {
        let rig = Rig::new();
        let case = silent_case(rig.tmp.path());
        let host = runner_host(&rig, &case);
        let bound = ReadBounds::DEFAULT.idle;
        let started = tokio::time::Instant::now();

        let check = eos::is_enabled(&rig.ctx, &host, None);
        tokio::pin!(check);
        // Moving the clock before the child runs would time out a run that has none.
        while rig.spawn_count() == 0 {
            tokio::select! {
                biased;
                answer = &mut check => panic!("the check answered before its child ran: {answer:?}"),
                () = tokio::task::yield_now() => std::thread::yield_now(),
            }
        }
        tokio::time::advance(bound + Duration::from_secs(1)).await;
        let answer = check.await;

        assert_eq!(
            answer,
            Err(EosError::TimedOut(
                "legendary_eos-overlay:idle-timeout".to_string()
            ))
        );
        assert!(
            started.elapsed() < bound * 2,
            "ended only after {:?}",
            started.elapsed()
        );
        wait_gone(rig.spawned_pids()[0]).await;
    });
}

/// The Wine steps of the default save path, answered with nothing to do.
struct NoWine;

impl SavePathWine for NoWine {
    fn verify_prefix<'a>(
        &'a self,
        _app_name: &'a str,
        _host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn env<'a>(
        &'a self,
        _app_name: &'a str,
        _host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// 91.2 review WR-04: an `installed.json` that cannot be read when the save path is looked up (legendary writes it in
/// pieces) leaves the installed games as they were, instead of showing every title as not installed.
#[tokio::test]
async fn a_save_path_lookup_over_a_truncated_installed_json_keeps_the_installed_games() {
    let rig = Rig::new();
    let ctx = rig.ctx.clone().with_save_path_wine(Arc::new(NoWine));
    copy_tree(
        &golden_dir("library_runner")
            .join("seed")
            .join("move-installed"),
        &ctx.paths.config_dir,
    );
    library::load_games_in_account(&ctx);
    library::refresh_installed(&ctx);
    let before: Vec<String> = ctx.library().installed_games.keys().cloned().collect();
    assert!(before.contains(&"OracleNormal".to_string()));
    std::fs::write(&ctx.paths.installed_json, "{\"OracleNor").unwrap();
    let host = runner_host(&rig, &quiet_case(rig.tmp.path()));

    let answer = within(
        "default_save_path",
        default_save_path(&ctx, &host, "OracleNormal"),
    )
    .await;

    assert_eq!(answer, Ok(String::new()));
    let after: Vec<String> = ctx.library().installed_games.keys().cloned().collect();
    assert_eq!(after, before);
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
