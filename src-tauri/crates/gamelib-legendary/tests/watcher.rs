//! The `installed.json` poll (91.1-15, D-17): a change reaches `refresh_installed`, one new library `rev` and one
//! `refreshLibrary`; the task is bounded by the shutdown token.
//!
//! The file is real and the clock is tokio's paused one, which moves only when every task is asleep: "nothing more was
//! sent" is then a fixed number of polls, however slow the host (91.1 review IN-03). Each write changes the file's
//! length ([`write_state`] holds it), so no test depends on how fine the filesystem's mtime is.

#[allow(dead_code)]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::Rig;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_legendary::watch::{self, WatchTiming};
use serde_json::{json, Value};

const TIMING: WatchTiming = WatchTiming {
    poll: Duration::from_millis(20),
    debounce: Duration::from_millis(60),
};

struct Wired {
    rig: Rig,
    emitter: Arc<RecordingEmitter>,
    shutdown: Shutdown,
}

fn wired() -> Wired {
    let shutdown = Shutdown::new();
    let (rig, emitter, _ui) = Rig::wired(shutdown.clone());
    std::fs::create_dir_all(&rig.ctx.paths.config_dir).unwrap();
    Wired {
        rig,
        emitter,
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
    write_state(w, &entry.to_string());
}

/// Writes `installed.json`, whose length must differ from the one before.
fn write_state(w: &Wired, text: &str) {
    let path = &w.rig.ctx.paths.installed_json;
    let before = std::fs::metadata(path).map(|meta| meta.len()).ok();
    assert_ne!(
        before,
        Some(text.len() as u64),
        "the write keeps the length"
    );
    std::fs::write(path, text).unwrap();
}

fn refresh_pushes(w: &Wired) -> usize {
    w.emitter
        .pushed()
        .iter()
        .filter(|(channel, args)| channel == "refreshLibrary" && args == &vec![json!("legendary")])
        .count()
}

fn rev(w: &Wired) -> u64 {
    w.rig.ctx.library().rev
}

fn installed_names(w: &Wired) -> Vec<String> {
    w.rig
        .ctx
        .library()
        .installed_games
        .keys()
        .cloned()
        .collect()
}

/// Polls `check` until it holds or five seconds of the test's clock pass.
async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "never happened: {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_write_to_installed_json_runs_one_refresh_one_rev_and_one_refresh_library() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    // The boot's `init` has read the file: the watcher starts from that state.
    gamelib_legendary::library::refresh_installed(&ctx);
    assert_eq!(rev(&w), 1, "the boot read is its own write");
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Legendary installs a second title.
    let both = json!({
        "Alpha": serde_json::from_str::<Value>(&std::fs::read_to_string(&ctx.paths.installed_json).unwrap()).unwrap()["Alpha"],
        "Beta": { "app_name": "Beta", "install_path": "/Games/Beta", "platform": "Windows", "title": "Beta", "version": "1" }
    });
    write_state(&w, &both.to_string());

    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    // Give a spurious second refresh the time it would need.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(refresh_pushes(&w), 1, "one change, one refreshLibrary");
    assert_eq!(rev(&w), 2, "the boot read and exactly one for the change");
    assert!(ctx.library().installed_games.contains_key("Beta"));

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn ticks_over_an_unchanged_file_write_nothing() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = rev(&w);
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Fifteen ticks and more, with the file untouched.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(refresh_pushes(&w), 0, "no change, no refreshLibrary");
    assert_eq!(rev(&w), before, "no change, no new rev");

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn two_writes_inside_the_debounce_window_make_one_refresh() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = rev(&w);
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
    assert_eq!(rev(&w), before + 1, "and one write");
    assert_eq!(
        installed_names(&w),
        ["Gamma"],
        "the library holds the settled state only"
    );
    assert!(!ctx.library().installed_games.contains_key("Beta"));

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

/// `watcher-absent-at-boot` (`golden/library/deltas.json`): the TS never started its watcher when `installed.json`
/// did not exist, so the first install after a fresh sign-in was seen only after a restart.
#[tokio::test(start_paused = true)]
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
    assert_eq!(rev(&w), 1);

    w.shutdown.token().cancel();
    handle.await.unwrap();
}

/// `watcher-keeps-installed-on-corrupt` (`golden/library/deltas.json`, T-91.1-34): a poll can land on an `installed.json` that
/// legendary has written only in part. The TS watcher read it as an empty list and emptied the installed set; Rust keeps the set
/// and the `rev` as they were, sends no `refreshLibrary`, and refreshes when the write that completes the file lands.
#[tokio::test(start_paused = true)]
async fn a_truncated_installed_json_keeps_the_installed_set_and_writes_nothing() {
    let w = wired();
    write_installed(&w, "Alpha", "/Games/Alpha");
    let ctx = Arc::new(w.rig.ctx.clone());
    gamelib_legendary::library::refresh_installed(&ctx);
    let before = rev(&w);
    assert!(ctx.library().installed_games.contains_key("Alpha"));
    let handle = watch::start_with(Arc::clone(&ctx), w.shutdown.clone(), TIMING);

    // Legendary is mid-write: the document stops half way and stays so for several debounce windows.
    write_state(&w, "{\"Alpha\": {\"app_name\": \"Alp");
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(refresh_pushes(&w), 0, "nothing refreshed, nothing pushed");
    assert!(
        ctx.library().installed_games.contains_key("Alpha"),
        "the installed set is kept, not emptied"
    );
    assert_eq!(rev(&w), before, "and no write says it emptied");

    // The write completes: a new state, so the refresh runs and the change is written.
    write_installed(&w, "Beta", "/Games/Beta");
    eventually("refreshLibrary legendary", || refresh_pushes(&w) >= 1).await;
    assert!(ctx.library().installed_games.contains_key("Beta"));
    assert!(!ctx.library().installed_games.contains_key("Alpha"));
    assert_eq!(rev(&w), before + 1);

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
    assert_eq!(
        gamelib_legendary::library::init_and_sweep_bounded(&ctx, Duration::from_secs(5)).await,
        gamelib_legendary::library::InitEnd::Finished,
        "a quiet profile finishes"
    );
    assert!(ctx.library().installed_games.contains_key("Alpha"));

    w.shutdown.token().cancel();
    assert_eq!(
        gamelib_legendary::library::init_and_sweep_bounded(&ctx, Duration::from_secs(5)).await,
        gamelib_legendary::library::InitEnd::Cancelled,
        "an exit that began ends the boot init"
    );
}
