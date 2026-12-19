//! Replays the `golden/refresh` cases against `gamelib_app::refresh` (98.2-15).
//!
//! The goldens were recorded from the real TypeScript `refreshLibrary` handler
//! (`src/backend/testUtils/refreshOracle/`). A case holds the handler's arguments and which calls reject (`input`),
//! every observable call in order (`effects`) and whether the call rejected (`answer`). The port here records the same
//! calls, so the two lists must be equal.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use gamelib_app::refresh::{refresh, Level, Line, RefreshPorts};
use gamelib_app::uninstall::Runner;
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens
/// (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 33;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/refresh")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every case of the family: its name and its golden, sorted by name.
fn goldens() -> Vec<(String, Value)> {
    let mut names: Vec<String> = fs::read_dir(family_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "MANIFEST.json")
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let golden = read_json(&family_dir().join(format!("{name}.json")));
            (name, golden)
        })
        .collect()
}

/// Records each call in the golden's own shape, and rejects the ones the case names.
struct Recording<'a> {
    input: &'a Value,
    effects: RefCell<Vec<Value>>,
}

impl Recording<'_> {
    fn push(&self, effect: Value) {
        self.effects.borrow_mut().push(effect);
    }

    fn rejects(&self, runner: Runner) -> bool {
        self.input["rejects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|word| word.as_str() == Some(runner.as_str()))
    }
}

/// The TypeScript `LogPrefix` words the goldens hold.
fn prefix(store: Option<Runner>) -> &'static str {
    match store {
        None => "Backend",
        Some(Runner::Legendary) => "Legendary",
        Some(Runner::Gog) => "Gog",
        Some(Runner::Nile) => "Nile",
        Some(Runner::Sideload) => "Sideload",
        Some(Runner::Steam) => "Steam",
    }
}

impl RefreshPorts for Recording<'_> {
    fn note_trigger(&self, runner: Option<&str>, origin: Option<&str>) {
        self.push(json!({
            "rust": "steamsvc_note_refresh_trigger",
            "args": [{ "runner": runner, "origin": origin }],
        }));
    }

    fn refresh(&self, runner: Runner) -> Result<(), String> {
        self.push(json!({ "refresh": runner.as_str() }));
        if self.rejects(runner) {
            Err(format!("{} refresh failed", runner.as_str()))
        } else {
            Ok(())
        }
    }

    fn refresh_together(&self, runners: &[Runner]) -> Vec<Result<(), String>> {
        runners.iter().map(|runner| self.refresh(*runner)).collect()
    }

    fn recompute_humble(&self) -> Result<(), String> {
        self.push(json!({ "rust": "humble_recompute_ownership", "args": [] }));
        if self.input["humbleRejects"] == true {
            Err("humble_recompute_ownership failed".to_string())
        } else {
            Ok(())
        }
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            Level::Info => "info",
            Level::Warning => "warning",
        };
        let mut effect = json!({
            "log": level,
            "prefix": prefix(line.store),
            "message": line.message,
        });
        if let Some(error) = &line.error {
            effect["error"] = json!(error);
        }
        self.push(effect);
    }
}

#[test]
fn refresh_goldens_replay() {
    let goldens = goldens();
    assert!(
        goldens.len() >= CASE_FLOOR,
        "{} refresh goldens, below the floor of {CASE_FLOOR}",
        goldens.len()
    );
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert_eq!(manifest["count"], json!(goldens.len()));
    assert!(manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64);

    let mut failures = Vec::new();
    for (name, golden) in &goldens {
        let input = &golden["input"];
        let ports = Recording {
            input,
            effects: RefCell::default(),
        };
        let answer = match refresh(
            input["args"][0].as_str(),
            input["args"][1].as_str(),
            &ports,
        ) {
            Ok(()) => json!({ "resolved": true }),
            Err(error) => json!({ "rejected": error }),
        };
        let effects = Value::Array(ports.effects.into_inner());
        if effects != golden["effects"] {
            failures.push(format!(
                "{name}: effects {effects} != {}",
                golden["effects"]
            ));
        }
        if answer != golden["answer"] {
            failures.push(format!("{name}: answer {answer} != {}", golden["answer"]));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
