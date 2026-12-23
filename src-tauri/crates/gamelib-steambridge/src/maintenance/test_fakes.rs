//! Recording fakes for the maintenance ops' unit tests (95.3-07, extended by 95.3-08): every port records what it
//! was asked, and the depot, the library and the catalogue answer what the test scripted. An op that needs more
//! extends this recorder in its own plan.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::clock::Clock;
use gamelib_steaminstall::ops::cancel_tracked_app;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::SafetyOps;
use serde_json::{json, Map, Value};

use super::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use super::MaintenanceCtx;
use crate::install::test_fakes::Gate;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One `uninstall_observe` call: the app, the source, the roots and `bridgeAuthoritative`.
pub type ObserveCall = (String, String, Value, bool);

/// An absolute path and the bytes a verify model expects at it, or read from it.
pub type PathBytes = (PathBuf, Vec<u8>);

/// The depot call a test can cancel the app's tracked ops after, or hold.
pub const CALL_CONTEXT: &str = "context";
pub const CALL_ESTIMATE: &str = "estimate";
pub const CALL_DISK: &str = "disk";
pub const CALL_JOB: &str = "job";
/// The verify job and the installed-depots read (95.3-09).
pub const CALL_VERIFY: &str = "verify";
pub const CALL_INSTALLED: &str = "installed";

/// Every maintenance port in one recorder.
pub struct MFake {
    /// Every `uninstall_observe` call, in order.
    pub observes: Mutex<Vec<ObserveCall>>,
    /// Makes `uninstall_observe` fail.
    pub observe_fails: AtomicBool,
    /// Every depot call, in order: its name (`context`, `estimate`, `disk`, `job`) and its argument.
    pub calls: Mutex<Vec<(&'static str, Value)>>,
    /// What the context answers; `None` is a good context for the app asked about.
    pub context_answer: Mutex<Option<Value>>,
    /// What the estimate answers.
    pub estimate_answer: Mutex<Value>,
    /// What the delta job answers.
    pub job_answer: Mutex<Value>,
    /// What the verify job answers.
    pub verify_answer: Mutex<Value>,
    /// What the installed-depots read answers; `None` is an unreadable manifest.
    pub installed_answer: Mutex<Option<Value>>,
    /// Holds the verify job until released.
    pub verify_gate: Mutex<Option<Gate>>,
    /// Makes the verify job panic.
    pub verify_panics: AtomicBool,
    /// A content-aware verify job (95.3-22): the bytes the depot's manifest expects at each absolute path. `None`
    /// answers `verify_answer`; `Some` models `gamelib-depot`'s SHA-1 reconcile at the level the op cares about:
    /// every path is read, a mismatch is rewritten with the expected bytes (what the install-mode job re-fetches)
    /// and `repaired` is whether anything mismatched.
    pub verify_model: Mutex<Option<Vec<PathBytes>>>,
    /// What the model read at each path at job time (an unreadable path reads as empty), in call order.
    pub verify_saw: Mutex<Vec<PathBytes>>,
    /// The free bytes the disk read answers; `None` is an unreadable volume.
    pub disk_free: Mutex<Option<f64>>,
    /// The cached update state the library answers.
    pub state: Mutex<Option<Value>>,
    /// Every `update_invalidate` call.
    pub invalidates: Mutex<Vec<String>>,
    /// Makes `update_invalidate` fail.
    pub invalidate_fails: AtomicBool,
    /// The clock, in ms.
    pub now_ms: AtomicU64,
    /// Cancels the app's tracked ops once, just after the named call answered.
    pub cancel_after: Mutex<Option<&'static str>>,
    /// Holds the job until released.
    pub job_gate: Mutex<Option<Gate>>,
    /// Every `safety_check_removal` request, in order (the sweep, 96.3-12).
    pub safety_calls: Mutex<Vec<Value>>,
}

impl MFake {
    pub fn new() -> Arc<MFake> {
        Arc::new(MFake {
            observes: Mutex::new(Vec::new()),
            observe_fails: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
            context_answer: Mutex::new(None),
            estimate_answer: Mutex::new(json!({
                "targetBuild": "200", "downloadBytes": 10, "peakBytes": 1000,
                "oldManifestAvailable": true, "computedAt": 0
            })),
            job_answer: Mutex::new(json!({
                "status": "done",
                "delta": {
                    "mode": "chunk", "changedFiles": [], "removedFiles": [],
                    "reusedBytes": 0, "cdnBytes": 0, "peakBytes": 0, "committed": true
                }
            })),
            verify_answer: Mutex::new(json!({ "status": "done", "repaired": false })),
            installed_answer: Mutex::new(Some(MFake::good_installed())),
            verify_gate: Mutex::new(None),
            verify_panics: AtomicBool::new(false),
            verify_model: Mutex::new(None),
            verify_saw: Mutex::new(Vec::new()),
            disk_free: Mutex::new(Some(1.0e12)),
            state: Mutex::new(None),
            invalidates: Mutex::new(Vec::new()),
            invalidate_fails: AtomicBool::new(false),
            now_ms: AtomicU64::new(0),
            cancel_after: Mutex::new(None),
            job_gate: Mutex::new(None),
            safety_calls: Mutex::new(Vec::new()),
        })
    }

    /// A maintenance context over this recorder.
    pub fn ctx(self: &Arc<Self>) -> MaintenanceCtx {
        MaintenanceCtx {
            depot: self.clone(),
            library: self.clone(),
            copies: self.clone(),
            clock: Arc::new(FakeClock(self.clone())),
            safety: self.clone(),
        }
    }

    pub fn observe_count(&self) -> usize {
        locked(&self.observes).len()
    }

    /// The name of every depot call, in order.
    pub fn call_names(&self) -> Vec<&'static str> {
        locked(&self.calls).iter().map(|(name, _)| *name).collect()
    }

    /// The argument of the first call named `name`.
    pub fn call_arg(&self, name: &str) -> Option<Value> {
        locked(&self.calls)
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, arg)| arg.clone())
    }

    pub fn invalidate_count(&self) -> usize {
        locked(&self.invalidates).len()
    }

    /// A good update context for `app`: its per-game bottle, two installed depots.
    pub fn good_context(app: &str) -> Value {
        json!({
            "bridgeBottleName": format!("GameLibSteamBridge-{app}"),
            "steamappsDir": "/gamelib-steambridge-test-home/steamapps",
            "installdir": "Game",
            "branch": "public",
            "oldGidByDepot": [["1001", "11"], ["1002", "22"]]
        })
    }

    /// A good installed-depots read: a build and two depots.
    pub fn good_installed() -> Value {
        json!({
            "buildid": "321",
            "installedDepots": [
                { "depotId": "1001", "manifest": "11", "size": "0" },
                { "depotId": "1002", "manifest": "22", "size": "0" }
            ]
        })
    }

    /// Records the call, then cancels the app's tracked ops when a test armed it for this call.
    fn after(&self, name: &'static str, app: &str) {
        let mut armed = locked(&self.cancel_after);
        if *armed == Some(name) {
            *armed = None;
            drop(armed);
            cancel_tracked_app(app);
        }
    }
}

struct FakeClock(Arc<MFake>);

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms.load(Ordering::SeqCst)
    }
}

impl MaintenanceDepot for MFake {
    fn update_context(&self, app_id: &str) -> Value {
        locked(&self.calls).push((CALL_CONTEXT, json!({ "appId": app_id })));
        let answer = locked(&self.context_answer)
            .clone()
            .unwrap_or_else(|| MFake::good_context(app_id));
        self.after(CALL_CONTEXT, app_id);
        answer
    }
    fn estimate(&self, args: Value, _: &CancelToken) -> Value {
        let app = args["appId"].as_str().unwrap_or_default().to_string();
        locked(&self.calls).push((CALL_ESTIMATE, args));
        let answer = locked(&self.estimate_answer).clone();
        self.after(CALL_ESTIMATE, &app);
        answer
    }
    fn download_depots(&self, args: Value, _: &CancelToken) -> Value {
        let app = args["appId"].as_str().unwrap_or_default().to_string();
        locked(&self.calls).push((CALL_JOB, args));
        if let Some(gate) = locked(&self.job_gate).take() {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        let answer = locked(&self.job_answer).clone();
        self.after(CALL_JOB, &app);
        answer
    }
    fn verify(&self, args: Value, _: &CancelToken) -> Value {
        let app = args["appId"].as_str().unwrap_or_default().to_string();
        locked(&self.calls).push((CALL_VERIFY, args));
        if self.verify_panics.load(Ordering::SeqCst) {
            panic!("the verify job panics");
        }
        if let Some(gate) = locked(&self.verify_gate).take() {
            let _ = gate.entered.send(());
            let _ = gate.release.recv();
        }
        let answer = match locked(&self.verify_model).clone() {
            Some(expected) => {
                let mut mismatch = false;
                for (path, bytes) in &expected {
                    let read = std::fs::read(path).ok();
                    locked(&self.verify_saw).push((path.clone(), read.clone().unwrap_or_default()));
                    if read.as_deref() != Some(bytes.as_slice()) {
                        mismatch = true;
                        let _ = std::fs::write(path, bytes);
                    }
                }
                json!({ "status": "done", "repaired": mismatch })
            }
            None => locked(&self.verify_answer).clone(),
        };
        self.after(CALL_VERIFY, &app);
        answer
    }
    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value> {
        locked(&self.calls).push((
            CALL_INSTALLED,
            json!({ "steamappsDir": steamapps_dir, "appId": app_id }),
        ));
        locked(&self.installed_answer).clone()
    }
    fn disk_free_bytes(&self, path: &str) -> Option<f64> {
        locked(&self.calls).push((CALL_DISK, json!({ "path": path })));
        let answer = *locked(&self.disk_free);
        // The disk read does not name an app; the test arms a cancel for the one app it runs.
        self.after_any(CALL_DISK);
        answer
    }
    fn default_steam_path(&self) -> String {
        "/gamelib-steambridge-test-home/steam".to_string()
    }
}

impl MFake {
    /// [`MFake::after`] for a call that carries no app id: the app is the one the previous call named.
    fn after_any(&self, name: &'static str) {
        let app = locked(&self.calls)
            .iter()
            .rev()
            .find_map(|(_, arg)| arg["appId"].as_str().map(str::to_string));
        if let Some(app) = app {
            self.after(name, &app);
        }
    }
}

/// The guard answers `yes` for every target of a request, and records it.
impl SafetyOps for MFake {
    fn op(&self, _: &str, args: Value) -> Result<Value, String> {
        let items: Vec<Value> = args["targets"]
            .as_array()
            .map(|targets| {
                targets
                    .iter()
                    .map(|t| {
                        json!({
                            "id": t["id"], "verdict": "yes", "reason": "ok",
                            "isLink": false, "absent": false
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        locked(&self.safety_calls).push(args);
        Ok(json!({ "overall": "yes", "items": items }))
    }
}

impl MaintenanceLibrary for MFake {
    fn update_state(&self, _: &str) -> Option<Value> {
        locked(&self.state).clone()
    }
    fn update_invalidate(&self, app_id: &str) -> Result<(), String> {
        locked(&self.invalidates).push(app_id.to_string());
        if self.invalidate_fails.load(Ordering::SeqCst) {
            Err("scripted".to_string())
        } else {
            Ok(())
        }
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

/// Places each `{{name}}` of `template` with its param's text, as the unescaped catalogue does.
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

impl Copies for MFake {
    fn t(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
    fn t_unescaped(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
}
