//! The Amazon library mirror (92.2-17, D-14): every library write publishes exactly one `nileLibraryChanged` frame with a
//! rising `rev`, a write that changed nothing publishes nothing, a resend is one full frame, a stalled reader collapses the
//! queue to one full frame, and the snapshot op answers the same picture the full frame carries.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use common::*;
use gamelib_engine::sinks::EngineUi;
use gamelib_nile::dispatch;
use gamelib_nile::library::{install_info, load};
use gamelib_nile::mirror::{
    fail_next_writer_spawn, full_pending, overflows, queued, resend_full, snapshot, wait_idle,
    NILE_LIBRARY_FRAME_CHANNEL, NILE_MIRROR_QUEUE_CAP,
};
use serde_json::{json, Value};

const BOUND: Duration = Duration::from_secs(10);

/// A UI that records every frame and can hold the writer inside `send_shell_frame`.
#[derive(Default)]
struct Wire {
    sent: Mutex<Vec<Value>>,
    gate: Mutex<bool>,
    opened: Condvar,
}

impl Wire {
    fn frames(&self) -> Vec<Value> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|frame| frame[0] == NILE_LIBRARY_FRAME_CHANNEL)
            .map(|frame| frame[1].clone())
            .collect()
    }

    /// Holds every later send until [`Wire::release`].
    fn stall(&self) {
        *self.gate.lock().unwrap() = true;
    }

    fn release(&self) {
        *self.gate.lock().unwrap() = false;
        self.opened.notify_all();
    }
}

impl EngineUi for Wire {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        let mut stalled = self.gate.lock().unwrap();
        while *stalled {
            stalled = self.opened.wait(stalled).unwrap();
        }
        drop(stalled);
        self.sent.lock().unwrap().push(json!([
            channel,
            args.first().cloned().unwrap_or(Value::Null)
        ]));
    }
}

fn observed() -> (Rig, Arc<Wire>) {
    let wire = Arc::new(Wire::default());
    let ui: Arc<dyn EngineUi> = wire.clone();
    let (rig, _log) = Rig::observed(ui);
    (rig, wire)
}

fn game(id: &str, title: &str) -> Value {
    json!({ "id": id, "product": { "id": id, "title": title, "productDetail": {
        "iconUrl": format!("https://example.invalid/{id}.png"), "details": {} } } })
}

fn seed(rig: &Rig, games: &[(&str, &str)], installed: &[&str]) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    let list: Vec<Value> = games.iter().map(|(id, t)| game(id, t)).collect();
    std::fs::write(&rig.ctx.paths.library_json, json!(list).to_string()).unwrap();
    let records: Vec<Value> = installed
        .iter()
        .map(|id| json!({ "id": id, "version": "1.0.0", "path": format!("/games/{id}"), "size": 1024 }))
        .collect();
    std::fs::write(&rig.ctx.paths.installed_json, json!(records).to_string()).unwrap();
}

fn settle(rig: &Rig) {
    assert!(wait_idle(&rig.ctx, BOUND), "the writer emptied the queue");
}

fn revs(frames: &[Value]) -> Vec<u64> {
    frames.iter().map(|f| f["rev"].as_u64().unwrap()).collect()
}

fn kinds(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .map(|f| f["kind"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_writer_publishes_exactly_one_frame_and_the_revs_rise_strictly() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One"), ("app-2", "Two")], &["app-1"]);
    let ctx = &rig.ctx;

    // load: the installed map and the library entries are one write each.
    load::refresh_installed(ctx);
    settle(&rig);
    assert_eq!(wire.frames().len(), 1, "refreshInstalled");
    load::load_games_in_account(ctx);
    settle(&rig);
    assert_eq!(wire.frames().len(), 2, "loadGamesInAccount");

    install_info::install_state(ctx, "app-2", false);
    settle(&rig);
    // `app-2` is not installed, so the write moved nothing: no frame.
    assert_eq!(
        wire.frames().len(),
        2,
        "installState(false) of a game that is not installed"
    );

    std::fs::write(
        &ctx.paths.installed_json,
        json!([{ "id": "app-1", "version": "1.0.0", "path": "/games/app-1", "size": 1024 },
               { "id": "app-2", "version": "2.0.0", "path": "/games/app-2", "size": 2048 }])
        .to_string(),
    )
    .unwrap();
    install_info::install_state(ctx, "app-2", true);
    settle(&rig);
    assert_eq!(wire.frames().len(), 3, "installState(true)");

    install_info::change_install_path(ctx, "app-1", "/moved/app-1");
    settle(&rig);
    assert_eq!(wire.frames().len(), 4, "changeGameInstallPath");

    load::remove_from_installed_config(ctx, "app-1");
    settle(&rig);
    let frames = wire.frames();
    assert_eq!(frames.len(), 5, "removeFromInstalledConfig");

    let rising = revs(&frames);
    assert_eq!(
        rising,
        vec![1, 2, 3, 4, 5],
        "the revs rise by one per write"
    );
    assert_eq!(snapshot(ctx).rev, 5);
}

#[test]
fn a_write_that_changed_nothing_publishes_nothing() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One")], &["app-1"]);

    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);
    settle(&rig);
    let before = wire.frames().len();
    let rev = snapshot(&rig.ctx).rev;

    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);
    settle(&rig);

    assert_eq!(wire.frames().len(), before);
    assert_eq!(snapshot(&rig.ctx).rev, rev);
}

#[test]
fn the_frames_say_what_moved() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One"), ("app-2", "Two")], &["app-1"]);

    load::refresh_installed(&rig.ctx);
    settle(&rig);
    load::load_games_in_account(&rig.ctx);
    settle(&rig);
    load::remove_from_installed_config(&rig.ctx, "app-1");
    settle(&rig);

    let frames = wire.frames();
    assert_eq!(kinds(&frames), vec!["entries", "entries", "removed"]);
    // The installed record arrived with its app name; the entries are whole library entries.
    assert_eq!(frames[0]["installed"][0]["appName"], "app-1");
    assert_eq!(frames[0]["installed"][0]["info"]["path"], "/games/app-1");
    assert_eq!(frames[0]["entries"], json!([]));
    let entries = frames[1]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["app_name"], "app-1");
    assert_eq!(entries[0]["is_installed"], true);
    assert_eq!(entries[1]["is_installed"], false);
    // A removal carries the names and nothing else.
    assert_eq!(frames[2]["removed"], json!(["app-1"]));
    assert_eq!(frames[2]["entries"], json!([]));
    assert_eq!(frames[2]["installed"], json!([]));
}

#[test]
fn a_resend_is_one_full_frame_that_equals_the_snapshot() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One"), ("app-2", "Two")], &["app-1"]);
    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);
    settle(&rig);
    let before = wire.frames().len();

    resend_full(&rig.ctx);
    settle(&rig);

    let frames = wire.frames();
    assert_eq!(frames.len(), before + 1, "one frame for the resend");
    let full = frames.last().unwrap();
    assert_eq!(full["kind"], "full");
    let shot = snapshot(&rig.ctx).to_value();
    assert_eq!(full["rev"], shot["rev"]);
    assert_eq!(full["entries"], shot["entries"]);
    assert_eq!(full["installed"], shot["installed"]);
    assert_eq!(full["removed"], json!([]));
}

#[test]
fn the_snapshot_op_answers_the_snapshot() {
    let (rig, _wire) = observed();
    seed(&rig, &[("app-1", "One")], &["app-1"]);
    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);

    let answer = futures_block(dispatch("nile_library_snapshot", &[], &rig.ctx)).unwrap();

    assert_eq!(answer, snapshot(&rig.ctx).to_value());
    assert_eq!(answer["rev"], 2);
    assert_eq!(answer["entries"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["installed"][0]["appName"], "app-1");
    let bad = futures_block(dispatch("nile_library_snapshot", &[json!(1)], &rig.ctx));
    assert_eq!(bad, Err("nile_library_snapshot:bad-args".to_string()));
}

fn futures_block<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_context_with_no_ui_counts_the_write_and_sends_nothing() {
    let rig = Rig::new();
    seed(&rig, &[("app-1", "One")], &["app-1"]);

    load::refresh_installed(&rig.ctx);
    load::load_games_in_account(&rig.ctx);

    assert_eq!(snapshot(&rig.ctx).rev, 2);
    assert_eq!(queued(&rig.ctx), 0);
    assert!(!full_pending(&rig.ctx));
}

#[test]
fn a_stalled_reader_collapses_the_queue_to_one_full_frame() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One")], &["app-1"]);
    let ctx = &rig.ctx;

    // The first frame is taken by the writer and held inside the send; the rest pile up behind it.
    wire.stall();
    load::refresh_installed(ctx);
    for n in 0..(NILE_MIRROR_QUEUE_CAP + 8) {
        install_info::change_install_path(ctx, "app-1", &format!("/moved/{n}"));
    }
    assert!(overflows(ctx) >= 1, "the queue overflowed once");
    assert!(full_pending(ctx), "one full frame is owed");
    assert!(queued(ctx) <= NILE_MIRROR_QUEUE_CAP);

    wire.release();
    settle(&rig);

    let frames = wire.frames();
    let last = frames.last().unwrap();
    assert_eq!(
        last["kind"], "full",
        "the frame after the stall is the whole picture"
    );
    assert_eq!(
        last["rev"],
        snapshot(ctx).rev,
        "and it is at the latest rev"
    );
    assert_eq!(
        last["installed"][0]["info"]["path"],
        format!("/moved/{}", NILE_MIRROR_QUEUE_CAP + 7),
        "latest wins"
    );
    assert_eq!(
        kinds(&frames).iter().filter(|k| *k == "full").count(),
        1,
        "exactly one full frame"
    );
    assert!(!full_pending(ctx));
    let rising = revs(&frames);
    assert!(
        rising.windows(2).all(|w| w[0] < w[1]),
        "revs rise: {rising:?}"
    );
}

#[test]
fn a_failed_writer_spawn_owes_one_full_frame_and_the_next_write_sends_it() {
    let (rig, wire) = observed();
    seed(&rig, &[("app-1", "One")], &["app-1"]);
    let ctx = &rig.ctx;

    fail_next_writer_spawn(ctx);
    load::refresh_installed(ctx);
    assert!(wire.frames().is_empty(), "no writer, no frame");
    assert_eq!(queued(ctx), 0);
    assert!(full_pending(ctx), "one full frame is owed");
    assert!(!wait_idle(ctx, Duration::from_millis(100)));

    install_info::change_install_path(ctx, "app-1", "/moved/after");
    settle(&rig);
    let frames = wire.frames();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["kind"], "full");
    assert_eq!(frames[0]["rev"], snapshot(ctx).rev);
    assert_eq!(frames[0]["installed"][0]["info"]["path"], "/moved/after");
    assert!(!full_pending(ctx));
}

#[test]
fn a_failed_writer_spawn_holds_no_registrant() {
    let (rig, _wire) = observed();
    seed(&rig, &[("app-1", "One")], &["app-1"]);
    fail_next_writer_spawn(&rig.ctx);
    load::refresh_installed(&rig.ctx);
    assert!(full_pending(&rig.ctx), "the forced failure happened");
    let held = rig.ctx.shutdown().drain(Duration::from_millis(200));
    assert!(held.is_empty(), "{held:?}");
}
