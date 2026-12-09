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

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::InstallCtx;
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, BridgePaths, BridgeStore};
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm};
use serde_json::{json, Value};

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
    fn notify(&self, title: &str, _: &'static str, _: &'static str) {
        locked(&self.toasts).push(title.to_string());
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
    BridgeCtx {
        store: Arc::new(NoStore),
        paths: BridgePaths {
            user_home: PathBuf::from(HOME),
            built_shim86: PathBuf::from("steam_api.dll"),
            built_shim64: PathBuf::from("steam_api64.dll"),
        },
        scans: Arc::new(InProcessScans),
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
