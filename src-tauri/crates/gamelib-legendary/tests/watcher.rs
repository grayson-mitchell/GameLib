//! The `installed.json` poll (91.1-15, D-17): a change reaches `refresh_installed`, one mirror frame and one
//! `refreshLibrary`; the task is bounded by the shutdown token.
//!
//! The timings are real and short (a 20 ms poll, a 60 ms debounce): the watcher stats a real file, so a paused clock
//! would prove nothing about the file side, and these durations keep the whole file under a second.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::Rig;
use gamelib_core::shutdown::Shutdown;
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
