//! Replays the `golden/clear_cache` cases against `gamelib_app::clear_cache` (98.2-23).
//!
//! The goldens were recorded from the real TypeScript `clearCache` listener
//! (`src/backend/testUtils/clearCacheOracle/`). A case holds the listener's arguments, whether the app was online and
//! which requests reject (`input`), every observable call in order (`effects`) and every warning, sorted (`logs`). The
//! port here records the same calls, so both lists must be equal. The dialog's texts are the `[key, default]` pair.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gamelib_app::clear_cache::{
    cleanup_failed, clear_cache, ClearCachePorts, Deferred, Line, Text, DIALOG,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens
/// (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 16;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/clear_cache")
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
struct Recording {
    input: Value,
    effects: Mutex<Vec<Value>>,
    logs: Mutex<Vec<Value>>,
    /// The work waiting for the connection, when the case starts offline.
    waiting: Mutex<Option<Deferred>>,
}

impl Recording {
    fn push_effect(&self, effect: Value) {
        self.effects.lock().unwrap().push(effect);
    }

    /// The request's recorded answer: the error the fake transport rejected with, when the case names `word`.
    fn answer(&self, word: &str, channel: &str) -> Result<(), String> {
        let rejected = self.input["rejects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry.as_str() == Some(word));
        match rejected {
            true => Err(format!("{channel} failed")),
            false => Ok(()),
        }
    }
}

fn text(text: Text) -> Value {
    json!([text.key, text.default])
}

impl ClearCachePorts for Recording {
    fn clear_wiki(&self) -> Result<(), String> {
        self.push_effect(json!({ "clear": "wiki", "args": [{}] }));
        self.answer("wiki", "info_wiki_cache_clear")
    }

    fn clear_gog(&self, keep_installed: bool) -> Result<(), String> {
        self.push_effect(json!({ "clear": "gog", "args": [{ "keepInstalled": keep_installed }] }));
        self.answer("gog", "gog_clear_cache")
    }

    fn clear_epic(&self) -> Result<(), String> {
        self.push_effect(json!({ "clear": "epic", "args": ["all"] }));
        self.answer("epic", "legendary_clear_cache")
    }

    fn clear_amazon(&self, keep_installed: bool) -> Result<(), String> {
        assert!(!keep_installed, "a Clear Cache keeps no installed entry");
        self.push_effect(json!({ "clear": "amazon-install-info" }));
        self.push_effect(json!({ "clear": "amazon-library" }));
        Ok(())
    }

    fn start_cleanup(&self) {
        self.push_effect(json!({ "cleanup": true }));
        if let Err(error) = self.answer("cleanup", "legendary_cleanup") {
            self.log(&cleanup_failed(error));
        }
    }

    fn wait_online(&self, work: Deferred) {
        self.push_effect(json!({ "waitOnline": true }));
        if self.input["online"] == json!(true) {
            work();
        } else {
            *self.waiting.lock().unwrap() = Some(work);
        }
    }

    fn push(&self, channel: &'static str) {
        self.push_effect(json!({ "push": channel, "args": [] }));
    }

    fn show_dialog(&self) {
        self.push_effect(json!({ "showDialog": [
            text(DIALOG.title),
            text(DIALOG.message),
            DIALOG.kind,
            [{ "text": text(DIALOG.button) }],
        ] }));
    }

    fn log(&self, line: &Line) {
        self.logs
            .lock()
            .unwrap()
            .push(json!({ "message": line.message, "error": line.error }));
    }
}

fn replay(golden: &Value) -> (Vec<Value>, Vec<Value>) {
    let input = golden["input"].clone();
    let args = input["args"].as_array().unwrap();
    // The listener read its first argument for truth and its second for being `true`.
    let show_dialog = args.first().and_then(Value::as_bool) == Some(true);
    let from_version_change = args.get(1).and_then(Value::as_bool) == Some(true);
    let ports = Arc::new(Recording {
        input,
        effects: Mutex::new(Vec::new()),
        logs: Mutex::new(Vec::new()),
        waiting: Mutex::new(None),
    });

    clear_cache(&ports, show_dialog, from_version_change);

    let waiting = ports.waiting.lock().unwrap().take();
    if let Some(work) = waiting {
        ports.push_effect(json!({ "online": true }));
        work();
    }
    let effects = ports.effects.lock().unwrap().clone();
    let mut logs = ports.logs.lock().unwrap().clone();
    logs.sort_by(|a, b| a["message"].as_str().cmp(&b["message"].as_str()));
    (effects, logs)
}

#[test]
fn golden_clear_cache_replays_every_case() {
    let cases = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert!(
        cases.len() >= CASE_FLOOR,
        "below the floor: {}",
        cases.len()
    );
    assert_eq!(manifest["count"].as_u64().unwrap() as usize, cases.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);

    for (name, golden) in &cases {
        let (effects, logs) = replay(golden);
        assert_eq!(Value::Array(effects), golden["effects"], "{name}: effects");
        assert_eq!(Value::Array(logs), golden["logs"], "{name}: logs");
    }
}

/// A store that panics or fails to clear must not stop the others, the refresh push or the dialog. The Amazon clear has
/// no golden: the TypeScript's could not fail, the Rust one can.
#[test]
fn golden_clear_cache_an_amazon_failure_is_logged_and_the_rest_goes_on() {
    struct AmazonFails(Recording);

    impl ClearCachePorts for AmazonFails {
        fn clear_wiki(&self) -> Result<(), String> {
            self.0.clear_wiki()
        }
        fn clear_gog(&self, keep_installed: bool) -> Result<(), String> {
            self.0.clear_gog(keep_installed)
        }
        fn clear_epic(&self) -> Result<(), String> {
            self.0.clear_epic()
        }
        fn clear_amazon(&self, _keep_installed: bool) -> Result<(), String> {
            Err("amazon:not-written".to_string())
        }
        fn start_cleanup(&self) {
            self.0.start_cleanup();
        }
        fn wait_online(&self, work: Deferred) {
            self.0.wait_online(work);
        }
        fn push(&self, channel: &'static str) {
            self.0.push(channel);
        }
        fn show_dialog(&self) {
            self.0.show_dialog();
        }
        fn log(&self, line: &Line) {
            self.0.log(line);
        }
    }

    let ports = Arc::new(AmazonFails(Recording {
        input: json!({ "online": true, "rejects": [] }),
        effects: Mutex::new(Vec::new()),
        logs: Mutex::new(Vec::new()),
        waiting: Mutex::new(None),
    }));

    clear_cache(&ports, true, false);

    let effects = ports.0.effects.lock().unwrap().clone();
    assert!(effects.iter().any(|e| e["push"] == "refreshLibrary"));
    assert!(effects.iter().any(|e| !e["showDialog"].is_null()));
    assert_eq!(
        *ports.0.logs.lock().unwrap(),
        vec![
            json!({ "message": "Could not clear the Amazon caches:", "error": "amazon:not-written" })
        ]
    );
}
