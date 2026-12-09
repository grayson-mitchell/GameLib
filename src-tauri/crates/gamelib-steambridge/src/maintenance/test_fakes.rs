//! Recording fakes for the maintenance ops' unit tests (95.3-07): every port records what it was asked, and the
//! library answers what the test scripted. The depot and the catalogue answer nothing: an op that needs them
//! extends this recorder in its own plan.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::clock::Clock;
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{Map, Value};

use super::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use super::MaintenanceCtx;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One `uninstall_observe` call: the app, the source, the roots and `bridgeAuthoritative`.
pub type ObserveCall = (String, String, Value, bool);

/// Every maintenance port in one recorder.
pub struct MFake {
    /// Every `uninstall_observe` call, in order.
    pub observes: Mutex<Vec<ObserveCall>>,
    /// Makes `uninstall_observe` fail.
    pub observe_fails: AtomicBool,
}

impl MFake {
    pub fn new() -> Arc<MFake> {
        Arc::new(MFake {
            observes: Mutex::new(Vec::new()),
            observe_fails: AtomicBool::new(false),
        })
    }

    /// A maintenance context over this recorder.
    pub fn ctx(self: &Arc<Self>) -> MaintenanceCtx {
        MaintenanceCtx {
            depot: self.clone(),
            library: self.clone(),
            copies: self.clone(),
            clock: Arc::new(Zero),
        }
    }

    pub fn observe_count(&self) -> usize {
        locked(&self.observes).len()
    }
}

struct Zero;

impl Clock for Zero {
    fn now_ms(&self) -> u64 {
        0
    }
}

impl MaintenanceDepot for MFake {
    fn update_context(&self, _: &str) -> Value {
        Value::Null
    }
    fn estimate(&self, _: Value, _: &CancelToken) -> Value {
        Value::Null
    }
    fn download_depots(&self, _: Value, _: &CancelToken) -> Value {
        Value::Null
    }
    fn verify(&self, _: Value, _: &CancelToken) -> Value {
        Value::Null
    }
    fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
        None
    }
    fn disk_free_bytes(&self, _: &str) -> Option<f64> {
        None
    }
    fn default_steam_path(&self) -> String {
        String::new()
    }
}

impl MaintenanceLibrary for MFake {
    fn update_state(&self, _: &str) -> Option<Value> {
        None
    }
    fn update_invalidate(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn uninstall_observe(
        &self,
        app_id: &str,
        source: &str,
        roots: &Value,
        bridge_authoritative: bool,
    ) -> Result<(), String> {
        locked(&self.observes).push((
            app_id.to_string(),
            source.to_string(),
            roots.clone(),
            bridge_authoritative,
        ));
        if self.observe_fails.load(Ordering::SeqCst) {
            Err("scripted".to_string())
        } else {
            Ok(())
        }
    }
}

impl Copies for MFake {
    fn t(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn t_unescaped(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
}
