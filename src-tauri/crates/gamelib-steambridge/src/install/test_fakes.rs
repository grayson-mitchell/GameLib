//! Counting fakes for the install op's unit tests (95.2-06): every port records what it was asked, and the depot
//! answers what the test scripted, optionally holding the call until the test lets it go.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};

use super::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use super::InstallCtx;
use crate::place::PlaceArgs;
use crate::ports::{BridgeCtx, BridgeEngine, BridgePaths, BridgeStore};
use crate::redist::RedistInstallArgs;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A depot call that waits for the test: it signals `entered`, then blocks on `release`.
pub struct Gate {
    pub entered: Sender<()>,
    pub release: Receiver<()>,
}

/// Every install port in one recorder.
pub struct Fake {
    /// The argument of each depot call.
    pub depot_calls: Mutex<Vec<Value>>,
    /// What the depot answers.
    pub depot_answer: Mutex<Result<Value, String>>,
    /// Holds the first depot call until released.
    pub gate: Mutex<Option<Gate>>,
    /// Makes the depot panic.
    pub depot_panics: AtomicBool,
    /// Every steampoll op, in order.
    pub poll_calls: Mutex<Vec<(String, Value)>>,
    /// Makes every steampoll op fail.
    pub poll_fails: AtomicBool,
    /// Every `bridge_failed` call.
    pub failed: Mutex<Vec<(String, bool)>>,
    /// Every frontend message.
    pub emits: Mutex<Vec<(String, Value)>>,
    /// Every bus event.
    pub bus: Mutex<Vec<(String, Value)>>,
    /// Every toast: title, key, default.
    pub toasts: Mutex<Vec<(Option<String>, &'static str, &'static str)>>,
    /// The library title the toast reads.
    pub title: Mutex<Option<String>>,
    /// Any call to a step (resolve, place, redist) or the engine.
    pub step_calls: AtomicUsize,
    /// Makes the launch exe unresolvable.
    pub no_exe: AtomicBool,
    /// The launch exe the resolve answers instead of the default one under the app's own bottle.
    pub exe_override: Mutex<Option<String>>,
    /// What the placement answers.
    pub place_answer: Mutex<Value>,
    /// The argument of each placement call.
    pub place_calls: Mutex<Vec<PlaceArgs>>,
    /// What the engine answers.
    pub engine_answer: Mutex<Result<Value, String>>,
    /// Every engine op, in order.
    pub engine_calls: Mutex<Vec<(String, Value)>>,
    /// Makes the placement panic.
    pub place_panics: AtomicBool,
    /// The argument of each redist call.
    pub redist_calls: Mutex<Vec<RedistInstallArgs>>,
    /// What the redist answers.
    pub redist_answer: Mutex<Result<Value, String>>,
    /// Every `bridge_installed` call: the app and the install path.
    pub installed: Mutex<Vec<(String, String)>>,
    /// Every known-fix report, by app id.
    pub ceg_reports: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new() -> Arc<Fake> {
        Arc::new(Fake {
            depot_calls: Mutex::new(Vec::new()),
            depot_answer: Mutex::new(Ok(json!({ "result": { "status": "done" } }))),
            gate: Mutex::new(None),
            depot_panics: AtomicBool::new(false),
            poll_calls: Mutex::new(Vec::new()),
            poll_fails: AtomicBool::new(false),
            failed: Mutex::new(Vec::new()),
            emits: Mutex::new(Vec::new()),
            bus: Mutex::new(Vec::new()),
            toasts: Mutex::new(Vec::new()),
            title: Mutex::new(None),
            step_calls: AtomicUsize::new(0),
            no_exe: AtomicBool::new(false),
            exe_override: Mutex::new(None),
            place_answer: Mutex::new(json!({ "status": "already-placed" })),
            place_calls: Mutex::new(Vec::new()),
            engine_answer: Mutex::new(Ok(json!({ "outcome": "removed" }))),
            engine_calls: Mutex::new(Vec::new()),
            place_panics: AtomicBool::new(false),
            redist_calls: Mutex::new(Vec::new()),
            redist_answer: Mutex::new(Ok(json!({
                "status": "settled", "installed": [], "failed": []
            }))),
            installed: Mutex::new(Vec::new()),
            ceg_reports: Mutex::new(Vec::new()),
        })
    }

    /// An install context over this recorder for `platform`, with its own shutdown.
    pub fn ctx(self: &Arc<Self>, platform: &'static str) -> InstallCtx {
        self.ctx_with(platform, Shutdown::new())
    }

    pub fn ctx_with(self: &Arc<Self>, platform: &'static str, shutdown: Shutdown) -> InstallCtx {
        InstallCtx {
            depot: self.clone(),
            poll: self.clone(),
            library: self.clone(),
            steps: self.clone(),
            engine: self.clone(),
            fixes: self.clone(),
            notifier: self.clone(),
            frontend: self.clone(),
            user_home: PathBuf::from("/gamelib-steambridge-test-home"),
            platform,
            shutdown,
        }
    }

    pub fn depot_count(&self) -> usize {
        locked(&self.depot_calls).len()
    }

    /// The `status` of every `gameStatusUpdate` frame sent, in order.
    pub fn statuses(&self) -> Vec<String> {
        locked(&self.emits)
            .iter()
            .filter(|(channel, _)| channel == "gameStatusUpdate")
            .map(|(_, payload)| {
                payload[0]["status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }

    /// The `finalized` flag of every `steampoll_bridge_finalized` call, in order.
    pub fn finalized_marks(&self) -> Vec<bool> {
        locked(&self.poll_calls)
            .iter()
            .filter(|(op, _)| op == "steampoll_bridge_finalized")
            .map(|(_, args)| args["finalized"].as_bool().unwrap_or_default())
            .collect()
    }

    /// Nothing at all was sent: no frame, no bus event, no toast, no mark.
    pub fn nothing_sent(&self) -> bool {
        locked(&self.emits).is_empty()
            && locked(&self.bus).is_empty()
            && locked(&self.toasts).is_empty()
            && locked(&self.poll_calls).is_empty()
            && locked(&self.failed).is_empty()
    }
}

impl DepotInstall for Fake {
    fn install(&self, args: Value) -> Result<Value, String> {
        locked(&self.depot_calls).push(args);
        if self.depot_panics.load(Ordering::SeqCst) {
            panic!("scripted depot panic");
        }
        if let Some(gate) = locked(&self.gate).take() {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        locked(&self.depot_answer).clone()
    }
}

/// The two steampoll ops that removing only the game uses, run for real over the roots each call names (quick
/// 261231-cdj), and recorded, so a test sees what left the disk. Every other op answers `{}`.
#[derive(Default)]
pub struct DiskPoll {
    pub calls: Mutex<Vec<(String, Value)>>,
}

impl DiskPoll {
    /// The `source` of each call on `channel`, in order.
    pub fn sources(&self, channel: &str) -> Vec<String> {
        locked(&self.calls)
            .iter()
            .filter(|(op, _)| op == channel)
            .filter_map(|(_, args)| args["source"].as_str().map(str::to_string))
            .collect()
    }
}

impl InstallPollOps for DiskPoll {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        use gamelib_steampoll::acf_state::{read_acf_state, AcfSource, PollRoots};
        locked(&self.calls).push((op.to_string(), args.clone()));
        if !matches!(op, "steampoll_acf_read_state" | "steampoll_acf_remove_copy") {
            return Ok(json!({}));
        }
        let bad = |e: serde_json::Error| e.to_string();
        let roots: PollRoots = serde_json::from_value(args["roots"].clone()).map_err(bad)?;
        let source: AcfSource = serde_json::from_value(args["source"].clone()).map_err(bad)?;
        let app = args["appId"].as_str().unwrap_or_default();
        if op == "steampoll_acf_read_state" {
            serde_json::to_value(read_acf_state(&roots, app, source)).map_err(bad)
        } else {
            let gone = gamelib_steampoll::acf_copies::remove_copy(&roots, app, source);
            serde_json::to_value(gone).map_err(bad)
        }
    }
}

/// A temp home holding `app`'s bridge bottle with an installed game (`steamapps/common/Hoard` and its manifest)
/// and a file in each of `folders` under `drive_c`.
pub fn home_with_game(app: &str, folders: &[&str]) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let steamapps = bridge_steamapps(home.path(), app);
    let drive_c = gamelib_steaminstall::bridge_facts::bottle_dir(
        home.path(),
        &format!("GameLibSteamBridge-{app}"),
    )
    .join("drive_c");
    std::fs::create_dir_all(steamapps.join("common/Hoard")).unwrap();
    std::fs::write(steamapps.join("common/Hoard/Hoard.exe"), "x").unwrap();
    write_manifest(&steamapps, app, "Hoard", "4");
    for folder in folders {
        std::fs::create_dir_all(drive_c.join(folder)).unwrap();
        std::fs::write(drive_c.join(folder).join("a"), "x").unwrap();
    }
    home
}

/// The `steamapps` of `app`'s bridge bottle under `home`.
pub fn bridge_steamapps(home: &std::path::Path, app: &str) -> PathBuf {
    gamelib_steaminstall::bridge_facts::bottle_steamapps_dir(
        home,
        &format!("GameLibSteamBridge-{app}"),
    )
}

/// `app`'s manifest in `steamapps`.
pub fn write_manifest(steamapps: &std::path::Path, app: &str, installdir: &str, state_flags: &str) {
    let manifest = format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\"{app}\"\n\t\"installdir\"\t\"{installdir}\"\n\t\"StateFlags\"\t\"{state_flags}\"\n}}\n"
    );
    std::fs::write(steamapps.join(format!("appmanifest_{app}.acf")), manifest).unwrap();
}

impl InstallPollOps for Fake {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        locked(&self.poll_calls).push((op.to_string(), args));
        if self.poll_fails.load(Ordering::SeqCst) {
            Err("scripted".to_string())
        } else {
            Ok(json!({}))
        }
    }
}

impl InstallLibrary for Fake {
    fn bridge_installed(&self, app_id: &str, install_path: &str) -> Result<(), String> {
        locked(&self.installed).push((app_id.to_string(), install_path.to_string()));
        Ok(())
    }
    fn bridge_failed(&self, app_id: &str, mark: bool) -> Result<(), String> {
        locked(&self.failed).push((app_id.to_string(), mark));
        Ok(())
    }
    fn title(&self, _: &str) -> Option<String> {
        locked(&self.title).clone()
    }
}

impl InstallSteps for Fake {
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String> {
        self.step_calls.fetch_add(1, Ordering::SeqCst);
        if self.no_exe.load(Ordering::SeqCst) {
            return None;
        }
        if let Some(exe) = locked(&self.exe_override).clone() {
            return Some(exe);
        }
        let bottle = bridge_bottle_name_for(app_id)?;
        let home = PathBuf::from("/gamelib-steambridge-test-home");
        let exe = bottle_steamapps_dir(&home, &bottle).join("common/Game/Game.exe");
        exe.to_str().map(str::to_string)
    }
    fn place_shim(&self, args: &PlaceArgs) -> Value {
        self.step_calls.fetch_add(1, Ordering::SeqCst);
        locked(&self.place_calls).push(args.clone());
        if self.place_panics.load(Ordering::SeqCst) {
            panic!("scripted placement panic");
        }
        locked(&self.place_answer).clone()
    }
    fn redist(&self, args: &RedistInstallArgs) -> Result<Value, String> {
        self.step_calls.fetch_add(1, Ordering::SeqCst);
        locked(&self.redist_calls).push(args.clone());
        locked(&self.redist_answer).clone()
    }
}

impl BridgeEngine for Fake {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.step_calls.fetch_add(1, Ordering::SeqCst);
        locked(&self.engine_calls).push((op.to_string(), args));
        locked(&self.engine_answer).clone()
    }
}

impl FixReporter for Fake {
    fn report_ceg(&self, app_id: &str) {
        self.step_calls.fetch_add(1, Ordering::SeqCst);
        locked(&self.ceg_reports).push(app_id.to_string());
    }
}

impl Notifier for Fake {
    fn notify(&self, title: Option<&str>, body_key: &'static str, body_default: &'static str) {
        locked(&self.toasts).push((title.map(str::to_string), body_key, body_default));
    }
}

impl Frontend for Fake {
    fn emit(&self, channel: &str, payload: Value) {
        locked(&self.emits).push((channel.to_string(), payload));
    }
    fn bus(&self, event: &str, payload: Value) {
        locked(&self.bus).push((event.to_string(), payload));
    }
}

/// A store that holds nothing and refuses every write.
pub struct NoStore;

impl BridgeStore for NoStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Err("read-only".to_string())
    }
}

/// A store of `steam_metadata` entries by app id, each holding its `bridge` record (or none).
pub struct MemStore {
    entries: Mutex<std::collections::BTreeMap<String, Option<Value>>>,
}

impl MemStore {
    /// A store with an entry (and no `bridge` record) for each of `apps`.
    pub fn with_entries(apps: &[&str]) -> Arc<MemStore> {
        Arc::new(MemStore {
            entries: Mutex::new(apps.iter().map(|a| (a.to_string(), None)).collect()),
        })
    }

    /// Seeds `app_id`'s `bridge` record (the entry must exist).
    pub fn replace_bridge_record_for_test(&self, app_id: &str, record: Value) {
        locked(&self.entries).insert(app_id.to_string(), Some(record));
    }

    /// The `bridge` record of `app_id` now.
    pub fn record(&self, app_id: &str) -> Option<Value> {
        locked(&self.entries).get(app_id).cloned().flatten()
    }
}

impl BridgeStore for MemStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        self.record(app_id)
    }
    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        match locked(&self.entries).get_mut(app_id) {
            Some(slot) => {
                *slot = record;
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

/// A bridge context over fictional paths and a store that holds nothing.
pub fn bridge_ctx() -> BridgeCtx {
    bridge_ctx_over(Arc::new(NoStore))
}

/// A bridge context over fictional paths and `store`.
pub fn bridge_ctx_over(store: Arc<dyn BridgeStore>) -> BridgeCtx {
    BridgeCtx {
        store,
        paths: BridgePaths {
            user_home: PathBuf::from("/gamelib-steambridge-test-home"),
            built_shim86: PathBuf::from("steam_api.dll"),
            built_shim64: PathBuf::from("steam_api64.dll"),
        },
        scans: Arc::new(crate::prod::InProcessScans),
        cm: Arc::new(crate::ports::test_support::NoCm),
        shutdown: Shutdown::new(),
    }
}

/// A good `steambridge_install` payload for `app_id` with bottle settings.
pub fn install_call(app_id: &str) -> Value {
    json!({
        "appId": app_id,
        "installArgs": { "path": "/Games", "platformToInstall": "Windows" },
        "bottleSettings": { "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}") },
        "removal": {
            "knownInstalls": null,
            "selfKey": "k",
            "protectedRoots": ["/Games"],
            "protectedNames": ["Steam"]
        }
    })
}
