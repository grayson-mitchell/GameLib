//! The `installed.json` poll (91.1-15, D-17): a change reaches `refresh_installed`, one mirror frame and one
//! `refreshLibrary`; the task is bounded by the shutdown token.
//!
//! The timings are real and short (a 20 ms poll, a 60 ms debounce): the watcher stats a real file, so a paused clock
//! would prove nothing about the file side, and these durations keep the whole file under a second.

#[allow(dead_code)]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::Rig;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::testing::{RecordingEmitter, RecordingUi, UiEvent};
use gamelib_legendary::mirror::{self, LEGENDARY_MIRROR_FRAME_CHANNEL};
use gamelib_legendary::watch::{self, WatchTiming};
use serde_json::{json, Value};

const TIMING: WatchTiming = WatchTiming {
    poll: Duration::from_millis(20),
    debounce: Duration::from_millis(60),
};

struct Wired {
    rig: Rig,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
    shutdown: Shutdown,
}

fn wired() -> Wired {
    let shutdown = Shutdown::new();
    let (rig, emitter, ui) = Rig::wired(shutdown.clone());
    std::fs::create_dir_all(&rig.ctx.paths.config_dir).unwrap();
    Wired {
        rig,
        emitter,
        ui,
        shutdown,
    }
}

/// `installed.json` holding one Linux title at `install_path`.
fn write_installed(w: &Wired, app: &str, install_path: &str) {
    let entry = json!({
        app: {
            "app_name": app,
            "base_urls": [],
            "can_run_offline": true,
            "egl_guid": format!("{app}-guid"),
            "executable": "game.exe",
            "install_path": install_path,
            "install_size": 1234,
            "install_tags": [],
            "is_dlc": false,
            "launch_parameters": "",
            "needs_verification": false,
            "platform": "Windows",
            "prereq_info": null,
            "requires_ot": false,
            "save_path": null,
            "title": app,
            "version": "1.0.0"
        }
    });
    std::fs::write(&w.rig.ctx.paths.installed_json, entry.to_string()).unwrap();
}

fn refresh_pushes(w: &Wired) -> usize {
    w.emitter
        .pushed()
        .iter()
        .filter(|(channel, args)| channel == "refreshLibrary" && args == &vec![json!("legendary")])
        .count()
}

fn frames(w: &Wired) -> Vec<Value> {
    assert!(
        mirror::wait_idle(&w.rig.ctx, Duration::from_secs(5)),
        "the mirror writer did not go idle"
    );
    w.ui.events()
        .into_iter()
        .filter_map(|event| match event {
            UiEvent::SendToSidecar { channel, args }
                if channel == LEGENDARY_MIRROR_FRAME_CHANNEL =>
            {
                Some(args[0].clone())
            }
            _ => None,
        })
        .collect()
}

/// Polls `check` until it holds or five seconds pass.
async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_to_installed_json_runs_one_refresh_one_frame_and_one_refresh_library() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    // The boot's `init` has read the file: the watcher starts from that state.
    gamelib_legendary::library::refresh_installed(&ctx);
    assert_eq!(frames(&w).len(), 1, "the boot read sent its own frame");
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Legendary installs a second title.
    std::thread::sleep(Duration::from_millis(30));
    let both = json!({
        "Alpha": serde_json::from_str::<Value>(&std::fs::read_to_string(&ctx.paths.installed_json).unwrap()).unwrap()["Alpha"],
        "Beta": { "app_name": "Beta", "install_path": "/Games/Beta", "platform": "Windows", "title": "Beta", "version": "1" }
    });
    std::fs::write(&ctx.paths.installed_json, both.to_string()).unwrap();

    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    // Give a spurious second refresh the time it would need.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(refresh_pushes(&w), 1, "one change, one refreshLibrary");
    let frames = frames(&w);
    assert_eq!(
        frames.len(),
        2,
        "the boot frame and exactly one for the change: {frames:?}"
    );
    assert_eq!(frames[1]["installed"][0]["appName"], "Beta");
    assert!(ctx.library().installed_games.contains_key("Beta"));

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ticks_over_an_unchanged_file_send_nothing() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = frames(&w).len();
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Fifteen ticks and more, with the file untouched.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(refresh_pushes(&w), 0, "no change, no refreshLibrary");
    assert_eq!(frames(&w).len(), before, "no change, no frame");

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_writes_inside_the_debounce_window_make_one_refresh() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = frames(&w).len();
    let timing = WatchTiming {
        poll: Duration::from_millis(20),
        debounce: Duration::from_millis(300),
    };
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), timing);

    // legendary writes the file in pieces: a first state, then the settled one 50 ms later.
    tokio::time::sleep(Duration::from_millis(30)).await;
    write_installed(&w, "Beta", "/Games/B");
    tokio::time::sleep(Duration::from_millis(50)).await;
    write_installed(&w, "Gamma", "/Games/Gamma-with-a-longer-path");

    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(refresh_pushes(&w), 1, "one settled change, one refresh");
    let frames = frames(&w);
    assert_eq!(frames.len(), before + 1, "and one frame: {frames:?}");
    let names: Vec<&str> = frames[before]["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| pair["appName"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Gamma"], "the frame carries the settled state only");
    assert!(!ctx.library().installed_games.contains_key("Beta"));

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

/// `watcher-absent-at-boot` (`golden/library/deltas.json`): the TS never started its watcher when `installed.json`
/// did not exist, so the first install after a fresh sign-in was seen only after a restart.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_installed_json_created_after_boot_is_noticed() {
    let w = wired();
    let ctx = Arc::new(w.rig.ctx.clone());
    assert!(!ctx.paths.installed_json.exists(), "absent at boot");
    gamelib_legendary::library::init(&ctx);
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(refresh_pushes(&w), 0, "an absent file stays quiet");
    write_installed(&w, "Alpha", "/Games/Alpha");

    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    assert!(ctx.library().installed_games.contains_key("Alpha"));
    let frames = frames(&w);
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["installed"][0]["appName"], "Alpha");

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

/// `watcher-keeps-installed-on-corrupt` (`golden/library/deltas.json`, T-91.1-34): a poll can land on an `installed.json` that
/// legendary has written only in part. The TS watcher read it as an empty list and emptied the installed set; Rust keeps the set
/// and the mirror as they were, sends no frame and no `refreshLibrary`, and refreshes when the write that completes the file lands.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_truncated_installed_json_keeps_the_installed_set_and_sends_no_frame() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = frames(&w).len();
    assert!(ctx.library().installed_games.contains_key("Alpha"));
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Legendary is mid-write: the document stops half way and stays so for several debounce windows.
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(
        &ctx.paths.installed_json,
        "{\"Alpha\": {\"app_name\": \"Alp",
    )
    .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(refresh_pushes(&w), 0, "nothing refreshed, nothing pushed");
    assert!(
        ctx.library().installed_games.contains_key("Alpha"),
        "the installed set is kept, not emptied"
    );
    assert_eq!(frames(&w).len(), before, "and no frame says it emptied");

    // The write completes: a new state, so the refresh runs and the change reaches the mirror.
    write_installed(&w, "Beta", "/Games/Beta");
    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    assert!(ctx.library().installed_games.contains_key("Beta"));
    assert!(!ctx.library().installed_games.contains_key("Alpha"));
    let frames = frames(&w);
    assert_eq!(frames.len(), before + 1, "{frames:?}");
    assert_eq!(frames[before]["installed"][0]["appName"], "Beta");

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

/// The watcher holds its registrant while armed and gives it up inside the exit budget when the token is cancelled.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelling_the_token_stops_the_task_and_drops_the_registrant_within_the_exit_budget() {
    let w = wired();
    let ctx = Arc::new(w.rig.ctx.clone());
    // The default, slow poll: the task is asleep on a one-second sleep when the exit begins.
    let handle = watch::start(Arc::clone(&ctx), w.shutdown.clone());

    let shutdown = w.shutdown.clone();
    let held_while_armed = tokio::task::spawn_blocking(move || {
        // A drain of no budget cancels the token and reports who still holds a name: the watcher, at that instant.
        shutdown.drain(Duration::ZERO)
    })
    .await
    .unwrap();
    assert_eq!(held_while_armed, ["legendary-installed-watch"]);

    let started = Instant::now();
    let shutdown = w.shutdown.clone();
    let still_held =
        tokio::task::spawn_blocking(move || shutdown.drain(ExitBudget::DEFAULT.drain_budget()))
            .await
            .unwrap();
    assert!(still_held.is_empty(), "still held: {still_held:?}");
    assert!(
        started.elapsed() < ExitBudget::DEFAULT.drain_budget(),
        "took {:?}",
        started.elapsed()
    );
    tokio::time::timeout(Duration::from_secs(2), handle)
        .await
        .expect("the task ended")
        .unwrap();
}

/// The boot's bounded init (91.1-15, shutdown contract rule 4): it runs to its end over a quiet profile, and an exit
/// that has begun cuts it short instead of running the sweep.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_bounded_boot_init_runs_to_its_end_and_gives_way_to_the_exit() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    assert!(
        gamelib_legendary::library::init_and_sweep_bounded(&ctx, Duration::from_secs(5)).await,
        "a quiet profile finishes"
    );
    assert!(ctx.library().installed_games.contains_key("Alpha"));

    w.shutdown.token().cancel();
    assert!(
        !gamelib_legendary::library::init_and_sweep_bounded(&ctx, Duration::from_secs(5)).await,
        "an exit that began ends the boot init"
    );
}
