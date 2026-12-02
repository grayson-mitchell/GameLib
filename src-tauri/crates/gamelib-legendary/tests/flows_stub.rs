//! `legendary_install` on a real process (91-14, D-17): the crate's install op runs `gamelib-legendary-stub` through the
//! production seam (`CallRunnerSeam` over `call_runner`, a `SpawnClass::Helper` child) and these tests prove, from
//! outside, what the golden replay cannot: progress that streams, a cancel that ends the run and leaves no process, a
//! second install of the same app that is not joined to the first, and an install in flight at shutdown.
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
use gamelib_engine::testing::UiEvent;
use gamelib_launch::runner::call_runner::run_abort;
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

/// Ends a process the hard way (the survivor of the second-install test, which no abort id names any more).
fn kill_pid(pid: u32) {
    #[cfg(unix)]
    let _ = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
    #[cfg(not(unix))]
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .status();
}

/// (a) The stub replays the real install transcript; the renderer is sent `progressUpdate` messages, the sidecar one
/// `legendaryProgress` frame for each, and the answer is `done` with the argv the TS builds.
#[tokio::test]
async fn install_streams_progress() {
    let (rig, emitter, ui) = Rig::wired(Shutdown::new());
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
    let frames: Vec<Value> = ui
        .events()
        .into_iter()
        .filter_map(|event| match event {
            UiEvent::SendToSidecar { channel, mut args } if channel == "legendaryProgress" => {
                Some(args.remove(0))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        frames, updates,
        "each update is one frame, with the same payload"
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

/// (c) Spec-less edge, concurrency (explicit): an install of an app whose install is in flight is not joined (it
/// observes), so it spawns a second process, and both carry the app name as abort id. The abort table holds one entry
/// per id, so one cancel ends the later run and the first keeps running (Pitfall 6, filed as a todo).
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
    let second = tokio::spawn({
        let (ctx, args) = (rig.ctx.clone(), args.clone());
        async move { dispatch("legendary_install", &args, &ctx).await }
    });
    wait_for("the second stub", Duration::from_secs(30), || {
        rig.spawn_count() >= 2
    })
    .await;
    assert_eq!(
        rig.spawn_count(),
        2,
        "the second install was joined to the first"
    );
    let pids = rig.spawned_pids();
    assert!(pids.iter().all(|pid| pid_alive(*pid)));

    // One cancel by the shared abort id: it ends one run, the one the table holds (the later one).
    assert!(run_abort(&rig.ctx.launch, APP));
    let (ended, survivor) = (pids[1], pids[0]);
    wait_for("one stub to end", Duration::from_secs(20), || {
        !pid_alive(ended)
    })
    .await;
    assert!(pid_alive(survivor), "the cancel ended both runs");
    assert_eq!(second.await.unwrap(), Ok(json!({ "status": "abort" })));
    assert!(
        !first.is_finished(),
        "the first install ended with the cancel"
    );
    // Nothing names the first run any more: its table entry was replaced and went with the later run.
    assert!(!run_abort(&rig.ctx.launch, APP));

    // Clean up the survivor the hard way: its run answers an error (the stub died of a signal).
    kill_pid(survivor);
    let answer = first.await.unwrap().expect("the install answered");
    assert_eq!(answer["status"], "error");
    wait_for("the survivor to end", Duration::from_secs(20), || {
        !pid_alive(survivor)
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
