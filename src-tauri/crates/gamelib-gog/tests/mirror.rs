//! The library mirror's frame feed (92-18, `mirror.rs`): one `gogLibraryChanged` frame per changing commit and none for a no-op,
//! the pinned keys, the installed overlay in every frame, the queue's cap and its one resend-full frame, the `gog-mirror`
//! registrant, and a CLI run (no UI) that queues nothing.

mod library_golden;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gamelib_core::shutdown::ExitBudget;
use gamelib_engine::sinks::EngineUi;
use gamelib_gog::dispatch;
use gamelib_gog::library::overlay;
use gamelib_gog::mirror::{
    fail_next_writer_spawn, full_pending, overflows, queued, resend_full, snapshot, wait_idle,
    FULL_FRAME_LOG, GOG_MIRROR_FRAME_CHANNEL, GOG_MIRROR_QUEUE_CAP,
};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_store::json::Json;
use library_golden::{quick, Quick, RecordingUi};
use serde_json::{json, Value};

const BOUND: Duration = Duration::from_secs(10);

fn installed_entry(app: &str, version: &str) -> Value {
    json!({
        "appName": app,
        "install_path": std::env::temp_dir().to_string_lossy(),
        "executable": std::env::temp_dir().to_string_lossy(),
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
    // D-09: the missing-folder set rides a full frame and the snapshot always, an incremental frame only when it moved.
    assert_eq!(
        keys(&snapshot(&q.ctx).to_value()),
        ["games", "installed", "missingInstallFolders", "rev"]
    );
    resend_full(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let full = &ui.library_frames()[1];
    assert_eq!(full["full"], true);
    assert_eq!(
        keys(full),
        [
            "full",
            "games",
            "installed",
            "missingInstallFolders",
            "removedGames",
            "removedInstalled",
            "rev"
        ]
    );
    assert_eq!(full["missingInstallFolders"], json!([]));
}

fn logged(q: &Quick, text: &str) -> usize {
    q.recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text == text)
        .count()
}

#[test]
fn a_missing_install_folder_rides_a_full_frame_and_any_frame_where_it_moved() {
    let (q, ui) = with_ui();
    let gone = q.root.path().join("gone");
    let record = |version: &str| {
        let mut entry = installed_entry("1000000001", version);
        entry["install_path"] = json!(gone.to_string_lossy());
        entry
    };
    let warning = "gog library: install folder missing for 1000000001";

    set_installed(&q, vec![record("1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames[0]["missingInstallFolders"], json!(["1000000001"]));
    assert_eq!(logged(&q, warning), 1, "one Warning when it became missing");

    // The record changes and the set does not: the frame leaves the key out, and nothing is logged again.
    set_installed(&q, vec![record("2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert!(
        frames[1].get("missingInstallFolders").is_none(),
        "{}",
        frames[1]
    );
    assert_eq!(logged(&q, warning), 1);
    // The record is kept as the file has it.
    assert_eq!(
        frames[1]["installed"][0]["info"]["install_path"],
        gone.to_string_lossy().as_ref()
    );

    // The folder comes back: only the set moved, and the frame says so.
    std::fs::create_dir_all(&gone).unwrap();
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[2]["missingInstallFolders"], json!([]));
    assert_eq!(frames[2]["installed"], json!([]));
    assert_eq!(frames[2]["games"], json!([]));

    // It goes again: a second Warning, because it became missing a second time.
    std::fs::remove_dir_all(&gone).unwrap();
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    assert_eq!(
        ui.library_frames()[3]["missingInstallFolders"],
        json!(["1000000001"])
    );
    assert_eq!(logged(&q, warning), 2);
    assert_eq!(snapshot(&q.ctx).missing_install_folders, ["1000000001"]);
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
    assert_eq!(
        frame["games"][0]["install"]["install_path"],
        std::env::temp_dir().to_string_lossy().as_ref()
    );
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

/// A UI whose frames wait for a gate, the way a stalled sidecar pipe does.
struct GatedUi {
    open: Mutex<bool>,
    wake: Condvar,
    sent: Mutex<Vec<Value>>,
}

impl GatedUi {
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.wake.notify_all();
    }
}

impl EngineUi for GatedUi {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, _channel: &str, args: Vec<Value>) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.wake.wait(open).unwrap();
        }
        self.sent.lock().unwrap().extend(args);
    }
}

#[test]
fn past_the_cap_the_queue_collapses_to_one_full_frame_and_one_log_line() {
    let ui = Arc::new(GatedUi {
        open: Mutex::new(false),
        wake: Condvar::new(),
        sent: Mutex::new(Vec::new()),
    });
    let q = quick(Some(ui.clone()));
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    for n in 0..(GOG_MIRROR_QUEUE_CAP + 16) {
        set_installed(&q, vec![installed_entry("1000000001", &format!("v{n}"))]);
        overlay::refresh_installed(&q.ctx);
    }
    assert_eq!(overflows(&q.ctx), 1, "the queue collapsed once");
    assert!(full_pending(&q.ctx));
    assert_eq!(queued(&q.ctx), 0, "what was queued is dropped");
    // A write made while the flag is set queues nothing: the one frame will say it.
    set_installed(&q, vec![installed_entry("1000000001", "last")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(queued(&q.ctx), 0);
    ui.release();
    assert!(wait_idle(&q.ctx, BOUND));
    let sent = ui.sent.lock().unwrap().clone();
    let full: Vec<&Value> = sent.iter().filter(|f| f["full"] == true).collect();
    assert_eq!(
        full.len(),
        1,
        "exactly one full frame follows the one in flight"
    );
    assert_eq!(full[0]["installed"][0]["info"]["version"], "last");
    assert_eq!(full[0]["games"][0]["is_installed"], true);
    let lines: Vec<String> = q
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text.starts_with(FULL_FRAME_LOG))
        .map(|l| l.text.clone())
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0],
        format!(
            "{FULL_FRAME_LOG} rev={} games=1",
            full[0]["rev"].as_u64().unwrap()
        )
    );
}

#[test]
fn the_mirror_registrant_is_held_only_while_frames_are_queued_and_released_inside_the_drain_budget()
{
    let ui = Arc::new(GatedUi {
        open: Mutex::new(false),
        wake: Condvar::new(),
        sent: Mutex::new(Vec::new()),
    });
    let q = quick(Some(ui.clone()));
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    // A frame is waiting on the gate: the writer holds the exit open, and says so.
    let released = Arc::new(AtomicBool::new(false));
    let (flag, gate) = (released.clone(), ui.clone());
    let opener = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::SeqCst);
        gate.release();
    });
    let started = std::time::Instant::now();
    let held = q.ctx.shutdown().drain(ExitBudget::DEFAULT.drain_budget());
    opener.join().unwrap();
    assert!(released.load(Ordering::SeqCst));
    assert_eq!(
        held,
        Vec::<&str>::new(),
        "the writer let go once its frame was out"
    );
    assert!(
        started.elapsed() < ExitBudget::DEFAULT.drain_budget(),
        "inside the drain budget"
    );
    // After the exit began nothing more is queued.
    set_installed(&q, vec![installed_entry("1000000001", "2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert_eq!(queued(&q.ctx), 0);
}

#[test]
fn resend_full_sends_the_whole_picture_once() {
    let (q, ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    resend_full(&q.ctx);
    resend_full(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(
        frames.len(),
        1,
        "a second resend before the writer ran adds nothing"
    );
    assert_eq!(frames[0]["full"], true);
    assert_eq!(frames[0]["games"][0]["app_name"], "1000000001");
}

/// 92.1-15 (HANDOFF 92-01): the line the 92.2 live gate looks for after the sidecar READY line of launch 1. The text is
/// spelled out here, not taken from `FULL_FRAME_LOG`, so renaming the constant cannot rename the line unseen.
#[test]
fn a_full_frame_logs_one_gog_line_per_resend_with_the_rev_and_the_count_and_nothing_else() {
    let (q, ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    let lines = |q: &Quick| -> Vec<(String, String, String)> {
        q.recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.text.contains("full frame sent"))
            .map(|l| (l.prefix.clone(), l.level.clone(), l.text.clone()))
            .collect()
    };

    // An incremental frame carries no such line.
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    assert_eq!(lines(&q), vec![], "only a full frame says it was sent");

    resend_full(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let full = ui.library_frames().pop().expect("the full frame");
    assert_eq!(full["full"], true);
    let rev = full["rev"].as_u64().expect("the rev");
    assert_eq!(
        lines(&q),
        vec![(
            "Gog".to_string(),
            "info".to_string(),
            format!("gog library mirror: full frame sent rev={rev} games=1")
        )]
    );

    // A second resend is a second line: one per full frame, the READY line of launch 1 is the first of them.
    resend_full(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let seen = lines(&q);
    assert_eq!(seen.len(), 2);
    assert!(seen.iter().all(|(_, _, text)| text
        .starts_with("gog library mirror: full frame sent rev=")
        && text.ends_with(" games=1")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn applying_a_mac_arch_verdict_is_one_frame_for_a_loaded_title_and_none_otherwise() {
    let (q, ui) = with_ui();
    // A loaded title: in the in-memory library and in the persisted list.
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    cache(&q.ctx, GogCache::Library)
        .unwrap()
        .set(
            "games",
            Json::Arr(vec![
                library_entry("1000000001"),
                library_entry("1000000002"),
            ]),
        )
        .unwrap();
    dispatch(
        "gog_apply_mac_arch",
        &[json!("1000000001"), json!("64")],
        &q.ctx,
    )
    .await
    .unwrap();
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["games"][0]["mac_arch"], "64");

    // A title only the persisted list has: pushed to the renderer, but the in-memory library did not change.
    dispatch(
        "gog_apply_mac_arch",
        &[json!("1000000002"), json!("32")],
        &q.ctx,
    )
    .await
    .unwrap();
    // A title neither has: nothing at all.
    dispatch(
        "gog_apply_mac_arch",
        &[json!("1000000003"), json!("32")],
        &q.ctx,
    )
    .await
    .unwrap();
    assert!(wait_idle(&q.ctx, BOUND));
    assert_eq!(ui.library_frames().len(), 1);
    assert_eq!(
        q.emitter.pushed.lock().unwrap().len(),
        2,
        "the two held titles were pushed"
    );
    // A verdict that is neither 32 nor 64 is refused before it reaches the library.
    let refused = dispatch(
        "gog_apply_mac_arch",
        &[json!("1000000001"), json!("16")],
        &q.ctx,
    )
    .await;
    assert_eq!(refused, Err("gog_apply_mac_arch:bad-args".to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_snapshot_op_answers_what_the_frames_carry() {
    let (q, _ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    let answer = dispatch("gog_library_snapshot", &[], &q.ctx).await.unwrap();
    assert_eq!(answer["rev"], 1);
    assert_eq!(answer["games"][0]["is_installed"], true);
    assert_eq!(answer["installed"][0]["appName"], "1000000001");
    assert_eq!(
        dispatch("gog_library_snapshot", &[json!(1)], &q.ctx).await,
        Err("gog_library_snapshot:bad-args".to_string())
    );
}

#[test]
fn a_failed_writer_spawn_owes_one_full_frame_and_the_next_write_sends_it() {
    let (q, ui) = with_ui();
    q.ctx
        .library()
        .lock()
        .library
        .insert("1000000001".to_string(), library_entry("1000000001"));
    fail_next_writer_spawn(&q.ctx);
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(ui.library_frames().is_empty(), "no writer, no frame");
    assert_eq!(queued(&q.ctx), 0);
    assert!(full_pending(&q.ctx), "one full frame is owed");
    assert!(!wait_idle(&q.ctx, Duration::from_millis(100)));

    set_installed(&q, vec![installed_entry("1000000001", "2.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(wait_idle(&q.ctx, BOUND));
    let frames = ui.library_frames();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["full"], true);
    assert_eq!(frames[0]["installed"][0]["info"]["version"], "2.0");
    assert_eq!(frames[0]["games"][0]["is_installed"], true);
    assert_eq!(frames[0]["rev"], snapshot(&q.ctx).rev);
    assert!(!full_pending(&q.ctx));
    let full_lines = q
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.text.starts_with(FULL_FRAME_LOG))
        .count();
    assert_eq!(full_lines, 1);
}

#[test]
fn a_failed_writer_spawn_holds_no_registrant() {
    let (q, _ui) = with_ui();
    fail_next_writer_spawn(&q.ctx);
    set_installed(&q, vec![installed_entry("1000000001", "1.0")]);
    overlay::refresh_installed(&q.ctx);
    assert!(full_pending(&q.ctx), "the forced failure happened");
    let held = q.ctx.shutdown().drain(Duration::from_millis(200));
    assert!(held.is_empty(), "{held:?}");
}
