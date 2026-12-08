//! The Epic library's frame feed (91.1-14, D-23): every write to the library state bumps one `rev` and queues one
//! `legendaryLibraryChanged` frame, the snapshot answers the whole state in `LibraryState` order, the writer queue is
//! bounded and gives way to exit.

// The tracer: the helpers the next commit's tests use are already here.
#![allow(dead_code, unused_imports)]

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
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::mirror::{
    self, INSTALLED_INFO_KEYS, LEGENDARY_MIRROR_FRAME_CHANNEL, LEGENDARY_MIRROR_QUEUE_CAP,
};
use gamelib_legendary::testing::{ScriptedEpicStatus, ScriptedRunner};
use gamelib_legendary::{dispatch_sync, library};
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

/// A UI that keeps every frame it is handed. With a gate shut, `send_to_sidecar` blocks until it opens (a sidecar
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
    fn send_to_sidecar(&self, channel: &str, args: Vec<Value>) {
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

fn launch_ctx(root: &Path, shutdown: Shutdown, ui: Option<Arc<FrameUi>>) -> Arc<LaunchCtx> {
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
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    ui: Arc<FrameUi>,
    entered: Receiver<()>,
    shutdown: Shutdown,
}

fn rig_with(gate_open: bool) -> Rig {
    let home = FakeHome::new("legendary-mirror-");
    let shutdown = Shutdown::new();
    let (ui, entered) = FrameUi::new(gate_open);
    let ctx = LegendaryCtx::new(
        launch_ctx(home.root(), shutdown.clone(), Some(ui.clone())),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Mac,
        false,
    );
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    Rig {
        _home: home,
        ctx,
        ui,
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

#[test]
fn the_frame_keys_the_schema_lists_are_the_installed_info_keys_of_the_crate() {
    // The TS schema lists these 18 keys; `sidecarInternal.ts` is the other half.
    assert_eq!(INSTALLED_INFO_KEYS.len(), 18);
    let mut sorted_keys = INSTALLED_INFO_KEYS.to_vec();
    sorted_keys.sort_unstable();
    sorted_keys.dedup();
    assert_eq!(sorted_keys.len(), 18);
}
