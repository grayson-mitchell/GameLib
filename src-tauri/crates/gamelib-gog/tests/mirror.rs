//! The library mirror's frame feed (92-18, `mirror.rs`): one `gogLibraryChanged` frame per changing commit and none for a no-op,
//! the pinned keys, the installed overlay in every frame, and a CLI run (no UI) that queues nothing.

mod library_golden;

use std::sync::Arc;
use std::time::Duration;

use gamelib_gog::library::overlay;
use gamelib_gog::mirror::{full_pending, queued, snapshot, wait_idle, GOG_MIRROR_FRAME_CHANNEL};
use gamelib_gog::stores::{store, GogStore};
use gamelib_store::json::Json;
use library_golden::{quick, Quick, RecordingUi};
use serde_json::{json, Value};

const BOUND: Duration = Duration::from_secs(10);

fn installed_entry(app: &str, version: &str) -> Value {
    json!({
        "appName": app,
        "install_path": "/games/alpha",
        "executable": "/games/alpha",
        "install_size": "1.00 GB",
        "is_dlc": false,
        "version": version,
        "platform": "osx",
        "buildId": "1",
        "language": "en-US",
        "installedDLCs": [],
        "installedWithDLCs": false
    })
}

fn set_installed(q: &Quick, entries: Vec<Value>) {
    store(&q.ctx, GogStore::Installed)
        .expect("the installed store")
        .set("installed", Json::from(Value::Array(entries)))
        .expect("the write");
}

fn library_entry(app: &str) -> Json {
    Json::from(json!({
        "runner": "gog", "app_name": app, "title": "Alpha", "install": { "is_dlc": false },
        "is_installed": false, "folder_name": ""
    }))
}

fn with_ui() -> (Quick, Arc<RecordingUi>) {
    let ui = Arc::new(RecordingUi::default());
    (quick(Some(ui.clone())), ui)
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .expect("an object")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

#[test]
fn a_changing_commit_sends_one_frame_and_a_commit_that_changes_nothing_sends_none() {
    let (q, ui) = with_ui();
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["rev"], 1);
    assert_eq!(frames[0]["full"], false);
    assert_eq!(frames[0]["installed"][0]["appName"], "1000000001");
    assert_eq!(frames[0]["installed"][0]["info"]["version"], "1.0");

    // The same file again: nothing moved, so nothing is sent and the revision stays.
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    assert_eq!(ui.library_frames().len(), 1);
    assert_eq!(snapshot(&q.ctx).rev, 1);

    set_installed(&q, vec![installed_entry("1000000001", "2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[1]["rev"], 2);
    assert_eq!(frames[1]["installed"][0]["info"]["version"], "2.0");
    // Everything went out on the one channel.
    assert!(ui
        .frames
        .lock()
        .unwrap()
        .iter()
        .all(|(channel, _)| channel == GOG_MIRROR_FRAME_CHANNEL));
}

#[test]
fn a_frame_has_exactly_the_pinned_keys() {
    let (q, ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frame = &ui.library_frames()[0];
    assert_eq!(
        keys(frame),
        [
            "full",
            "games",
            "installed",
            "removedGames",
            "removedInstalled",
            "rev"
        ]
    );
    assert_eq!(keys(&frame["installed"][0]), ["appName", "info"]);
    assert_eq!(
        keys(&snapshot(&q.ctx).to_value()),
        ["games", "installed", "rev"]
    );
}

#[test]
fn a_frame_carries_the_installed_overlay_and_app_name_stays_a_string() {
    let (q, ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1192621307".to_string(), library_entry("1192621307"));
    set_installed(&q, vec![installed_entry("1192621307", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frame = &ui.library_frames()[0];
    // The library entry was not touched by the install, but the game the frame names is the one a read answers.
    assert_eq!(frame["games"][0]["is_installed"], true);
    assert_eq!(frame["games"][0]["install"]["install_path"], "/games/alpha");
    assert!(frame["games"][0]["app_name"].is_string());
    assert!(frame["installed"][0]["appName"].is_string());
    let snap = snapshot(&q.ctx).to_value();
    assert_eq!(snap["games"][0]["is_installed"], true);
    // Removing the install flips the game again, in a frame of its own.
    set_installed(&q, vec![]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[1]["removedInstalled"][0], "1192621307");
    assert_eq!(frames[1]["games"][0]["is_installed"], false);
}

#[test]
fn a_context_with_no_ui_bumps_the_revision_and_queues_nothing() {
    let q = quick(None);
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(snapshot(&q.ctx).rev, 1);
    assert_eq!(queued(&q.ctx), 0);
    assert!(!full_pending(&q.ctx));
    // No writer was started, so nothing holds the exit open.
    assert_eq!(
        q.ctx.shutdown().drain(Duration::from_millis(100)),
        Vec::<&str>::new()
    );
}
