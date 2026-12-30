//! Recording ports for the install op's own-binary tests (95.2-10): the owed finish is process-wide state and the
//! shutdown token is a process-wide singleton, so the tests that cancel it or sweep the owed table each live in a
//! binary of their own, over these small recorders instead of the crate's `cfg(test)` fakes.
//!
//! Every port records what it was asked; the depot answers what the test's closure says. Nothing here reads a
//! path or spawns a process. Secret hygiene (T-28-04): nothing derives `Debug`.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::InstallCtx;
use gamelib_steambridge::maintenance::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, BridgePaths, BridgeStore, PeScans};
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm};
use serde_json::{json, Map, Value};

/// What the depot answers for one call (the call's argument object in).
pub type DepotScript = Box<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

/// The user's home the recorder's paths sit under: fictional, nothing is read from it.
pub const HOME: &str = "/gamelib-steambridge-test-home";

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every install port in one recorder.
pub struct Rec {
    depot: DepotScript,
    emits: Mutex<Vec<(String, Value)>>,
    finalized: Mutex<Vec<(String, bool)>>,
    toasts: Mutex<Vec<String>>,
}

impl Rec {
    pub fn new(depot: DepotScript) -> Arc<Rec> {
        Arc::new(Rec {
            depot,
            emits: Mutex::new(Vec::new()),
            finalized: Mutex::new(Vec::new()),
            toasts: Mutex::new(Vec::new()),
        })
    }

    /// A recorder whose depot finishes every download.
    pub fn finishing() -> Arc<Rec> {
        Rec::new(Box::new(|_| Ok(json!({ "result": { "status": "done" } }))))
    }

    /// An install context over this recorder as macOS, registering with `shutdown`.
    pub fn ctx(self: &Arc<Self>, shutdown: Shutdown) -> InstallCtx {
        InstallCtx {
            depot: self.clone(),
            poll: self.clone(),
            library: self.clone(),
            steps: self.clone(),
            engine: self.clone(),
            fixes: self.clone(),
            notifier: self.clone(),
            frontend: self.clone(),
            user_home: PathBuf::from(HOME),
            platform: "darwin",
            shutdown,
        }
    }

    /// The `status` of every `gameStatusUpdate` frame sent for `app`, in order.
    pub fn statuses(&self, app: &str) -> Vec<String> {
        locked(&self.emits)
            .iter()
            .filter(|(channel, payload)| {
                channel == "gameStatusUpdate" && payload[0]["appName"].as_str() == Some(app)
            })
            .map(|(_, payload)| {
                payload[0]["status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    }

    /// How many `done` frames were sent for `app`.
    pub fn dones(&self, app: &str) -> usize {
        self.statuses(app).iter().filter(|s| *s == "done").count()
    }

    /// The finalized marks written for `app`, in order.
    pub fn finalized(&self, app: &str) -> Vec<bool> {
        locked(&self.finalized)
            .iter()
            .filter(|(a, _)| a == app)
            .map(|(_, f)| *f)
            .collect()
    }

    /// How many toasts were shown.
    pub fn toast_count(&self) -> usize {
        locked(&self.toasts).len()
    }
}

impl DepotInstall for Rec {
    fn install(&self, args: Value) -> Result<Value, String> {
        (self.depot)(&args)
    }
}

impl InstallPollOps for Rec {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "steampoll_bridge_finalized" {
            locked(&self.finalized).push((
                args["appId"].as_str().unwrap_or_default().to_string(),
                args["finalized"].as_bool().unwrap_or_default(),
            ));
        }
        Ok(json!({}))
    }
}

impl InstallLibrary for Rec {
    fn bridge_installed(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn bridge_failed(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn title(&self, _: &str) -> Option<String> {
        None
    }
}

impl InstallSteps for Rec {
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String> {
        let bottle = bridge_bottle_name_for(app_id)?;
        let exe = bottle_steamapps_dir(&PathBuf::from(HOME), &bottle).join("common/Game/Game.exe");
        exe.to_str().map(str::to_string)
    }
    fn place_shim(&self, _: &PlaceArgs) -> Value {
        json!({ "status": "already-placed" })
    }
    fn redist(&self, _: &RedistInstallArgs) -> Result<Value, String> {
        Ok(json!({ "status": "settled", "installed": [], "failed": [] }))
    }
}

impl BridgeEngine for Rec {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Ok(json!({ "outcome": "removed" }))
    }
}

impl FixReporter for Rec {
    fn report_ceg(&self, _: &str) {}
}

impl Notifier for Rec {
    fn notify(&self, title: Option<&str>, _: &'static str, _: &'static str) {
        locked(&self.toasts).push(title.unwrap_or_default().to_string());
    }
}

impl Frontend for Rec {
    fn emit(&self, channel: &str, payload: Value) {
        locked(&self.emits).push((channel.to_string(), payload));
    }
    fn bus(&self, _: &str, _: Value) {}
}

/// A store that holds nothing and refuses every write.
struct NoStore;

impl BridgeStore for NoStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Err("read-only".to_string())
    }
}

/// A CM that answers every read as down: the install op never reaches it over these steps.
struct NoCm;

impl InstallCm for NoCm {
    fn acquire(&self, _: &str, _: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _: &str) -> Option<u32> {
        None
    }
    fn release(&self, _: u32) {}
    fn licenses(&self, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn product_info(
        &self,
        _: u32,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn manifest_request_code(
        &self,
        _: u32,
        _: u32,
        _: u32,
        _: String,
        _: String,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn anon_product_info(
        &self,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn ensure_client_ready(&self, _: &str) -> Value {
        json!({ "status": "needs-install", "ready": false })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

/// A bridge context over fictional paths, a store that holds nothing and `shutdown`.
pub fn bridge_ctx(shutdown: Shutdown) -> BridgeCtx {
    bridge_ctx_with(shutdown, Arc::new(NoStore), Arc::new(InProcessScans))
}

/// [`bridge_ctx`] over a store and the PE scans of the test's own (a test that plants what they answer).
pub fn bridge_ctx_with(
    shutdown: Shutdown,
    store: Arc<dyn BridgeStore>,
    scans: Arc<dyn PeScans>,
) -> BridgeCtx {
    BridgeCtx {
        store,
        paths: BridgePaths {
            user_home: PathBuf::from(HOME),
            built_shim86: PathBuf::from("steam_api.dll"),
            built_shim64: PathBuf::from("steam_api64.dll"),
        },
        scans,
        cm: Arc::new(NoCm),
        shutdown,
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

/// What a depot job (the update delta or the verify) answers for one call: the argument object in, and the op's
/// own cancel token (a script may block until a quit cancels it, as the real job does).
pub type JobScript = Box<dyn Fn(&Value, &CancelToken) -> Value + Send + Sync>;

/// The names of the depot calls a [`MaintRec`] records.
pub const CALL_CONTEXT: &str = "context";
pub const CALL_ESTIMATE: &str = "estimate";
pub const CALL_DISK: &str = "disk";
pub const CALL_UPDATE_JOB: &str = "update-job";
pub const CALL_VERIFY_JOB: &str = "verify-job";
pub const CALL_INSTALLED: &str = "installed";

/// A good update context for `app`: its per-game bottle and two installed depots, over fictional paths.
pub fn good_context(app: &str) -> Value {
    json!({
        "bridgeBottleName": format!("GameLibSteamBridge-{app}"),
        "steamappsDir": format!("{HOME}/steamapps"),
        "installdir": "Game",
        "branch": "public",
        "oldGidByDepot": [["1001", "11"], ["1002", "22"]]
    })
}

/// A delta job outcome that committed.
pub fn committed_delta() -> Value {
    json!({
        "status": "done",
        "delta": {
            "mode": "chunk", "changedFiles": [], "removedFiles": [],
            "reusedBytes": 0, "cdnBytes": 0, "peakBytes": 0, "committed": true
        }
    })
}

/// Every maintenance port in one recorder: the depot's two jobs answer what the test's closures say (a closure
/// may block until the op's token is cancelled), the reads answer the fields below, and the library and the
/// catalogue record what they were asked. Nothing here reads a path or spawns a process.
pub struct MaintRec {
    update_job: JobScript,
    verify_job: JobScript,
    /// What the update context answers; `None` is [`good_context`] for the app asked about.
    pub context: Mutex<Option<Value>>,
    /// What the installed-depots read answers; `None` is an unreadable manifest.
    pub installed: Mutex<Option<Value>>,
    /// What the estimate answers.
    pub estimate: Mutex<Value>,
    /// The free bytes the disk read answers; `None` is an unreadable volume.
    pub disk_free: Mutex<Option<f64>>,
    calls: Mutex<Vec<(&'static str, String)>>,
    invalidates: Mutex<Vec<String>>,
    observes: Mutex<Vec<(String, String)>>,
}

impl MaintRec {
    pub fn new(update_job: JobScript, verify_job: JobScript) -> Arc<MaintRec> {
        Arc::new(MaintRec {
            update_job,
            verify_job,
            context: Mutex::new(None),
            installed: Mutex::new(Some(json!({
                "buildid": "321",
                "installedDepots": [
                    { "depotId": "1001", "manifest": "11", "size": "0" },
                    { "depotId": "1002", "manifest": "22", "size": "0" }
                ]
            }))),
            estimate: Mutex::new(json!({
                "targetBuild": "200", "downloadBytes": 10, "peakBytes": 1000,
                "oldManifestAvailable": true, "computedAt": 0
            })),
            disk_free: Mutex::new(Some(1.0e12)),
            calls: Mutex::new(Vec::new()),
            invalidates: Mutex::new(Vec::new()),
            observes: Mutex::new(Vec::new()),
        })
    }

    /// A maintenance context over this recorder.
    pub fn ctx(self: &Arc<Self>) -> MaintenanceCtx {
        MaintenanceCtx {
            depot: self.clone(),
            library: self.clone(),
            copies: self.clone(),
            clock: Arc::new(ZeroClock),
            safety: self.clone(),
        }
    }

    /// How many depot calls were made, any app, any kind.
    pub fn call_count(&self) -> usize {
        locked(&self.calls).len()
    }

    /// How many depot calls named `name` were made for `app`.
    pub fn calls_for(&self, name: &str, app: &str) -> usize {
        locked(&self.calls)
            .iter()
            .filter(|(n, a)| *n == name && a == app)
            .count()
    }

    /// How many `update_invalidate` calls were made.
    pub fn invalidate_count(&self) -> usize {
        locked(&self.invalidates).len()
    }

    /// How many `uninstall_observe` calls were made.
    pub fn observe_count(&self) -> usize {
        locked(&self.observes).len()
    }

    fn record(&self, name: &'static str, app: &str) {
        locked(&self.calls).push((name, app.to_string()));
    }
}

/// A clock that stands still at zero.
struct ZeroClock;

impl Clock for ZeroClock {
    fn now_ms(&self) -> u64 {
        0
    }
}

impl MaintenanceDepot for MaintRec {
    fn update_context(&self, app_id: &str) -> Value {
        self.record(CALL_CONTEXT, app_id);
        locked(&self.context)
            .clone()
            .unwrap_or_else(|| good_context(app_id))
    }
    fn estimate(&self, args: Value, _: &CancelToken) -> Value {
        self.record(CALL_ESTIMATE, args["appId"].as_str().unwrap_or_default());
        locked(&self.estimate).clone()
    }
    fn download_depots(&self, args: Value, cancel: &CancelToken) -> Value {
        self.record(CALL_UPDATE_JOB, args["appId"].as_str().unwrap_or_default());
        (self.update_job)(&args, cancel)
    }
    fn verify(&self, args: Value, cancel: &CancelToken) -> Value {
        self.record(CALL_VERIFY_JOB, args["appId"].as_str().unwrap_or_default());
        (self.verify_job)(&args, cancel)
    }
    fn installed_depots(&self, _: &str, app_id: &str) -> Option<Value> {
        self.record(CALL_INSTALLED, app_id);
        locked(&self.installed).clone()
    }
    fn disk_free_bytes(&self, _: &str) -> Option<f64> {
        self.record(CALL_DISK, "");
        *locked(&self.disk_free)
    }
    fn default_steam_path(&self) -> String {
        format!("{HOME}/steam")
    }
}

/// The update and verify replays never reach the destructive-path guard (only the sweep does, 96.3-12): a call
/// fails closed.
impl gamelib_steaminstall::ports::SafetyOps for MaintRec {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("scripted:no-safety".to_string())
    }
}

impl MaintenanceLibrary for MaintRec {
    fn update_state(&self, _: &str) -> Option<Value> {
        None
    }
    fn update_invalidate(&self, app_id: &str) -> Result<(), String> {
        locked(&self.invalidates).push(app_id.to_string());
        Ok(())
    }
    fn uninstall_observe(
        &self,
        app_id: &str,
        source: &str,
        _: &Value,
        _: bool,
    ) -> Result<(), String> {
        locked(&self.observes).push((app_id.to_string(), source.to_string()));
        Ok(())
    }
}

impl Copies for MaintRec {
    fn t(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
    fn t_unescaped(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
}

/// Places each `{{name}}` of `template` with its param's text.
fn fill(template: &str, params: &Map<String, Value>) -> String {
    let mut out = template.to_string();
    for (name, value) in params {
        let text = match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        out = out.replace(&format!("{{{{{name}}}}}"), &text);
    }
    out
}

/// A good `steambridge_update` payload for `app_id` with the redist pass skipped.
pub fn update_call(app_id: &str) -> Value {
    json!({ "appId": app_id, "running": false, "redistSkipped": "no engine" })
}

/// A good `steambridge_verify` payload for `app_id` with the redist pass skipped.
pub fn verify_call(app_id: &str) -> Value {
    json!({ "appId": app_id, "running": false, "busy": false, "redistSkipped": "no engine" })
}
