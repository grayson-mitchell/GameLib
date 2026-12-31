//! `legendary_install` on a real process (91-14, D-17): the crate's install op runs `gamelib-legendary-stub` through the
//! production seam (`CallRunnerSeam` over `call_runner`, a `SpawnClass::Helper` child) and these tests prove, from
//! outside, what the golden replay cannot: progress that streams, a cancel that ends the run and leaves no process, a
//! second install of the same app that is refused, and an install in flight at shutdown.
//!
//! The stub is the user's alternative binary, as in `runner_stub.rs`; the case it replays reaches it through the runner
//! host's environment. The install info is cached (the `legendary_install_info` store), so the only spawn is the
//! install itself. A pipe may coalesce chunks, so the progress test asserts on the final result and on there being at
//! least one update, never on per-chunk timing.
//!
//! The tests of a failed, an unconfirmed and a repaired run (quick 261228-8i2) write their own cases: the lines
//! legendary 0.21.0 prints, and the `installed.json` it writes at the end of a run.
//!
//! The one test that cancels the process-wide shutdown token is `shutdown_install_stub.rs` (a cancelled token cannot be
//! reset, so it is a binary of its own); the shutdown test here uses the context's own token and ends the stub by its
//! abort id afterwards, as `runner_stub.rs` does.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use gamelib_testutil::copy_tree;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::testing::RecordingInstallObserver;
use gamelib_engine::testing::UiEvent;
use gamelib_launch::runner::call_runner::{run_abort, ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_legendary::ctx::{LegendaryCtx, Platform};
use gamelib_legendary::library::ReadBounds;
use gamelib_legendary::runner::{CallRunnerSeam, LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::fixtures_root;
use gamelib_legendary::{dispatch, library, stores};
use gamelib_log::{Level, Prefix, TargetBatch};
use serde_json::{json, Value};

/// A rig whose library holds the capture title (its metadata seed) and whose install info is cached.
fn prepared(rig: &Rig) {
    let seed = fixtures_root()
        .join("golden")
        .join("flows")
        .join("seed")
        .join("game");
    copy_tree(&seed, &rig.ctx.paths.config_dir);
    stores::set_install_info(&rig.ctx, APP, stdout_json("info-json-installed").into())
        .expect("the install info cache is writable");
    library::init(&rig.ctx);
}

/// The op's first argument: the capture title installed under the fake profile.
fn install_args(rig: &Rig) -> Value {
    json!({
        "appName": APP,
        "path": rig.home.root().join("Games").to_string_lossy(),
        "platformToInstall": "Windows",
    })
}

/// A case directory the stub replays and then holds until it is killed: the real install transcript's chunks, so the
/// run has printed its progress before anything ends it.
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

/// Polls `condition` every 10 ms until it holds, failing after `bound`.
async fn wait_for(what: &str, bound: Duration, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < bound, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// (a) The stub replays the real install transcript; the renderer is sent `progressUpdate` messages, the install observer
/// one call for each, and the answer is `done` with the argv the TS builds.
#[tokio::test]
async fn install_streams_progress() {
    let (rig, emitter, ui) = Rig::wired(Shutdown::new());
    let observed = RecordingInstallObserver::on_this_thread();
    prepared(&rig);
    let case = transcript("install-capture-title");
    let args = [install_args(&rig), rig.host(&case)];

    let answer = dispatch("legendary_install", &args, &rig.ctx).await;

    assert_eq!(answer, Ok(json!({ "status": "done" })));
    assert_eq!(
        rig.spawn_count(),
        1,
        "the cached install info ran legendary"
    );
    let record = rig.recorded();
    assert_eq!(
        record["argv"],
        json!([
            "install",
            APP,
            "--platform",
            "Windows",
            "--base-path",
            rig.home.root().join("Games").to_string_lossy(),
            "--skip-dlcs",
            "-y",
            "--skip-sdl"
        ])
    );
    assert_eq!(
        record["legendaryConfigPath"],
        json!(rig.ctx.paths.config_dir.to_string_lossy())
    );
    let updates: Vec<Value> = emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "progressUpdate")
        .map(|(_, args)| args[0].clone())
        .collect();
    assert!(
        !updates.is_empty(),
        "no progressUpdate reached the renderer"
    );
    for update in &updates {
        assert_eq!(update["appName"], APP);
        assert_eq!(update["runner"], "legendary");
        assert_eq!(update["status"], "installing");
    }
    assert_eq!(
        observed.progress_payloads(),
        updates,
        "each update is one observer call, with the same payload"
    );
    assert!(
        !ui.events().iter().any(|event| matches!(
            event,
            UiEvent::ShellFrame { channel, .. } if channel == "legendaryProgress"
        )),
        "progress is not framed to the sidecar"
    );
}

/// (b) A cancel (the TS abort registry's forward reaches the shared abort table by the app name) ends a held install:
/// the op answers `abort`, and the stub process is gone.
#[tokio::test]
async fn install_cancel_aborts() {
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    let case = held_install_case(rig.tmp.path());
    let args = [install_args(&rig), rig.host(&case)];

    let install = dispatch("legendary_install", &args, &rig.ctx);
    let canceller = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 1
        })
        .await;
        let pid = rig.spawned_pids()[0];
        assert!(pid_alive(pid), "the stub is not running before the cancel");
        // The run registers its abort id as it starts; the cancel names the app.
        let started = Instant::now();
        while !run_abort(&rig.ctx.launch, APP) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "no run to cancel"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        pid
    };
    let (answer, pid) = tokio::join!(install, canceller);

    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    wait_for("the stub to end", Duration::from_secs(20), || {
        !pid_alive(pid)
    })
    .await;
}

/// (c) A second install or update of an app whose install is in flight is refused (91.2-30, D-48 B: the abort table
/// keeps one token per id, so a second run under the app name used to replace the first's entry and one cancel ended
/// only the later run). The refusal starts no run; one cancel ends the one run; once that run has ended the app can be
/// installed again (the claim is released).
#[tokio::test]
async fn a_second_install_of_the_same_app_is_refused() {
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    let case = held_install_case(rig.tmp.path());
    let args = [install_args(&rig), rig.host(&case)];

    let first = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args.clone());
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the first stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 1
    })
    .await;
    let pid = rig.spawned_pids()[0];

    // The second install answers the fixed refusal and spawns nothing.
    let second = dispatch("legendary_install", &args, &rig.ctx).await;
    assert_eq!(second, Err("legendary_install:already-running".to_string()));
    // So does an update, and it does not tell the renderer the title is updating.
    let update = dispatch(
        "legendary_update",
        &[json!({ "appName": APP }), rig.host(&case)],
        &rig.ctx,
    )
    .await;
    assert_eq!(update, Err("legendary_update:already-running".to_string()));
    assert_eq!(rig.spawn_count(), 1, "a refused call started a run");
    assert!(pid_alive(pid), "a refused call ended the first run");

    // One cancel by the app name ends the one run, and nothing is left to name afterwards.
    assert!(run_abort(&rig.ctx.launch, APP));
    assert_eq!(first.await.unwrap(), Ok(json!({ "status": "abort" })));
    wait_for("the stub to end", Duration::from_secs(20), || {
        !pid_alive(pid)
    })
    .await;
    assert!(!run_abort(&rig.ctx.launch, APP));

    // The claim went with the run: the app installs again.
    let again = dispatch(
        "legendary_install",
        &[
            install_args(&rig),
            rig.host(&transcript("install-capture-title")),
        ],
        &rig.ctx,
    )
    .await;
    assert_eq!(again, Ok(json!({ "status": "done" })));
    assert_eq!(rig.spawn_count(), 2);
}

/// (c2) PROBE EDGE (concurrency): installs of two different apps run side by side as before; only the same app id is
/// refused.
#[tokio::test]
async fn installs_of_two_apps_both_run() {
    const OTHER: &str = "b65a0afe57db4cd1ae1d3f38e5c536a3";
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    // A second title: the capture title's metadata and install info under another app name.
    let metadata = rig.ctx.paths.config_dir.join("metadata");
    let text = std::fs::read_to_string(metadata.join(format!("{APP}.json"))).unwrap();
    std::fs::write(
        metadata.join(format!("{OTHER}.json")),
        text.replace(APP, OTHER),
    )
    .unwrap();
    stores::set_install_info(&rig.ctx, OTHER, stdout_json("info-json-installed").into())
        .expect("the install info cache is writable");
    library::init(&rig.ctx);
    let case = held_install_case(rig.tmp.path());
    let host = rig.host(&case);
    let args_of = |app: &str| {
        let mut args = install_args(&rig);
        args["appName"] = json!(app);
        [args, host.clone()]
    };

    let a = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args_of(APP));
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the first stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 1
    })
    .await;
    let b = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args_of(OTHER));
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the second stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 2
    })
    .await;
    assert!(
        !a.is_finished() && !b.is_finished(),
        "an install was refused"
    );
    let pids = rig.spawned_pids();
    assert!(pids.iter().all(|pid| pid_alive(*pid)));

    // Each cancel ends its own app's run.
    assert!(run_abort(&rig.ctx.launch, APP));
    assert_eq!(a.await.unwrap(), Ok(json!({ "status": "abort" })));
    assert!(!b.is_finished(), "the cancel of A ended B's install");
    assert!(run_abort(&rig.ctx.launch, OTHER));
    assert_eq!(b.await.unwrap(), Ok(json!({ "status": "abort" })));
    for pid in pids {
        wait_for("a stub to end", Duration::from_secs(20), || !pid_alive(pid)).await;
    }
}

/// (c3) WR-01: a `legendary info` read for an app whose install is in flight (the game page asking for launch options
/// after the six-hour cache expired) registers under a derived id, not the app name, so it never takes the install's
/// abort entry. After the read has answered and given back what it registered, a cancel by the app name still ends the
/// install.
#[tokio::test]
async fn an_info_read_during_an_install_leaves_the_install_cancellable_by_its_app_name() {
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    let case = held_install_case(rig.tmp.path());
    let args = [install_args(&rig), rig.host(&case)];
    let install = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args.clone());
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the install's stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 1
    })
    .await;
    let install_pid = rig.spawned_pids()[0];

    // The install has read its info already; the cache is empty again (it expired), so the game page's read spawns.
    assert!(stores::clear(&rig.ctx, stores::INSTALL_INFO).is_ok());
    assert!(library::cached_install_info(&rig.ctx, APP).is_none());
    let read_host: RunnerHost =
        serde_json::from_value(rig.host(&transcript("info-json-a65a0afe57db4cd1ae1d3f38e5c536a2")))
            .unwrap();
    let answer = library::get_install_info(&rig.ctx, &read_host, APP, "Windows").await;
    assert!(answer.is_ok(), "the read failed: {answer:?}");
    assert_eq!(rig.spawn_count(), 2, "the read did not spawn");

    // The read is over and gave back only what it registered: the install is running and answers the app name.
    assert!(pid_alive(install_pid), "the read ended the install");
    assert!(!install.is_finished(), "the read ended the install");
    assert!(
        run_abort(&rig.ctx.launch, APP),
        "the install has no abort entry left"
    );
    assert_eq!(install.await.unwrap(), Ok(json!({ "status": "abort" })));
    wait_for("the install's stub to end", Duration::from_secs(20), || {
        !pid_alive(install_pid)
    })
    .await;
}

/// Read bounds with a short idle window (the other two are never reached by these tests).
fn idle_bounds(idle_ms: u64) -> ReadBounds {
    ReadBounds {
        idle: Duration::from_millis(idle_ms),
        request: Duration::from_secs(5),
        overall: Duration::from_secs(10),
    }
}

/// Starts the held install of `APP`, waits for its child, and empties the install info cache so that the next read
/// spawns. Returns the install's task and its child's pid.
async fn install_held_and_cache_emptied(
    rig: &Rig,
) -> (tokio::task::JoinHandle<Result<Value, String>>, u32) {
    let case = held_install_case(rig.tmp.path());
    let args = [install_args(rig), rig.host(&case)];
    let install = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args.clone());
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the install's stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 1
    })
    .await;
    let pid = rig.spawned_pids()[0];
    assert!(stores::clear(&rig.ctx, stores::INSTALL_INFO).is_ok());
    assert!(library::cached_install_info(&rig.ctx, APP).is_none());
    (install, pid)
}

/// (c4) WR-01 consequence 3: a read's D-51 idle watch ends the run the read registered, never the install that holds the
/// app name. A silent `legendary info` during an install answers the idle-timeout text, its child is gone, and the
/// install's child runs on until its own cancel.
#[tokio::test]
async fn a_silent_info_read_during_an_install_ends_by_its_idle_bound_and_the_install_runs_on() {
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    let (install, install_pid) = install_held_and_cache_emptied(&rig).await;
    let silent: RunnerHost =
        serde_json::from_value(rig.host(&silent_case(rig.tmp.path()))).unwrap();

    let answer = tokio::time::timeout(
        Duration::from_secs(30),
        library::get_install_info_bounded(&rig.ctx, &silent, APP, "Windows", &idle_bounds(500)),
    )
    .await
    .expect("the silent read did not answer");
    assert_eq!(answer, Err("legendary_info:idle-timeout".to_string()));
    assert_eq!(rig.spawn_count(), 2, "the silent read was asked again");
    let read_pid = rig.spawned_pids()[1];
    wait_for("the read's stub to end", Duration::from_secs(20), || {
        !pid_alive(read_pid)
    })
    .await;

    assert!(
        pid_alive(install_pid),
        "the read's timeout ended the install"
    );
    assert!(
        !install.is_finished(),
        "the read's timeout ended the install"
    );
    assert!(run_abort(&rig.ctx.launch, APP));
    assert_eq!(install.await.unwrap(), Ok(json!({ "status": "abort" })));
    wait_for("the install's stub to end", Duration::from_secs(20), || {
        !pid_alive(install_pid)
    })
    .await;
}

/// (c5) WR-01 consequence 1: a cancel by the app name while an info read for it is in flight ends the install, not the
/// read; the read then ends by its own idle bound.
#[tokio::test]
async fn a_cancel_by_the_app_name_during_an_info_read_ends_the_install_only() {
    let (rig, _emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    let (install, install_pid) = install_held_and_cache_emptied(&rig).await;
    let silent: RunnerHost =
        serde_json::from_value(rig.host(&silent_case(rig.tmp.path()))).unwrap();

    let read = tokio::spawn({
        let ctx = rig.ctx.clone();
        async move {
            library::get_install_info_bounded(&ctx, &silent, APP, "Windows", &idle_bounds(2_000))
                .await
        }
    });
    wait_for("the read's stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 2
    })
    .await;
    let read_pid = rig.spawned_pids()[1];

    assert!(run_abort(&rig.ctx.launch, APP));
    assert_eq!(install.await.unwrap(), Ok(json!({ "status": "abort" })));
    wait_for("the install's stub to end", Duration::from_secs(20), || {
        !pid_alive(install_pid)
    })
    .await;
    assert!(pid_alive(read_pid), "the cancel ended the read");
    assert!(!read.is_finished(), "the cancel ended the read");

    let answer = tokio::time::timeout(Duration::from_secs(30), read)
        .await
        .expect("the read did not end by its idle bound")
        .unwrap();
    assert_eq!(answer, Err("legendary_info:idle-timeout".to_string()));
    wait_for("the read's stub to end", Duration::from_secs(20), || {
        !pid_alive(read_pid)
    })
    .await;
}

/// (d) An install in flight when the shutdown begins holds its registrant, answers inside the drain bound of the one
/// exit budget, and releases it. (The process-wide token is what ends the child: `shutdown_install_stub.rs`; here the
/// context's own token fires, and the stub is ended by its abort id afterwards.)
#[tokio::test]
async fn shutdown_install_in_flight() {
    let shutdown = Shutdown::new();
    let (rig, _emitter, _ui) = Rig::wired(shutdown.clone());
    prepared(&rig);
    let case = held_install_case(rig.tmp.path());
    let args = [install_args(&rig), rig.host(&case)];

    let install = dispatch("legendary_install", &args, &rig.ctx);
    let driver = async {
        wait_for("the stub to start", Duration::from_secs(30), || {
            rig.spawn_count() >= 1
        })
        .await;
        let started = Instant::now();
        let drained = shutdown.clone();
        // `drain` cancels the token and blocks until every registrant has dropped: the op's.
        let still_held =
            tokio::task::spawn_blocking(move || drained.drain(ExitBudget::DEFAULT.drain_budget()))
                .await
                .unwrap();
        (still_held, started.elapsed())
    };
    let (answer, (still_held, elapsed)) = tokio::join!(install, driver);

    assert_eq!(answer, Err("legendary_install:shutdown".to_string()));
    assert!(
        still_held.is_empty(),
        "the op still held a registrant at the deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // A context's own token does not end a child: end it by its abort id and see it go.
    assert!(run_abort(&rig.ctx.launch, APP));
    let pid = rig.spawned_pids()[0];
    wait_for("the stub to end", Duration::from_secs(20), || {
        !pid_alive(pid)
    })
    .await;
}

// ---------------------------------------------------------------------------------------------------------
// A failed or unconfirmed run, and legendary's record of it (quick 261228-8i2)
// ---------------------------------------------------------------------------------------------------------

/// Another installed game, whose record no run of `APP` may touch.
const OTHER_GAME: &str = "b65a0afe57db4cd1ae1d3f38e5c536a3";
/// The error of a run that legendary reported as failed and ended with exit 0.
const REPORTED: &str = "legendary reported a failed download";

const DISK_FULL_LINES: &[(&str, &str)] = &[
    (
        "stderr",
        "[FileWorker] WARNING: Something in writing a file failed: OSError(28, 'No space left on device')\n",
    ),
    (
        "stderr",
        "[DLManager] CRITICAL: Writing for Game/data.pak failed!\n",
    ),
    (
        "stderr",
        "[DLManager] INFO: All done! Download manager quitting\n",
    ),
];
const FAILED_LINES: &[(&str, &str)] = &[(
    "stderr",
    "[cli] INFO: Installation failed after 12.30 seconds.\n",
)];
const NO_PROOF_LINES: &[(&str, &str)] = &[("stderr", "[cli] INFO: Preparing download...\n")];
const DONE_LINES: &[(&str, &str)] = &[(
    "stderr",
    "[DLManager] INFO: All done! Download manager quitting\n",
)];
/// A download manager that died on a full disk: its traceback head, and Python's last line.
const MANAGER_DIED_LINES: &[(&str, &str)] = &[
    ("stderr", "Process DLManager:\n"),
    ("stderr", "OSError: [Errno 28] No space left on device\n"),
];

/// A case the stub replays: these lines, this exit code, this `installed.json` written at its end, and then a hold
/// until it is killed when `hold` is set.
fn case(
    dir: &Path,
    name: &str,
    lines: &[(&str, &str)],
    code: i64,
    installed: Option<&Value>,
    hold: bool,
) -> PathBuf {
    let case = dir.join(name);
    std::fs::create_dir_all(&case).unwrap();
    let chunks: Vec<Value> = lines
        .iter()
        .map(|(pipe, text)| json!({ "pipe": pipe, "text": text, "delayMs": 0 }))
        .collect();
    std::fs::write(case.join("chunks.json"), json!(chunks).to_string()).unwrap();
    let mut meta = json!({ "hold": hold, "exit": { "code": code, "signal": null } });
    if let Some(installed) = installed {
        meta["installed"] = installed.clone();
    }
    std::fs::write(case.join("meta.json"), meta.to_string()).unwrap();
    case
}

/// One record of `installed.json` as legendary writes it, under `root`.
fn record_of(root: &Path, app: &str, version: &str) -> Value {
    json!({
        "app_name": app,
        "base_urls": [],
        "can_run_offline": true,
        "executable": "Game.exe",
        "install_path": root.join("Games").join(app).to_string_lossy(),
        "install_size": 123456789,
        "install_tags": ["a tag"],
        "is_dlc": false,
        "launch_parameters": "",
        "needs_verification": false,
        "platform": "Windows",
        "requires_ot": false,
        "save_path": null,
        "title": "Our Free World Demo",
        "version": version,
    })
}

/// `installed.json` holding the other game, and `APP` at `version` when there is one.
fn installed_with(rig: &Rig, version: Option<&str>) -> Value {
    let root = rig.home.root();
    let mut installed = json!({ OTHER_GAME: record_of(root, OTHER_GAME, "7.0") });
    if let Some(version) = version {
        installed[APP] = record_of(root, APP, version);
    }
    installed
}

/// What `installed.json` says now.
fn installed_now(rig: &Rig) -> Value {
    let text =
        std::fs::read_to_string(&rig.ctx.paths.installed_json).expect("there is no installed.json");
    serde_json::from_str(&text).expect("installed.json is not JSON")
}

fn write_installed(rig: &Rig, installed: &Value) {
    std::fs::write(&rig.ctx.paths.installed_json, installed.to_string()).unwrap();
}

/// Whether the library, reading `installed.json` again, says `APP` is installed.
fn library_says_installed(rig: &Rig) -> bool {
    let info = library::game_info(&rig.ctx, APP, true)
        .expect("the metadata is readable")
        .expect("the title is in the library");
    info.to_value()["is_installed"] == json!(true)
}

/// The general log lines of a run.
#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl Lines {
    fn having(&self, part: &str) -> Vec<String> {
        let lines = self.0.lock().unwrap();
        lines.iter().filter(|l| l.contains(part)).cloned().collect()
    }
}

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, _prefix: Prefix, level: Level, msg: &str) {
        self.0.lock().unwrap().push(format!("{level:?} {msg}"));
    }
}

/// A prepared rig whose general log lines are recorded.
fn logged() -> (Rig, Arc<Lines>) {
    let mut rig = Rig::new();
    let lines = Arc::new(Lines::default());
    let root = rig.home.root().to_path_buf();
    let launch = Arc::into_inner(launch_ctx(&root, Shutdown::new()))
        .expect("the context is not shared yet")
        .with_log_sink(lines.clone());
    rig.ctx = LegendaryCtx::new(
        Arc::new(launch),
        rig.ctx.paths.clone(),
        Platform::Linux,
        false,
    );
    prepared(&rig);
    (rig, lines)
}

async fn run_install(rig: &Rig, case: &Path) -> Value {
    let args = [install_args(rig), rig.host(case)];
    within(
        "the install",
        dispatch("legendary_install", &args, &rig.ctx),
    )
    .await
    .expect("the install answered an error text")
}

/// legendary's own lock on `installed.json`, held by this test until it is dropped.
fn hold_lock(rig: &Rig) -> File {
    let mut path = rig.ctx.paths.installed_json.as_os_str().to_owned();
    path.push(".lock");
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .unwrap();
    file.try_lock().expect("the lock is free");
    file
}

/// legendary recorded the game and exited 0 after a full disk: the install failed, the record is taken back, the files
/// stay, and nothing else is started.
#[tokio::test]
async fn a_failed_install_is_forgotten_and_keeps_its_files() {
    let (rig, lines) = logged();
    write_installed(&rig, &installed_with(&rig, None));
    let file = rig.home.root().join("Games").join(APP).join("data.pak");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"half").unwrap();
    let full = case(
        rig.tmp.path(),
        "disk-full",
        DISK_FULL_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_install(&rig, &full).await;

    assert_eq!(
        answer,
        json!({ "status": "error", "error": REPORTED, "cause": "diskFull" })
    );
    assert_eq!(installed_now(&rig), installed_with(&rig, None));
    assert!(!library_says_installed(&rig));
    assert_eq!(std::fs::read(&file).unwrap(), b"half");
    assert_eq!(rig.spawn_count(), 1, "something else was started");
    assert!(lines.having("Finished installing").is_empty());
    assert_eq!(
        lines.having("Failed to install"),
        [format!("Error Failed to install {APP}: {REPORTED}")]
    );
}

#[tokio::test]
async fn an_install_that_legendary_says_failed_is_forgotten() {
    let (rig, _lines) = logged();
    let failed = case(
        rig.tmp.path(),
        "failed",
        FAILED_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_install(&rig, &failed).await;

    assert_eq!(answer, json!({ "status": "error", "error": REPORTED }));
    assert!(installed_now(&rig).get(APP).is_none());
    assert!(!library_says_installed(&rig));
}

#[tokio::test]
async fn an_install_nothing_confirms_is_kept_and_marked() {
    let (rig, lines) = logged();
    let silent = case(
        rig.tmp.path(),
        "no-proof",
        NO_PROOF_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_install(&rig, &silent).await;

    assert_eq!(answer, json!({ "status": "done", "unconfirmed": true }));
    assert_eq!(installed_now(&rig), installed_with(&rig, Some("2.0")));
    assert!(lines.having("Finished installing").is_empty());
    assert_eq!(
        lines.having("did not confirm"),
        [format!(
            "Warning Installed {APP}, but legendary did not confirm it"
        )]
    );
}

#[tokio::test]
async fn a_recorded_install_is_done_and_logs_its_end() {
    let (rig, lines) = logged();

    let answer = run_install(&rig, &transcript("install-capture-title")).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(lines.having("Finished installing").len(), 1);
}

/// A run that legendary ended itself, before it recorded anything, leaves the file as it is: no lock and no write.
#[tokio::test]
async fn a_failed_install_that_recorded_nothing_writes_nothing() {
    let (rig, _lines) = logged();
    write_installed(&rig, &installed_with(&rig, None));
    let path = &rig.ctx.paths.installed_json;
    let modified = || std::fs::metadata(path).unwrap().modified().unwrap();
    let (bytes, time) = (std::fs::read(path).unwrap(), modified());
    let refused = case(
        rig.tmp.path(),
        "no-space",
        &[(
            "stdout",
            " ! Failure: Not enough available disk space! 1 GiB / 2 GiB\n",
        )],
        1,
        None,
        false,
    );

    let answer = run_install(&rig, &refused).await;

    assert_eq!(answer["status"], "error");
    assert_eq!(answer["cause"], "diskFull");
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(modified(), time);
    assert!(!rig
        .ctx
        .paths
        .config_dir
        .join("installed.json.lock")
        .exists());
}

/// Runs the stub over `second` from the second run on, and notes at each run's start whether `APP` was recorded.
struct NextCase {
    inner: CallRunnerSeam,
    installed_json: PathBuf,
    second: PathBuf,
    recorded_at_start: Mutex<Vec<bool>>,
}

impl LegendaryRunner for NextCase {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        let recorded = std::fs::read_to_string(&self.installed_json)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|installed| installed.get(APP).is_some());
        let mut runs = self.recorded_at_start.lock().unwrap();
        runs.push(recorded);
        let mut host = host.clone();
        if runs.len() > 1 {
            host.env.insert(
                "GAMELIB_LEGENDARY_STUB_CASE".to_string(),
                self.second.to_string_lossy().into_owned(),
            );
        }
        Box::pin(async move { self.inner.run(args, &host, sink).await })
    }
}

#[tokio::test]
async fn the_memory_error_retry_starts_from_the_record_as_it_was() {
    let (mut rig, _lines) = logged();
    write_installed(&rig, &installed_with(&rig, None));
    let first = case(
        rig.tmp.path(),
        "memory-error",
        &[
            ("stderr", "MemoryError: Unable to allocate\n"),
            FAILED_LINES[0],
        ],
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );
    let runner = Arc::new(NextCase {
        inner: CallRunnerSeam::new(rig.ctx.launch.clone()),
        installed_json: rig.ctx.paths.installed_json.clone(),
        second: transcript("install-capture-title"),
        recorded_at_start: Mutex::new(Vec::new()),
    });
    rig.ctx = rig.ctx.clone().with_runner(runner.clone());

    let answer = run_install(&rig, &first).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(*runner.recorded_at_start.lock().unwrap(), [false, false]);
    assert_eq!(installed_now(&rig), installed_with(&rig, None));
}

/// The record of before the run cannot be had, so the retry would start over legendary's own: no second run.
#[tokio::test]
async fn the_memory_error_retry_is_not_started_when_the_record_cannot_be_put_back() {
    let (rig, lines) = logged();
    std::fs::write(&rig.ctx.paths.installed_json, "not json").unwrap();
    let first = case(
        rig.tmp.path(),
        "memory-error",
        &[("stderr", "MemoryError: Unable to allocate\n")],
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_install(&rig, &first).await;

    assert_eq!(answer, json!({ "status": "error", "error": REPORTED }));
    assert_eq!(rig.spawn_count(), 1);
    assert_eq!(
        lines.having("Could not put back"),
        [format!(
            "Error Could not put back the installed record of {APP}"
        )]
    );
}

#[tokio::test]
async fn an_aborted_install_leaves_the_record_as_the_run_left_it() {
    let (rig, _lines) = logged();
    let left = installed_with(&rig, Some("2.0"));
    let held = case(
        rig.tmp.path(),
        "held-failed",
        DISK_FULL_LINES,
        0,
        Some(&left),
        true,
    );
    let args = [install_args(&rig), rig.host(&held)];
    let install = dispatch("legendary_install", &args, &rig.ctx);
    let canceller = async {
        wait_for("the record", Duration::from_secs(30), || {
            records(&rig, &left)
        })
        .await;
        assert!(run_abort(&rig.ctx.launch, APP));
    };
    let (answer, ()) = tokio::join!(install, canceller);

    assert_eq!(answer, Ok(json!({ "status": "abort" })));
    assert_eq!(installed_now(&rig), left);
}

/// A lock that another task lets go of only delays the put-back.
#[tokio::test]
async fn a_failed_install_waits_for_the_lock() {
    let (rig, lines) = logged();
    let full = case(
        rig.tmp.path(),
        "disk-full",
        DISK_FULL_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );
    let lock = hold_lock(&rig);
    let started = Instant::now();
    let release = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            installed_now(&rig).get(APP).is_some(),
            "written without the lock"
        );
        drop(lock);
    };

    let (answer, ()) = tokio::join!(run_install(&rig, &full), release);

    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(answer["cause"], "diskFull");
    assert!(installed_now(&rig).get(APP).is_none());
    assert!(lines.having("Could not put back").is_empty());
}

/// A lock that is never let go: the put-back gives up after its bound, says so once, and the answer is the failure.
#[tokio::test]
async fn a_put_back_gives_up_on_a_lock_that_stays_held() {
    let (rig, lines) = logged();
    let left = installed_with(&rig, Some("2.0"));
    let full = case(
        rig.tmp.path(),
        "disk-full",
        DISK_FULL_LINES,
        0,
        Some(&left),
        false,
    );
    let _lock = hold_lock(&rig);

    let answer = run_install(&rig, &full).await;

    assert_eq!(
        answer,
        json!({ "status": "error", "error": REPORTED, "cause": "diskFull" })
    );
    assert_eq!(installed_now(&rig), left);
    assert_eq!(
        lines.having("Could not put back"),
        [format!(
            "Error Could not put back the installed record of {APP}: another task is changing the installed games"
        )]
    );
}

/// `installed.json` with `APP` at `version`, loaded into the library.
fn installed_at(rig: &Rig, version: &str) {
    write_installed(rig, &installed_with(rig, Some(version)));
    library::init(&rig.ctx);
}

/// What a failed run leaves of the record of before: the whole old entry, marked for repair.
fn marked(rig: &Rig, version: &str) -> Value {
    let mut installed = installed_with(rig, Some(version));
    installed[APP]["needs_verification"] = json!(true);
    installed
}

async fn run_update(rig: &Rig, case: &Path) -> Value {
    let args = [json!({ "appName": APP }), rig.host(case)];
    within("the update", dispatch("legendary_update", &args, &rig.ctx))
        .await
        .expect("the update answered an error text")
}

/// Whether `installed.json` holds the whole of `want`: the stub is not in the middle of writing it any more.
fn records(rig: &Rig, want: &Value) -> bool {
    std::fs::read_to_string(&rig.ctx.paths.installed_json)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|installed| installed == *want)
}

/// Runs `op` over a held case, waits until the stub has started and written what it writes, looks with `while_held`,
/// and cancels.
async fn while_held(rig: &Rig, op: &str, case: &Path, while_held: impl FnOnce()) {
    let args = [json!({ "appName": APP }), rig.host(case)];
    let run = dispatch(op, &args, &rig.ctx);
    let driver = async {
        let meta: Value =
            serde_json::from_str(&std::fs::read_to_string(case.join("meta.json")).unwrap())
                .unwrap();
        wait_for("the stub to hold", Duration::from_secs(30), || {
            std::fs::read_to_string(rig.record())
                .is_ok_and(|text| serde_json::from_str::<Value>(&text).is_ok())
                && meta.get("installed").is_none_or(|want| records(rig, want))
        })
        .await;
        while_held();
        let started = Instant::now();
        while !run_abort(&rig.ctx.launch, APP) {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "no run to cancel"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let (answer, ()) = within("the held run", async { tokio::join!(run, driver) }).await;
    let answer = answer.expect("the held run answered an error text");
    match op {
        "legendary_update" => assert_eq!(answer, json!({ "status": "abort" })),
        _ => assert_eq!(answer["abort"], true),
    }
}

/// legendary recorded the new version and exited 0 after its download manager died: the game keeps its old record,
/// marked, and the next update repairs and updates in one run.
#[tokio::test]
async fn a_failed_update_keeps_the_old_version_and_the_next_one_repairs_it() {
    let (rig, emitter, _ui) = Rig::wired(Shutdown::new());
    prepared(&rig);
    installed_at(&rig, "1.0");
    let failed = case(
        rig.tmp.path(),
        "died",
        MANAGER_DIED_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_update(&rig, &failed).await;

    assert_eq!(answer, json!({ "status": "error", "cause": "diskFull" }));
    assert_eq!(installed_now(&rig), marked(&rig, "1.0"));
    let info = library::game_info(&rig.ctx, APP, false)
        .expect("the metadata is readable")
        .expect("the title is in the library")
        .to_value();
    assert_eq!(info["install"]["version"], "1.0");
    assert_eq!(info["is_installed"], true);
    let told: Vec<Value> = emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "gameStatusUpdate")
        .map(|(_, args)| args[0]["status"].clone())
        .collect();
    assert_eq!(told, [json!("updating"), json!("done")]);

    let repaired = installed_with(&rig, Some("2.0"));
    let done = case(
        rig.tmp.path(),
        "done",
        DONE_LINES,
        0,
        Some(&repaired),
        false,
    );
    let answer = run_update(&rig, &done).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(
        rig.recorded()["argv"],
        json!([
            "update",
            APP,
            "-y",
            "--skip-sdl",
            "--skip-dlcs",
            "--repair-and-update"
        ])
    );
    assert_eq!(installed_now(&rig), repaired);
}

#[tokio::test]
async fn an_update_nothing_confirms_is_kept_and_marked() {
    let (rig, lines) = logged();
    installed_at(&rig, "1.0");
    let silent = case(
        rig.tmp.path(),
        "no-proof",
        NO_PROOF_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );

    let answer = run_update(&rig, &silent).await;

    assert_eq!(answer, json!({ "status": "done", "unconfirmed": true }));
    assert_eq!(
        rig.recorded()["argv"],
        json!(["update", APP, "-y", "--skip-sdl", "--skip-dlcs"]),
        "a game with no mark is updated as before"
    );
    assert_eq!(installed_now(&rig), installed_with(&rig, Some("2.0")));
    assert!(lines.having("Finished updating").is_empty());
    assert_eq!(
        lines.having("did not confirm"),
        [format!(
            "Warning Updated {APP}, but legendary did not confirm it"
        )]
    );
}

#[tokio::test]
async fn an_update_with_nothing_to_download_is_done() {
    let (rig, lines) = logged();
    installed_at(&rig, "1.0");
    let nothing = case(
        rig.tmp.path(),
        "nothing",
        &[(
            "stderr",
            "[cli] INFO: Download size is 0, the game is either already up to date or has not changed. Exiting...\n",
        )],
        0,
        None,
        false,
    );

    let answer = run_update(&rig, &nothing).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(lines.having("Finished updating").len(), 1);
}

#[tokio::test]
async fn an_update_that_could_not_take_the_lock_failed_and_writes_nothing() {
    let (rig, lines) = logged();
    installed_at(&rig, "1.0");
    let path = &rig.ctx.paths.installed_json;
    let modified = || std::fs::metadata(path).unwrap().modified().unwrap();
    let (bytes, time) = (std::fs::read(path).unwrap(), modified());
    let busy = case(
        rig.tmp.path(),
        "busy",
        &[(
            "stderr",
            "[cli] CRITICAL: Failed to acquire installed data lock, only one instance of Legendary may install/import/move applications at a time.\n",
        )],
        0,
        None,
        false,
    );

    let answer = run_update(&rig, &busy).await;

    assert_eq!(answer, json!({ "status": "error" }));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(modified(), time);
    assert_eq!(
        lines.having("Failed to update"),
        [format!("Error Failed to update {APP}: {REPORTED}")]
    );
}

#[tokio::test]
async fn an_aborted_update_leaves_the_record_as_the_run_left_it() {
    let (rig, _lines) = logged();
    installed_at(&rig, "1.0");
    let left = installed_with(&rig, Some("2.0"));
    let held = case(
        rig.tmp.path(),
        "held-died",
        MANAGER_DIED_LINES,
        0,
        Some(&left),
        true,
    );

    while_held(&rig, "legendary_update", &held, || {}).await;

    assert_eq!(installed_now(&rig), left);
}

/// A DLC of `APP` that is installed, one that is owned and not installed, and an installed DLC of another game.
const DLC: &str = "installed-dlc";
const DLC_LEFT_OUT: &str = "left-out-dlc";
const DLC_OF_ANOTHER: &str = "dlc-of-another-game";

/// `installed` with the two installed DLC at `version`. The one of `APP` still names the folder the game was moved from.
fn with_dlc(rig: &Rig, mut installed: Value, version: &str) -> Value {
    for dlc in [DLC, DLC_OF_ANOTHER] {
        installed[dlc] = record_of(rig.home.root(), dlc, version);
        installed[dlc]["is_dlc"] = json!(true);
    }
    installed
}

/// `APP` and its DLC installed at 1.0, with the metadata that names each DLC's base game.
fn with_dlc_installed(rig: &Rig) {
    write_installed(rig, &with_dlc(rig, installed_with(rig, Some("1.0")), "1.0"));
    for (dlc, base) in [
        (DLC, APP),
        (DLC_LEFT_OUT, APP),
        (DLC_OF_ANOTHER, OTHER_GAME),
    ] {
        let metadata = json!({ "app_name": dlc, "app_title": dlc, "metadata": {
            "namespace": "ns", "title": dlc, "categories": [{ "path": "addons" }], "keyImages": [],
            "customAttributes": {}, "releaseInfo": [{ "appId": dlc, "platform": ["Windows"] }],
            "mainGameItem": { "releaseInfo": [{ "appId": base, "platform": ["Windows"] }] },
        } });
        let file = rig.ctx.paths.metadata_dir.join(format!("{dlc}.json"));
        std::fs::write(file, metadata.to_string()).unwrap();
        stores::set_install_info(&rig.ctx, dlc, stdout_json("info-json-installed").into()).unwrap();
    }
    library::init(&rig.ctx);
}

/// `assets.json`: what the account owns on Windows, each at `version`.
fn owns(rig: &Rig, apps: &[&str], version: &str) {
    let assets: Vec<Value> = apps
        .iter()
        .map(|app| json!({ "app_name": app, "build_version": version }))
        .collect();
    std::fs::write(
        &rig.ctx.paths.assets_json,
        json!({ "Windows": assets }).to_string(),
    )
    .unwrap();
}

/// A DLC the account no longer has cannot be updated: it is left as it is, and the game's update is still done.
#[tokio::test]
async fn a_dlc_the_account_no_longer_has_is_left_alone() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);
    owns(&rig, &[APP, DLC_LEFT_OUT], "2.0");
    let done = case(rig.tmp.path(), "done", DONE_LINES, 0, None, false);

    let answer = run_update(&rig, &done).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(rig.spawn_count(), 1);
}

/// An outdated DLC has no card of its own, so it is offered as an update of its game, once.
#[tokio::test]
async fn an_outdated_dlc_is_offered_as_an_update_of_its_game() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);
    let of_app = (APP, "2.0 + installed-dlc=2.0");
    let of_other = (OTHER_GAME, "2.0 + dlc-of-another-game=2.0");

    owns(&rig, &[APP, DLC, OTHER_GAME, DLC_OF_ANOTHER], "2.0");
    assert_eq!(offered(&rig), [named(of_app), named(of_other)]);

    let mut installed = with_dlc(&rig, installed_with(&rig, Some("2.0")), "2.0");
    installed[OTHER_GAME]["version"] = json!("2.0");
    write_installed(&rig, &installed);
    assert!(offered(&rig).is_empty());

    // The game was updated and its DLC failed: the same version is on offer as before.
    installed[DLC]["version"] = json!("1.0");
    write_installed(&rig, &installed);
    assert_eq!(offered(&rig), [named(of_app)]);

    // A new version of either is another one.
    owns_each(&rig, &[(APP, json!("2.0")), (DLC, json!("3.0"))]);
    assert_eq!(offered(&rig), [named((APP, "2.0 + installed-dlc=3.0"))]);
    owns_each(&rig, &[(APP, json!("3.0")), (DLC, json!("3.0"))]);
    assert_eq!(offered(&rig), [named((APP, "3.0 + installed-dlc=3.0"))]);
}

/// The version on offer names every installed DLC of the game in the order of `installed.json`, outdated or not, and
/// nothing the account's assets do not say.
#[tokio::test]
async fn the_version_on_offer_is_made_of_what_the_assets_say() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);

    let mut installed = with_dlc(&rig, installed_with(&rig, Some("1.0")), "1.0");
    installed[DLC_LEFT_OUT] = record_of(rig.home.root(), DLC_LEFT_OUT, "2.0");
    installed[DLC_LEFT_OUT]["is_dlc"] = json!(true);
    write_installed(&rig, &installed);
    owns(&rig, &[APP, DLC, DLC_LEFT_OUT], "2.0");
    let both = (APP, "2.0 + installed-dlc=2.0 + left-out-dlc=2.0");
    assert_eq!(offered(&rig), [named(both)]);

    owns_each(&rig, &[(APP, Value::Null), (DLC, json!("2.0"))]);
    assert_eq!(offered(&rig), [named((APP, "installed-dlc=2.0"))]);
    owns_each(&rig, &[(APP, json!(3))]);
    assert_eq!(offered(&rig), [named((APP, "3"))]);
    owns_each(&rig, &[(APP, Value::Null)]);
    assert_eq!(offered(&rig), [(APP.to_string(), None)]);
}

/// A game without installed DLC has its own version on offer, and so has a DLC whose base game is not installed, which is
/// listed as itself.
#[tokio::test]
async fn the_version_on_offer_without_a_dlc_is_the_games_own() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);
    owns(&rig, &[APP, OTHER_GAME, DLC], "9.0");

    write_installed(&rig, &installed_with(&rig, Some("1.0")));
    assert_eq!(
        offered(&rig),
        [named((APP, "9.0")), named((OTHER_GAME, "9.0"))]
    );

    let mut alone = json!({ DLC: record_of(rig.home.root(), DLC, "1.0") });
    alone[DLC]["is_dlc"] = json!(true);
    write_installed(&rig, &alone);
    assert_eq!(offered(&rig), [named((DLC, "9.0"))]);
}

/// What the update check offers: each game's name with the version on offer.
fn offered(rig: &Rig) -> Vec<(String, Option<String>)> {
    gamelib_legendary::disk::assets::check(&rig.ctx)
        .ok()
        .unwrap()
        .into_iter()
        .map(|game| (game.app_name, game.target))
        .collect()
}

/// An entry of [`offered`] with a named version.
fn named((app, target): (&str, &str)) -> (String, Option<String>) {
    (app.to_string(), Some(target.to_string()))
}

/// `assets.json`: what the account owns on Windows, each with its own `build_version`.
fn owns_each(rig: &Rig, apps: &[(&str, Value)]) {
    let assets: Vec<Value> = apps
        .iter()
        .map(|(app, version)| json!({ "app_name": app, "build_version": version }))
        .collect();
    std::fs::write(
        &rig.ctx.paths.assets_json,
        json!({ "Windows": assets }).to_string(),
    )
    .unwrap();
}

/// The argv the stub was run with for `app`'s own case in `case`.
fn argv_for(case: &Path, app: &str) -> Value {
    let text = std::fs::read_to_string(case.join(app).join("record.json"))
        .unwrap_or_else(|_| panic!("no run for {app}"));
    serde_json::from_str::<Value>(&text).unwrap()["argv"].clone()
}

/// legendary's update installs every DLC the account owns unless it is told not to. GameLib tells it, and updates the DLC
/// that is installed on its own.
#[tokio::test]
async fn an_update_updates_the_installed_dlc_and_installs_no_other() {
    let (rig, lines) = logged();
    with_dlc_installed(&rig);
    let done = case(rig.tmp.path(), "done", DONE_LINES, 0, None, false);
    case(&done, DLC, DONE_LINES, 0, None, false);

    let answer = run_update(&rig, &done).await;

    assert_eq!(answer, json!({ "status": "done" }));
    assert_eq!(rig.spawn_count(), 2);
    assert_eq!(
        argv_for(&done, DLC),
        json!(["update", DLC, "-y", "--skip-sdl", "--skip-dlcs"])
    );
    assert_eq!(lines.having("Finished updating").len(), 2);
}

/// A DLC that fails keeps its own old record, marked; the game keeps its new one, and the answer says that it failed.
#[tokio::test]
async fn a_failing_dlc_puts_back_only_its_own_record() {
    let (rig, lines) = logged();
    with_dlc_installed(&rig);
    let game_updated = with_dlc(&rig, installed_with(&rig, Some("2.0")), "1.0");
    let mut dlc_updated = game_updated.clone();
    dlc_updated[DLC]["version"] = json!("2.0");
    let run = case(
        rig.tmp.path(),
        "dlc-fails",
        DONE_LINES,
        0,
        Some(&game_updated),
        false,
    );
    case(&run, DLC, DISK_FULL_LINES, 0, Some(&dlc_updated), false);

    let answer = run_update(&rig, &run).await;

    assert_eq!(answer, json!({ "status": "error", "cause": "diskFull" }));
    let mut expected = game_updated;
    expected[DLC]["needs_verification"] = json!(true);
    assert_eq!(installed_now(&rig), expected);
    assert_eq!(
        lines.having("Failed to update"),
        [format!("Error Failed to update {DLC}: {REPORTED}")]
    );

    // The next update repairs what the failed one left.
    let run = case(rig.tmp.path(), "retry", DONE_LINES, 0, None, false);
    case(&run, DLC, DONE_LINES, 0, None, false);
    assert_eq!(run_update(&rig, &run).await, json!({ "status": "done" }));
    assert_eq!(
        argv_for(&run, DLC),
        json!([
            "update",
            DLC,
            "-y",
            "--skip-sdl",
            "--skip-dlcs",
            "--repair-and-update"
        ])
    );
}

#[tokio::test]
async fn a_failed_game_update_does_not_go_on_to_its_dlc() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);
    let failed = case(rig.tmp.path(), "failed", FAILED_LINES, 0, None, false);

    let answer = run_update(&rig, &failed).await;

    assert_eq!(answer, json!({ "status": "error" }));
    assert_eq!(rig.spawn_count(), 1);
}

/// The cancel of the game's update ends the run of its DLC.
#[tokio::test]
async fn a_cancel_while_the_dlc_is_updated_is_an_abort() {
    let (rig, _lines) = logged();
    with_dlc_installed(&rig);
    let run = case(rig.tmp.path(), "dlc-held", DONE_LINES, 0, None, false);
    let held = case(&run, DLC, &[], 0, None, true);
    let canceller = async {
        wait_for("the run of the DLC", Duration::from_secs(30), || {
            held.join("record.json").is_file()
        })
        .await;
        wait_for("the cancel", Duration::from_secs(30), || {
            run_abort(&rig.ctx.launch, APP)
        })
        .await;
    };

    let (answer, ()) = tokio::join!(run_update(&rig, &run), canceller);

    assert_eq!(answer, json!({ "status": "abort" }));
}

/// legendary's folder of leftovers, holding `APP`'s list of checked files (naming a file that is not there), its resume
/// file and another game's list.
fn leftovers(rig: &Rig) -> (PathBuf, PathBuf, PathBuf) {
    let tmp = rig.ctx.paths.config_dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let files = (
        tmp.join(format!("{APP}.repair")),
        tmp.join(format!("{APP}.resume")),
        tmp.join(format!("{OTHER_GAME}.repair")),
    );
    for file in [&files.0, &files.1, &files.2] {
        std::fs::write(file, "0123abcd:Game/missing.pak\n").unwrap();
    }
    files
}

fn verify_argv() -> Value {
    json!(["repair", APP, "-y", "--skip-sdl"])
}

#[tokio::test]
async fn a_verify_removes_the_leftover_list_before_legendary_starts() {
    let (rig, _lines) = logged();
    let (list, resume, other) = leftovers(&rig);
    let held = case(rig.tmp.path(), "held-verify", NO_PROOF_LINES, 0, None, true);

    while_held(&rig, "legendary_repair", &held, || {
        assert_eq!(rig.recorded()["argv"], verify_argv());
        assert!(!list.exists(), "legendary would not hash the files");
        assert!(resume.exists());
        assert!(other.exists());
    })
    .await;
}

#[tokio::test]
async fn a_verify_with_no_leftover_takes_no_lock() {
    let (rig, _lines) = logged();
    let args = [
        json!({ "appName": APP }),
        rig.host(&quiet_case(rig.tmp.path())),
    ];

    let answer = within("the verify", dispatch("legendary_repair", &args, &rig.ctx)).await;

    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(rig.recorded()["argv"], verify_argv());
    assert!(!rig
        .ctx
        .paths
        .config_dir
        .join("installed.json.lock")
        .exists());
}

/// Another legendary holds the lock and may be using the list, so it stays; legendary then refuses this run itself.
#[tokio::test]
async fn a_verify_leaves_the_list_of_a_run_that_holds_the_lock() {
    let (rig, _lines) = logged();
    let (list, _resume, _other) = leftovers(&rig);
    let _lock = hold_lock(&rig);
    let args = [
        json!({ "appName": APP }),
        rig.host(&quiet_case(rig.tmp.path())),
    ];

    let answer = within("the verify", dispatch("legendary_repair", &args, &rig.ctx)).await;

    assert!(answer.is_ok(), "{answer:?}");
    assert!(list.exists());
    assert_eq!(rig.spawn_count(), 1);
    assert_eq!(rig.recorded()["argv"], verify_argv());
}

#[tokio::test]
async fn a_verify_whose_leftover_cannot_be_removed_warns_and_runs() {
    let (rig, lines) = logged();
    let list = rig
        .ctx
        .paths
        .config_dir
        .join("tmp")
        .join(format!("{APP}.repair"));
    std::fs::create_dir_all(&list).unwrap();
    let args = [
        json!({ "appName": APP }),
        rig.host(&quiet_case(rig.tmp.path())),
    ];

    let answer = within("the verify", dispatch("legendary_repair", &args, &rig.ctx)).await;

    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(rig.spawn_count(), 1);
    let warned = lines.having("repair file");
    assert_eq!(warned.len(), 1, "{warned:?}");
    let head = format!("Warning Could not remove legendary's repair file for {APP} (");
    assert!(warned[0].starts_with(&head), "{warned:?}");
    assert!(!warned[0].contains(&*rig.home.root().to_string_lossy()));
}

/// The list carries a stopped repair-and-update on, so an update keeps it; a failed run that legendary recorded takes
/// it away, as the list can name a file whose write failed.
#[tokio::test]
async fn an_update_keeps_the_list_until_a_run_it_recorded_fails() {
    let (rig, _lines) = logged();
    write_installed(&rig, &marked(&rig, "1.0"));
    library::init(&rig.ctx);
    let (list, resume, other) = leftovers(&rig);
    let repair_and_update = json!([
        "update",
        APP,
        "-y",
        "--skip-sdl",
        "--skip-dlcs",
        "--repair-and-update"
    ]);
    let held = case(rig.tmp.path(), "held-update", NO_PROOF_LINES, 0, None, true);

    while_held(&rig, "legendary_update", &held, || {
        assert_eq!(rig.recorded()["argv"], repair_and_update);
        assert!(list.exists(), "the stopped repair could not carry on");
    })
    .await;
    assert!(list.exists(), "a cancel took the list");

    let failed = case(
        rig.tmp.path(),
        "died",
        MANAGER_DIED_LINES,
        0,
        Some(&installed_with(&rig, Some("2.0"))),
        false,
    );
    let answer = run_update(&rig, &failed).await;

    assert_eq!(answer["status"], "error");
    assert!(!list.exists());
    assert!(resume.exists());
    assert!(other.exists());
    assert_eq!(installed_now(&rig), marked(&rig, "1.0"));
}
