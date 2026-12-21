//! The Epic library's frame feed (91.1-14, D-23): every write to the library state bumps one `rev` and queues one
//! `legendaryLibraryChanged` frame, the snapshot answers the whole state in `LibraryState` order, the writer queue is
//! bounded and gives way to exit.

use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::library::MAC_ARCH_VERDICT_FRAME;
use gamelib_legendary::mirror::{
    self, INSTALLED_INFO_KEYS, LEGENDARY_MIRROR_FRAME_CHANNEL, LEGENDARY_MIRROR_QUEUE_CAP,
};
use gamelib_legendary::testing::{ScriptedEpicStatus, ScriptedRunner};
use gamelib_legendary::{dispatch_sync, library};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// The top-level keys of a full frame. `sidecarInternal.test.ts` pins the same list against the zod shape
/// (`LEGENDARY_LIBRARY_FRAME_KEYS`), so a key added on one side fails the other.
const FRAME_KEYS: &[&str] = &[
    "rev",
    "full",
    "games",
    "installed",
    "removedGames",
    "removedInstalled",
    "allGames",
];

/// The same list for an incremental frame that did not move the account set.
fn incremental_keys() -> Vec<&'static str> {
    FRAME_KEYS
        .iter()
        .copied()
        .filter(|k| *k != "allGames")
        .collect()
}

/// A UI that keeps every frame it is handed. With a gate shut, `send_shell_frame` blocks until it opens (a sidecar
/// whose pipe has stalled), and says it got there through `entered`.
struct FrameUi {
    frames: Mutex<Vec<(String, Value)>>,
    gate: (Mutex<bool>, Condvar),
    entered: Mutex<Sender<()>>,
}

impl FrameUi {
    fn new(open: bool) -> (Arc<FrameUi>, Receiver<()>) {
        let (tx, rx) = channel();
        let ui = Arc::new(FrameUi {
            frames: Mutex::new(Vec::new()),
            gate: (Mutex::new(open), Condvar::new()),
            entered: Mutex::new(tx),
        });
        (ui, rx)
    }

    fn open(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }

    fn frames(&self) -> Vec<Value> {
        self.frames
            .lock()
            .unwrap()
            .iter()
            // The one-way 32-bit verdict frame (91.2-08) shares the pipe; `tests/bits32_frame.rs` covers it.
            .filter(|(channel, _)| channel != MAC_ARCH_VERDICT_FRAME)
            .map(|(channel, value)| {
                assert_eq!(channel, LEGENDARY_MIRROR_FRAME_CHANNEL);
                value.clone()
            })
            .collect()
    }
}

impl EngineUi for FrameUi {
    fn notify(&self, _title: &str, _body: &str) {}
    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        true
    }
    fn raise_main_window(&self) {}
    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        let _ = self.entered.lock().unwrap().send(());
        let mut open = self.gate.0.lock().unwrap();
        while !*open {
            open = self.gate.1.wait(open).unwrap();
        }
        drop(open);
        assert_eq!(args.len(), 1, "one argument per frame");
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args[0].clone()));
    }
}

/// A log sink that keeps every general line it is handed, with its prefix and level.
#[derive(Default)]
struct LogLines {
    lines: Mutex<Vec<(Prefix, Level, String)>>,
}

impl LogLines {
    /// The D-53 lines (the full-frame ones), in order.
    fn full_frame_lines(&self) -> Vec<(Prefix, Level, String)> {
        self.lines
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, _, text)| text.starts_with(mirror::FULL_FRAME_LOG))
            .cloned()
            .collect()
    }
}

impl LaunchLogSink for LogLines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap()
            .push((prefix, level, msg.to_string()));
    }
}

fn launch_ctx(root: &Path, shutdown: Shutdown, ui: Option<Arc<FrameUi>>) -> Arc<LaunchCtx> {
    launch_ctx_logged(root, shutdown, ui, Arc::new(LogLines::default()))
}

fn launch_ctx_logged(
    root: &Path,
    shutdown: Shutdown,
    ui: Option<Arc<FrameUi>>,
    log: Arc<LogLines>,
) -> Arc<LaunchCtx> {
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Mac,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        shutdown,
    )
    .with_proc(Arc::new(SpecProcRunner));
    if let Some(ui) = ui {
        engine = engine.with_ui(ui);
    }
    let engine = Arc::new(engine);
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(log))
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    ui: Arc<FrameUi>,
    log: Arc<LogLines>,
    entered: Receiver<()>,
    shutdown: Shutdown,
}

fn rig_with(gate_open: bool) -> Rig {
    let home = FakeHome::new("legendary-mirror-");
    let shutdown = Shutdown::new();
    let (ui, entered) = FrameUi::new(gate_open);
    let log = Arc::new(LogLines::default());
    let ctx = LegendaryCtx::new(
        launch_ctx_logged(home.root(), shutdown.clone(), Some(ui.clone()), log.clone()),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Mac,
        false,
    );
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    Rig {
        _home: home,
        ctx,
        ui,
        log,
        entered,
        shutdown,
    }
}

fn rig() -> Rig {
    rig_with(true)
}

/// `installed.json` over these `(app, install_path)` pairs, in order.
fn write_installed(rig: &Rig, entries: &[(&str, &str)]) {
    // Written by hand, in order: a `serde_json::Map` would sort the keys.
    let mut parts = Vec::new();
    for (app, path) in entries {
        let entry = json!({
                "app_name": app,
                "base_urls": [],
                "can_run_offline": true,
                "egl_guid": format!("{app}-guid"),
                "executable": format!("{app}.app"),
                "install_path": path,
                "install_size": 1234,
                "install_tags": [],
                "is_dlc": false,
                "launch_parameters": "",
                "needs_verification": false,
                "platform": "Mac",
                "prereq_info": null,
                "requires_ot": false,
                "save_path": null,
                "title": app,
                "version": "1.0.0",
                "an_unknown_key": "legendary may add one"
        });
        parts.push(format!("{}: {entry}", serde_json::to_string(app).unwrap()));
    }
    std::fs::write(
        &rig.ctx.paths.installed_json,
        format!("{{{}}}", parts.join(",")),
    )
    .unwrap();
}

/// `metadata/<app>.json`: the least a Mac release needs for `loadFile` to make an entry.
fn write_metadata(rig: &Rig, app: &str) {
    let dir = &rig.ctx.paths.metadata_dir;
    std::fs::create_dir_all(dir).unwrap();
    let body = json!({
        "app_name": app,
        "app_title": app,
        "asset_infos": {},
        "base_urls": [],
        "metadata": {
            "ageGatings": {},
            "applicationId": app,
            "categories": [{ "path": "games" }, { "path": "applications" }],
            "creationDate": "2020-01-01T00:00:00.000Z",
            "customAttributes": {},
            "description": "made up",
            "developer": "Oracle Studio",
            "developerId": "oracle-studio",
            "endOfSupport": false,
            "entitlementName": app,
            "entitlementType": "EXECUTABLE",
            "eulaIds": ["egstore"],
            "id": format!("{app}-catalog-id"),
            "keyImages": [],
            "lastModifiedDate": "2020-01-01T00:00:00.000Z",
            "namespace": "oracle-namespace",
            "releaseInfo": [{ "appId": app, "id": format!("{app}-release-id"), "platform": ["Mac", "Windows"] }],
            "status": "ACTIVE",
            "title": app,
            "unsearchable": false
        }
    });
    std::fs::write(
        dir.join(format!("{app}.json")),
        serde_json::to_string_pretty(&body).unwrap(),
    )
    .unwrap();
}

fn keys_of(frame: &Value) -> Vec<String> {
    let mut keys: Vec<String> = frame.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

fn sorted(keys: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = keys.iter().map(|k| (*k).to_string()).collect();
    keys.sort();
    keys
}

fn settle(rig: &Rig) {
    assert!(
        mirror::wait_idle(&rig.ctx, Duration::from_secs(5)),
        "the writer did not go idle"
    );
}

#[test]
fn a_refresh_installed_sends_one_frame_whose_keys_are_the_pinned_list() {
    let rig = rig();
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);
    library::refresh_installed(&rig.ctx);
    settle(&rig);

    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 1, "one write, one frame: {frames:?}");
    let frame = &frames[0];
    assert_eq!(keys_of(frame), sorted(&incremental_keys()));
    assert_eq!(frame["rev"], 1);
    assert_eq!(frame["full"], false);
    assert_eq!(frame["games"], json!([]));
    assert_eq!(frame["removedGames"], json!([]));
    assert_eq!(frame["removedInstalled"], json!([]));
    let installed = frame["installed"].as_array().unwrap();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0]["appName"], "Alpha");
    // The entry is cut to the keys legendary writes: the unknown one is not sent.
    let info = installed[0]["info"].as_object().unwrap();
    assert!(!info.contains_key("an_unknown_key"));
    assert!(info
        .keys()
        .all(|k| INSTALLED_INFO_KEYS.contains(&k.as_str())));
    assert_eq!(info["install_path"], "/Games/Alpha");

    // A full frame carries `allGames` too: every pinned key.
    mirror::resend_full(&rig.ctx);
    settle(&rig);
    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(keys_of(&frames[1]), sorted(FRAME_KEYS));
    assert_eq!(frames[1]["full"], true);
    assert_eq!(frames[1]["rev"], 1);
}

/// 91.2-05 (D-53): the writer logs one Info line under the Legendary prefix each time it hands a FULL frame to the UI, with the
/// frame's rev and entry count and nothing else. A delta frame logs nothing; the READY resend logs exactly one.
#[test]
fn a_full_frame_sent_logs_one_line_with_the_rev_and_the_game_count_and_a_delta_logs_nothing() {
    let rig = rig();
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);

    // A delta (the account set, then one installed entry) logs nothing.
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    settle(&rig);
    assert_eq!(rig.ui.frames().len(), 2);
    assert_eq!(rig.log.full_frame_lines(), vec![]);

    // A tombstone (the installed entry going away) is a delta too.
    write_installed(&rig, &[]);
    library::refresh_installed(&rig.ctx);
    settle(&rig);
    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[2]["full"], false);
    assert_eq!(rig.log.full_frame_lines(), vec![]);

    // The READY resend: one full frame, one line, at the library's rev, counting the entries it carries.
    let rev = mirror::snapshot(&rig.ctx).rev;
    mirror::resend_full(&rig.ctx);
    settle(&rig);
    assert_eq!(rig.ui.frames().len(), 4);
    let want = format!("legendary library mirror: full frame sent rev={rev} games=0");
    assert_eq!(
        rig.log.full_frame_lines(),
        vec![(Prefix::Legendary, Level::Info, want)]
    );

    // A second resend is a second line, still counts only.
    mirror::resend_full(&rig.ctx);
    settle(&rig);
    let lines = rig.log.full_frame_lines();
    assert_eq!(lines.len(), 2);
    for (_, _, text) in &lines {
        assert!(
            !text.contains("Alpha") && !text.contains("/Games"),
            "{text}"
        );
    }
}

/// A queue that overflowed collapses to one resend-full flag; the full frame it becomes logs its one line.
#[test]
fn a_collapsed_queue_sends_one_full_frame_and_logs_one_line() {
    let rig = rig_with(false);
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/G/v0")]);
    library::refresh_installed(&rig.ctx);
    rig.entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the writer never reached the UI");
    for i in 1..=(LEGENDARY_MIRROR_QUEUE_CAP + 1) {
        write_installed(&rig, &[("Alpha", &format!("/G/v{i}"))]);
        library::refresh_installed(&rig.ctx);
    }
    assert!(mirror::full_pending(&rig.ctx));
    rig.ui.open();
    settle(&rig);
    // The stuck delta logged nothing; the one full frame the overflow became logged one line.
    let lines = rig.log.full_frame_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0]
        .2
        .starts_with("legendary library mirror: full frame sent rev="));
}

#[test]
fn the_frame_keys_the_schema_lists_are_the_installed_info_keys_of_the_crate() {
    // The TS schema lists these 18 keys; `sidecarInternal.ts` is the other half.
    assert_eq!(INSTALLED_INFO_KEYS.len(), 18);
    let mut sorted_keys = INSTALLED_INFO_KEYS.to_vec();
    sorted_keys.sort_unstable();
    sorted_keys.dedup();
    assert_eq!(sorted_keys.len(), 18);
}

#[test]
fn a_context_with_no_ui_moves_rev_and_queues_nothing() {
    let home = FakeHome::new("legendary-mirror-noui-");
    let ctx = LegendaryCtx::new(
        launch_ctx(home.root(), Shutdown::new(), None),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Mac,
        false,
    );
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    std::fs::write(&ctx.paths.installed_json, "{\"A\": {\"app_name\": \"A\"}}").unwrap();
    library::refresh_installed(&ctx);
    assert_eq!(mirror::snapshot(&ctx).rev, 1);
    assert_eq!(mirror::queued(&ctx), 0);
    assert!(mirror::wait_idle(&ctx, Duration::from_secs(1)));
}

#[test]
fn every_writer_sends_one_frame_per_call_that_changed_state_and_none_otherwise() {
    let rig = rig();
    let frames = |n: usize| {
        settle(&rig);
        let all = rig.ui.frames();
        assert_eq!(all.len(), n, "{all:?}");
        all
    };
    write_metadata(&rig, "Alpha");
    write_metadata(&rig, "Beta");
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);

    // load_games_in_account: the account set moved, so the frame carries it; a second call changes nothing.
    library::load_games_in_account(&rig.ctx);
    let all = frames(1);
    assert_eq!(all[0]["allGames"], json!(["Alpha", "Beta"]));
    assert_eq!(all[0]["games"], json!([]));
    library::load_games_in_account(&rig.ctx);
    frames(1);

    // refresh_installed: one entry added; the same files again change nothing.
    library::refresh_installed(&rig.ctx);
    let all = frames(2);
    assert_eq!(all[1]["installed"][0]["appName"], "Alpha");
    assert!(all[1].get("allGames").is_none());
    library::refresh_installed(&rig.ctx);
    frames(2);

    // game_info loads a title the first time (one frame with the whole entry) and not again.
    let info = library::game_info(&rig.ctx, "Beta", false)
        .unwrap()
        .unwrap();
    let all = frames(3);
    assert_eq!(all[2]["games"], json!([info.to_value()]));
    assert_eq!(all[2]["installed"], json!([]));
    library::game_info(&rig.ctx, "Beta", false).unwrap();
    frames(3);
    // A forced reload of an unchanged file changes nothing either.
    library::game_info(&rig.ctx, "Beta", true).unwrap();
    frames(3);

    // install_state(true) reloads Alpha, now with its installed record; install_state(false) clears it.
    library::install_state(&rig.ctx, "Alpha", true).unwrap();
    let all = frames(4);
    assert_eq!(all[3]["games"][0]["app_name"], "Alpha");
    assert_eq!(all[3]["games"][0]["is_installed"], true);
    library::install_state(&rig.ctx, "Alpha", false).unwrap();
    let all = frames(5);
    assert_eq!(all[4]["games"][0]["is_installed"], false);
    assert_eq!(all[4]["removedInstalled"], json!(["Alpha"]));
    // Marking an already-uninstalled, loaded title uninstalled again changes nothing.
    library::install_state(&rig.ctx, "Alpha", false).unwrap();
    frames(5);

    // The revs of consecutive frames are gapless.
    let revs: Vec<u64> = rig
        .ui
        .frames()
        .iter()
        .map(|f| f["rev"].as_u64().unwrap())
        .collect();
    assert_eq!(revs, vec![1, 2, 3, 4, 5]);
}

#[test]
fn a_changed_install_path_is_one_frame_and_the_same_path_is_none() {
    let rig = rig();
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    library::game_info(&rig.ctx, "Alpha", false).unwrap();
    settle(&rig);
    let before = rig.ui.frames().len();

    // The runner call that follows the in-memory change is scripted to nothing: its answer is not under test.
    std::fs::write(
        rig._home.root().join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let runner = ScriptedRunner::new(vec![], vec![]);
    let ctx = rig
        .ctx
        .clone()
        .with_runner(runner)
        .with_epic_status(ScriptedEpicStatus::new(false));
    let host = json!({ "env": {}, "path": "" });
    let moved = |path: &str| {
        let _ = dispatch_sync(
            "legendary_change_install_path",
            &[json!({ "appName": "Alpha", "newPath": path }), host.clone()],
            &ctx,
        );
    };
    moved("/Games/Moved/Alpha");
    settle(&rig);
    let all = rig.ui.frames();
    assert_eq!(all.len(), before + 1, "{all:?}");
    let frame = &all[before];
    assert_eq!(
        frame["installed"][0]["info"]["install_path"],
        "/Games/Moved/Alpha"
    );
    assert_eq!(
        frame["games"][0]["install"]["install_path"],
        "/Games/Moved/Alpha"
    );
    moved("/Games/Moved/Alpha");
    settle(&rig);
    assert_eq!(rig.ui.frames().len(), before + 1);
}

#[test]
fn the_snapshot_lists_games_and_installed_entries_in_library_state_order_at_the_current_rev() {
    let rig = rig();
    // Names chosen so that neither byte order nor reverse byte order is the state order.
    for app in ["Zed", "Alpha", "Mid"] {
        write_metadata(&rig, app);
    }
    write_installed(
        &rig,
        &[("Mid", "/G/Mid"), ("Zed", "/G/Zed"), ("Alpha", "/G/Alpha")],
    );
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    // Load in a third order: the library map is in load order, not account order.
    for app in ["Mid", "Alpha", "Zed"] {
        library::game_info(&rig.ctx, app, false).unwrap().unwrap();
    }
    let snap = mirror::snapshot(&rig.ctx);
    assert_eq!(snap.rev, 5);
    assert_eq!(snap.all_games, vec!["Alpha", "Mid", "Zed"]);
    let titles: Vec<&str> = snap
        .games
        .iter()
        .map(|g| g.get("app_name").and_then(|v| v.as_str()).unwrap())
        .collect();
    assert_eq!(titles, vec!["Mid", "Alpha", "Zed"]);
    let installed: Vec<&str> = snap.installed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(installed, vec!["Mid", "Zed", "Alpha"]);

    // The state's own order is the snapshot's.
    let state = rig.ctx.library();
    assert_eq!(
        state.library.keys().map(String::as_str).collect::<Vec<_>>(),
        titles
    );
    assert_eq!(
        state
            .installed_games
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        installed
    );
    drop(state);

    // The op answers the same thing.
    let value = dispatch_sync("legendary_library_snapshot", &[], &rig.ctx).unwrap();
    assert_eq!(value, snap.to_value());
    assert_eq!(value["rev"], 5);

    // A reordered installed.json cannot be said by an incremental frame: it is sent whole.
    write_installed(
        &rig,
        &[("Alpha", "/G/Alpha"), ("Zed", "/G/Zed"), ("Mid", "/G/Mid")],
    );
    library::refresh_installed(&rig.ctx);
    settle(&rig);
    let frames = rig.ui.frames();
    let last = frames.last().unwrap();
    assert_eq!(last["full"], true);
    assert_eq!(last["rev"], 6);
    let order: Vec<&str> = last["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["appName"].as_str().unwrap())
        .collect();
    assert_eq!(order, vec!["Alpha", "Zed", "Mid"]);
}

#[test]
fn queued_frames_past_the_cap_collapse_to_one_resend_full_flag_and_the_next_send_is_full() {
    let rig = rig_with(false);
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/G/v0")]);
    library::refresh_installed(&rig.ctx);
    // The writer took the first frame and is stuck inside the UI.
    rig.entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the writer never reached the UI");

    // 65 more writes against the stalled UI. None of them blocks (this loop is the proof), and the queue never
    // holds more than the cap.
    let started = Instant::now();
    for i in 1..=(LEGENDARY_MIRROR_QUEUE_CAP + 1) {
        write_installed(&rig, &[("Alpha", &format!("/G/v{i}"))]);
        library::refresh_installed(&rig.ctx);
        assert!(mirror::queued(&rig.ctx) <= LEGENDARY_MIRROR_QUEUE_CAP);
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(mirror::overflows(&rig.ctx), 1);
    assert!(mirror::full_pending(&rig.ctx));
    assert_eq!(mirror::queued(&rig.ctx), 0);

    // A write while the flag is set queues nothing: the full frame will say it.
    write_installed(&rig, &[("Alpha", "/G/last")]);
    library::refresh_installed(&rig.ctx);
    assert_eq!(mirror::queued(&rig.ctx), 0);

    rig.ui.open();
    settle(&rig);
    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 2, "the stuck frame, then one full one");
    assert_eq!(frames[0]["full"], false);
    assert_eq!(frames[1]["full"], true);
    assert_eq!(
        frames[1]["rev"],
        (LEGENDARY_MIRROR_QUEUE_CAP + 3) as u64,
        "the full frame is the state as it was when it was built"
    );
    assert_eq!(
        frames[1]["installed"][0]["info"]["install_path"], "/G/last",
        "latest wins"
    );
    assert!(!mirror::full_pending(&rig.ctx));
}

#[test]
fn the_writer_releases_its_registrant_within_the_exit_budget_when_the_token_is_cancelled() {
    let rig = rig_with(false);
    write_installed(&rig, &[("Alpha", "/G/v0")]);
    library::refresh_installed(&rig.ctx);
    rig.entered
        .recv_timeout(Duration::from_secs(5))
        .expect("the writer never reached the UI");
    // Frames behind the stuck one: the exit must drop them, not send them.
    for i in 1..=5 {
        write_installed(&rig, &[("Alpha", &format!("/G/v{i}"))]);
        library::refresh_installed(&rig.ctx);
    }
    assert_eq!(mirror::queued(&rig.ctx), 5);

    // The stalled pipe frees up a little after the exit began.
    let ui = rig.ui.clone();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        ui.open();
    });
    let budget = ExitBudget::DEFAULT;
    let started = Instant::now();
    let held = rig.shutdown.drain(budget.drain_budget());
    release.join().unwrap();
    assert!(held.is_empty(), "still held at the deadline: {held:?}");
    assert!(started.elapsed() < budget.drain_budget());
    // Only the frame already inside the UI was sent.
    assert_eq!(rig.ui.frames().len(), 1);
    // A write after the exit began queues nothing and registers nothing.
    write_installed(&rig, &[("Alpha", "/G/after")]);
    library::refresh_installed(&rig.ctx);
    assert_eq!(mirror::queued(&rig.ctx), 0);
    assert!(rig.shutdown.drain(Duration::from_millis(50)).is_empty());
    assert_eq!(rig.ui.frames().len(), 1);
}

#[test]
fn an_installed_entry_that_is_not_an_object_is_left_out_of_frames_and_the_snapshot() {
    let rig = rig();
    // An `installed.json` object with one entry that is not an object (legendary never writes it). A file that is not an
    // object at all reads as no installs (91.2-21, `legendary-library-installed-json-is-an-object`).
    std::fs::write(
        &rig.ctx.paths.installed_json,
        "{\"A\": \"x\", \"B\": {\"app_name\": \"B\"}}",
    )
    .unwrap();
    library::refresh_installed(&rig.ctx);
    settle(&rig);
    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 1);
    let names: Vec<&str> = frames[0]["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["appName"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["B"]);
    assert_eq!(rig.ctx.library().installed_games.len(), 2);
    assert_eq!(mirror::snapshot(&rig.ctx).installed.len(), 1);
}

/// Every `null` anywhere in a wire value, by path.
fn null_paths(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::Null => out.push(at.to_string()),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                null_paths(item, &format!("{at}.{i}"), out);
            }
        }
        Value::Object(fields) => {
            for (key, item) in fields {
                null_paths(item, &format!("{at}.{key}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn a_null_legendary_writes_in_installed_json_is_left_out_of_frames_and_the_snapshot() {
    // 91.2-32 (the live gate's item 1 on v0.15.4): legendary writes `"manifest_path": null` for an install made without
    // an override manifest, and `null` for `save_path`, `prereq_info` and `uninstaller` when it has none. The strict TS
    // schema took `manifest_path` as a string only, so the whole snapshot and every frame carrying such an entry was
    // refused and the Library showed no Epic titles. A `null` there means "unset", the same as an absent key: the wire
    // carries neither.
    let rig = rig();
    // The key set and value types of a real `installed.json` entry (legendary 0.20.x, two installs), written by hand.
    let body = r#"{"Emu": {"app_name": "Emu", "base_urls": [], "can_run_offline": true, "egl_guid": "", "executable": "Emu.app", "install_path": "/G/Emu", "install_size": 1234, "install_tags": [], "is_dlc": false, "is_preloaded": false, "launch_parameters": "", "manifest_path": null, "needs_verification": false, "platform": "Mac", "prereq_info": null, "requires_ot": false, "save_path": null, "title": "Emu", "uninstaller": null, "version": "1.0"}}"#;
    std::fs::write(&rig.ctx.paths.installed_json, body).unwrap();
    library::refresh_installed(&rig.ctx);
    settle(&rig);

    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 1);
    let mut nulls = Vec::new();
    null_paths(&frames[0], "frame", &mut nulls);
    assert!(nulls.is_empty(), "a frame carries no null: {nulls:?}");
    let info = frames[0]["installed"][0]["info"].as_object().unwrap();
    for key in ["manifest_path", "save_path", "prereq_info"] {
        assert!(!info.contains_key(key), "{key} is absent, not null");
    }
    // The set keys ride as they are.
    assert_eq!(info["install_path"], "/G/Emu");
    assert_eq!(info["egl_guid"], "");

    let value = dispatch_sync("legendary_library_snapshot", &[], &rig.ctx).unwrap();
    let mut nulls = Vec::new();
    null_paths(&value, "snapshot", &mut nulls);
    assert!(nulls.is_empty(), "the snapshot carries no null: {nulls:?}");
    assert_eq!(value["installed"][0]["appName"], "Emu");
    // The state keeps the file as it is: only the wire leaves the nulls out.
    let state = rig.ctx.library();
    let Some(gamelib_store::json::Json::Obj(kept)) = state.installed_games.get("Emu") else {
        panic!("the entry is kept");
    };
    assert!(matches!(
        kept.get("manifest_path"),
        Some(gamelib_store::json::Json::Null)
    ));
}

#[test]
fn applying_a_mac_arch_verdict_to_a_loaded_title_is_one_frame_and_to_nothing_is_none() {
    use gamelib_legendary::ctx::MacArchVerdict;
    let rig = rig();
    write_metadata(&rig, "Alpha");
    library::load_games_in_account(&rig.ctx);
    library::game_info(&rig.ctx, "Alpha", false)
        .unwrap()
        .unwrap();
    settle(&rig);
    let before = rig.ui.frames().len();

    library::apply_mac_arch(&rig.ctx, "Alpha", MacArchVerdict::Bits32);
    settle(&rig);
    let all = rig.ui.frames();
    assert_eq!(all.len(), before + 1, "{all:?}");
    assert_eq!(all[before]["games"][0]["mac_arch"], "32");
    // The same verdict again changes nothing; a title that is not loaded is not a library write.
    library::apply_mac_arch(&rig.ctx, "Alpha", MacArchVerdict::Bits32);
    library::apply_mac_arch(&rig.ctx, "Nowhere", MacArchVerdict::Bits64);
    settle(&rig);
    assert_eq!(rig.ui.frames().len(), before + 1);

    // The op refuses a verdict that is neither 32 nor 64.
    for verdict in ["", "16", "64-bit", "x86_64"] {
        let answer = dispatch_sync(
            "legendary_apply_mac_arch",
            &[json!({ "appName": "Alpha", "verdict": verdict })],
            &rig.ctx,
        );
        assert_eq!(
            answer,
            Err("legendary_apply_mac_arch:bad-args".to_string()),
            "{verdict:?}"
        );
    }
}

#[test]
fn the_sweep_probes_at_most_twenty_mac_installs_one_at_a_time_and_only_on_a_mac_with_a_probe() {
    use gamelib_legendary::ctx::MacArchVerdict;
    use gamelib_legendary::testing::ScriptedMacArchProbe;

    let installs: Vec<(String, String)> = (0..25)
        .map(|i| (format!("App{i:02}"), format!("/G/App{i:02}")))
        .collect();
    let refs: Vec<(&str, &str)> = installs
        .iter()
        .map(|(a, p)| (a.as_str(), p.as_str()))
        .collect();
    let block_on = |ctx: &LegendaryCtx| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(library::mac_arch_sweep(ctx))
    };

    // No probe installed: nothing is asked and nothing is applied.
    let rig = rig();
    write_installed(&rig, &refs);
    library::refresh_installed(&rig.ctx);
    assert!(block_on(&rig.ctx).is_empty());

    // A probe on a Mac: the first twenty, in installed order, each applied.
    let probe = Arc::new(ScriptedMacArchProbe::new());
    let mut probe_builder = ScriptedMacArchProbe::new();
    for (app, _) in &installs {
        probe_builder = probe_builder.with(app, MacArchVerdict::Bits64);
    }
    let probe_with_verdicts = Arc::new(probe_builder);
    let ctx = rig
        .ctx
        .clone()
        .with_mac_arch_probe(probe_with_verdicts.clone());
    let applied = block_on(&ctx);
    assert_eq!(applied.len(), 20);
    let asked: Vec<String> = probe_with_verdicts
        .asked()
        .into_iter()
        .map(|(app, _, _)| app)
        .collect();
    let want: Vec<String> = installs.iter().take(20).map(|(a, _)| a.clone()).collect();
    assert_eq!(asked, want);
    // The verdicts are recorded, so a second sweep probes the five that were left.
    let second = block_on(&ctx);
    assert_eq!(second.len(), 5);

    // The same installs on a host that is not a Mac are never probed.
    let home = FakeHome::new("legendary-mirror-sweep-linux-");
    let linux = LegendaryCtx::new(
        launch_ctx(home.root(), Shutdown::new(), None),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Linux,
        false,
    )
    .with_mac_arch_probe(probe.clone());
    std::fs::create_dir_all(&linux.paths.config_dir).unwrap();
    std::fs::write(
        &linux.paths.installed_json,
        r#"{"A": {"app_name": "A", "platform": "Mac", "install_path": "/G/A"}}"#,
    )
    .unwrap();
    library::refresh_installed(&linux);
    assert!(block_on(&linux).is_empty());
    assert!(probe.asked().is_empty());
}

/// A Mac arch probe that never answers: every ask is counted and then waits forever.
struct HangingMacArchProbe {
    asked: std::sync::atomic::AtomicUsize,
}

impl HangingMacArchProbe {
    fn new() -> HangingMacArchProbe {
        HangingMacArchProbe {
            asked: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn asked(&self) -> usize {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl gamelib_legendary::ctx::MacArchProbe for HangingMacArchProbe {
    fn verdict<'a>(
        &'a self,
        _app_name: &'a str,
        _install_path: &'a str,
        _executable: Option<&'a str>,
    ) -> gamelib_legendary::runner::SeamFuture<'a, Option<gamelib_legendary::ctx::MacArchVerdict>>
    {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(std::future::pending())
    }
}

/// G-91.1-4 (WR-04 of the 91.1 review): the sidecar-reachable `legendary_library_init` op runs its init and Mac arch
/// sweep under `LIBRARY_INIT_TIMEOUT`, as the shell boot does, so a probe that never answers cannot hold it forever.
/// The clock is paused because a real 45 s wait would make this file slow; with the probe pending forever the runtime
/// is idle, so the paused clock jumps to the next timer (the bound's).
#[tokio::test(start_paused = true)]
async fn the_library_init_op_answers_inside_its_bound_when_a_probe_never_answers() {
    let rig = rig();
    write_installed(&rig, &[("Alpha", "/G/Alpha")]);
    let probe = Arc::new(HangingMacArchProbe::new());
    let ctx = rig.ctx.clone().with_mac_arch_probe(probe.clone());

    let started = tokio::time::Instant::now();
    let answer = tokio::time::timeout(
        library::LIBRARY_INIT_TIMEOUT + Duration::from_secs(5),
        gamelib_legendary::dispatch("legendary_library_init", &[], &ctx),
    )
    .await
    .expect("legendary_library_init answered inside its bound");
    let waited = started.elapsed();

    assert_eq!(answer, Ok(Value::Null));
    assert!(
        waited >= library::LIBRARY_INIT_TIMEOUT,
        "the bound ended a real wait, not an early return: {waited:?}"
    );
    assert_eq!(probe.asked(), 1, "the sweep asked the probe exactly once");
    assert!(
        ctx.library().installed_games.contains_key("Alpha"),
        "the init half ran before the cut"
    );
}

#[test]
fn a_failed_writer_spawn_owes_one_full_frame_and_the_next_write_sends_it() {
    let rig = rig();
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/G/v0")]);

    mirror::fail_next_writer_spawn(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    assert!(rig.ui.frames().is_empty(), "no writer, no frame");
    assert_eq!(mirror::queued(&rig.ctx), 0);
    assert!(mirror::full_pending(&rig.ctx), "one full frame is owed");
    assert!(!mirror::wait_idle(&rig.ctx, Duration::from_millis(100)));

    write_installed(&rig, &[("Alpha", "/G/after")]);
    library::refresh_installed(&rig.ctx);
    settle(&rig);
    let frames = rig.ui.frames();
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert_eq!(frames[0]["full"], true);
    assert_eq!(frames[0]["rev"], mirror::snapshot(&rig.ctx).rev);
    assert_eq!(
        frames[0]["installed"][0]["info"]["install_path"],
        "/G/after"
    );
    assert!(!mirror::full_pending(&rig.ctx));
    let lines = rig.log.full_frame_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
}

#[test]
fn a_failed_writer_spawn_holds_no_registrant() {
    let rig = rig();
    write_installed(&rig, &[("Alpha", "/G/v0")]);
    mirror::fail_next_writer_spawn(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    assert!(
        mirror::full_pending(&rig.ctx),
        "the forced failure happened"
    );
    let held = rig.shutdown.drain(Duration::from_millis(200));
    assert!(held.is_empty(), "{held:?}");
}
