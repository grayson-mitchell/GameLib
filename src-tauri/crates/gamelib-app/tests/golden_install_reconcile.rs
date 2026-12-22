//! Replays every `golden/install_reconcile` case against `gamelib_app::install_reconcile` (98.2-17).
//!
//! The goldens are recorded from the real TypeScript `refreshInstallState` by
//! `src/backend/testUtils/installReconcileOracle`. Each case holds the scripted answers, the calls the pass made (the
//! pass-wide ones, then each app's own) and the lines it logged.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::install_reconcile::{refresh_install_state, InstallReconcilePort, Level, Line};
use serde_json::{json, Map, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting
/// goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 12;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/install_reconcile")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Answers each call from the case's script and records it.
struct Scripted<'a> {
    case: &'a Value,
    calls: RefCell<Vec<Value>>,
    app_calls: RefCell<BTreeMap<String, Vec<Value>>>,
    logs: RefCell<Vec<Value>>,
}

impl Scripted<'_> {
    fn apps(&self) -> &[Value] {
        self.case["flipped"].as_array().unwrap()
    }

    fn app(&self, app_id: &str) -> &Value {
        self.apps()
            .iter()
            .find(|app| app["appId"] == app_id)
            .unwrap_or_else(|| panic!("no scripted app {app_id}"))
    }

    fn app_call(&self, app_id: &str, call: Value) {
        self.app_calls
            .borrow_mut()
            .entry(app_id.to_string())
            .or_default()
            .push(call);
    }

    /// The scripted answer of one app's call: its reply, or its fixed error.
    fn answer(&self, app_id: &str, step: &str) -> Result<Value, String> {
        let scripted = &self.app(app_id)[step];
        assert!(!scripted.is_null(), "unscripted {step} for {app_id}");
        match scripted.get("error") {
            Some(error) => Err(error.as_str().unwrap().to_string()),
            None => Ok(scripted["reply"].clone()),
        }
    }

    fn scripted_error(&self, key: &str) -> Option<String> {
        let error = self.case.get(key)?;
        Some(error["error"].as_str().unwrap().to_string())
    }
}

impl InstallReconcilePort for Scripted<'_> {
    fn reconcile(&self) -> Result<Vec<String>, String> {
        self.calls
            .borrow_mut()
            .push(json!(["steamlib_reconcile", { "mode": "focus" }]));
        match self.scripted_error("reconcile") {
            Some(error) => Err(error),
            None => Ok(self
                .apps()
                .iter()
                .map(|app| app["appId"].as_str().unwrap().to_string())
                .collect()),
        }
    }

    fn install_polls(&self) -> Result<Vec<String>, String> {
        self.calls.borrow_mut().push(json!(["steampoll_status"]));
        match self.scripted_error("status") {
            Some(error) => Err(error),
            None => Ok(self
                .apps()
                .iter()
                .filter(|app| app["polling"] == true)
                .map(|app| app["appId"].as_str().unwrap().to_string())
                .collect()),
        }
    }

    fn install_path(&self, app_id: &str) -> Option<String> {
        self.app(app_id)["installPath"].as_str().map(str::to_string)
    }

    fn mac_arch_needed(&self, app_id: &str) -> Result<bool, String> {
        self.app_call(
            app_id,
            json!(["steamlib_mac_arch", { "appId": app_id, "op": "check", "source": "native" }]),
        );
        self.answer(app_id, "check")
            .map(|reply| reply["needed"].as_bool().unwrap())
    }

    fn mac_arch_verdict(&self, install_path: &str) -> Result<Option<String>, String> {
        let app_id = self
            .apps()
            .iter()
            .find(|app| app["installPath"] == install_path)
            .and_then(|app| app["appId"].as_str())
            .expect("a probe of a scripted path")
            .to_string();
        self.app_call(
            &app_id,
            json!(["steampoll_mac_arch_verdict", { "installPath": install_path }]),
        );
        self.answer(&app_id, "verdict")
            .map(|reply| reply.as_str().map(str::to_string))
    }

    fn apply_verdict(&self, app_id: &str, verdict: &str) -> Result<(), String> {
        self.app_call(
            app_id,
            json!(["steamlib_mac_arch", { "appId": app_id, "op": "verdict", "verdict": verdict }]),
        );
        self.answer(app_id, "apply").map(|_| ())
    }

    fn stopping(&self) -> bool {
        false
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            Level::Info => "info",
            Level::Warning => "warning",
        };
        let mut logged = Map::new();
        logged.insert("level".into(), json!(level));
        logged.insert("message".into(), json!(line.message));
        if let Some(error) = &line.error {
            logged.insert("error".into(), json!(error));
        }
        self.logs.borrow_mut().push(Value::Object(logged));
    }
}

#[test]
fn golden_install_reconcile_replays_every_case() {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "MANIFEST.json" && name.ends_with(".json"))
        .collect();
    names.sort();
    assert!(
        names.len() >= CASE_FLOOR,
        "{} golden cases, below the floor {CASE_FLOOR}",
        names.len()
    );
    assert_eq!(manifest["count"], names.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);

    for name in names {
        let golden = read_json(&dir.join(&name));
        assert_eq!(golden["kind"], "focus", "{name}");
        let port = Scripted {
            case: &golden,
            calls: RefCell::new(Vec::new()),
            app_calls: RefCell::new(BTreeMap::new()),
            logs: RefCell::new(Vec::new()),
        };

        refresh_install_state(golden["platform"] == "darwin", &port);

        assert_eq!(json!(*port.calls.borrow()), golden["calls"], "{name}");
        assert_eq!(
            json!(*port.app_calls.borrow()),
            golden["appCalls"],
            "{name}"
        );
        assert_eq!(json!(*port.logs.borrow()), golden["logs"], "{name}");
    }
}
