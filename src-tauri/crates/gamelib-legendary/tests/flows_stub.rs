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
//! The one test that cancels the process-wide shutdown token is `shutdown_install_stub.rs` (a cancelled token cannot be
//! reset, so it is a binary of its own); the shutdown test here uses the context's own token and ends the stub by its
//! abort id afterwards, as `runner_stub.rs` does.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::testing::RecordingInstallObserver;
use gamelib_engine::testing::UiEvent;
use gamelib_launch::runner::call_runner::{run_abort, RunnerHost};
use gamelib_legendary::library::ReadBounds;
use gamelib_legendary::testing::fixtures_root;
use gamelib_legendary::{dispatch, library, stores};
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
            UiEvent::SendToSidecar { channel, .. } if channel == "legendaryProgress"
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
async fn install_twice_not_joined() {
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

/// A case the stub replays with no output at all and then holds until it is killed: a wedged `legendary info`.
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
