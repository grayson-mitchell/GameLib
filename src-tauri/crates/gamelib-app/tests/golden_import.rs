//! Replays the `golden/import` cases against `gamelib_app::import` (98.2-12).
//!
//! The goldens were recorded from the real TypeScript `importGame` handler over the real routers
//! (`src/backend/testUtils/importOracle/`). A case holds what the renderer sent (`input`), every call made in order
//! (`effects`), each with the reply it was given, and the channel's answer. The port here answers each call with the
//! recorded reply and fails on the first call that is not the next recorded one.
//!
//! Where the port deliberately departs from the TypeScript, `deltas.json` names the departure, its reason and the answer
//! (and, when they differ, the effects) each affected case has instead.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;

use gamelib_app::files::Flavour;
use gamelib_app::import::{
    import, DialogText, ImportPorts, ImportRequest, RunnerImport, Text, REJECTED_PATH,
};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use serde_json::{json, Map, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 47;

/// The fewest cases each runner replays, so no arm goes unheld by losing its own goldens.
const RUNNER_FLOORS: [(&str, usize); 5] = [
    ("legendary", 8),
    ("gog", 20),
    ("nile", 8),
    ("sideload", 3),
    ("steam", 2),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/import")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The named departures from the TypeScript: for each case they name, what is expected instead.
fn deltas() -> BTreeMap<String, Value> {
    let mut cases = BTreeMap::new();
    for (delta, body) in read_json(&family_dir().join("deltas.json"))
        .as_object()
        .unwrap()
    {
        assert!(
            !body["reason"].as_str().unwrap().is_empty(),
            "{delta}: a delta needs a reason"
        );
        for (case, expected) in body["cases"].as_object().unwrap() {
            let previous = cases.insert(case.clone(), expected.clone());
            assert!(previous.is_none(), "{case}: two deltas");
        }
    }
    cases
}

/// Every case of the family: its name and its golden, sorted by name.
fn goldens() -> Vec<(String, Value)> {
    let mut names: Vec<String> = fs::read_dir(family_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "MANIFEST.json" && name != "deltas.json")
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

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_string()
}

/// Answers the case's recorded facts, and each call with the reply recorded for it.
struct Scripted<'a> {
    name: &'a str,
    input: &'a Value,
    remaining: RefCell<VecDeque<Value>>,
}

impl<'a> Scripted<'a> {
    fn new(name: &'a str, input: &'a Value, effects: &Value) -> Self {
        Scripted {
            name,
            input,
            remaining: RefCell::new(effects.as_array().unwrap().iter().cloned().collect()),
        }
    }

    /// The next recorded effect, which this call must be; answers its recorded reply or rejection.
    fn next(&self, call: Value) -> Result<Value, String> {
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: an extra call {call}", self.name));
        let mut expected = effect.clone();
        let map = expected.as_object_mut().unwrap();
        map.remove("reply");
        map.remove("reject");
        assert_eq!(call, expected, "{}", self.name);
        match effect.get("reject") {
            Some(message) => Err(text(message)),
            None => Ok(effect["reply"].clone()),
        }
    }

    fn rust(&self, channel: &str, args: Value) -> Result<Value, String> {
        self.next(json!({ "rust": channel, "args": args }))
    }

    fn frontend(&self, channel: &str, args: Value) {
        self.next(json!({ "frontend": channel, "args": args }))
            .unwrap();
    }
}

impl ImportPorts for Scripted<'_> {
    fn flavour(&self) -> Flavour {
        // The goldens were recorded with posix paths.
        Flavour::Posix
    }

    fn title(&self) -> String {
        text(&self.input["title"])
    }

    fn epic_offline(&self) -> Result<bool, String> {
        self.rust("launch_epic_service_offline", json!([null]))
            .map(|reply| reply.as_bool().unwrap())
    }

    fn run_import(&self, call: &RunnerImport<'_>) -> Result<Value, String> {
        match call {
            RunnerImport::Legendary {
                app_name,
                folder_path,
                platform,
            } => self.rust(
                "legendary_import",
                json!([{ "appName": app_name, "folderPath": folder_path, "platform": platform }]),
            ),
            RunnerImport::Gog {
                app_name,
                folder_path,
            } => self.rust("gog_import", json!([app_name, folder_path])),
            RunnerImport::Nile {
                app_name,
                folder_path,
            } => self.rust("nile_import", json!([app_name, folder_path])),
        }
    }

    fn queue_info(&self) -> Result<Value, String> {
        self.next(json!({ "queue": "info" }))
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        self.next(json!({ "queue": "enqueue", "element": element }))
            .map(drop)
    }

    fn add_shortcuts(&self) {
        // The port reports its own failure; the recorded rejection changes nothing after it.
        drop(self.next(json!({ "shortcuts": self.input["appName"] })));
    }

    fn engine_settings(&self, request: &ImportRequest) -> Option<Map<String, Value>> {
        assert_eq!(
            (
                request.app_name.as_str(),
                request.engine_override.as_deref()
            ),
            (
                self.input["appName"].as_str().unwrap(),
                self.input["engineOverride"].as_str()
            ),
            "{}",
            self.name
        );
        self.input["engineSettings"].as_object().cloned()
    }

    fn write_settings(&self, config: &Map<String, Value>) -> Result<(), String> {
        let app_name = &self.input["appName"];
        self.rust(
            "settings_write_config",
            json!([{ "appName": app_name, "config": config }]),
        )
        .map(drop)
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.frontend("gameStatusUpdate", json!([update]));
    }

    fn show_dialog(&self, dialog: &DialogText, title_param: Option<&str>) {
        if let Some(title) = title_param {
            assert_eq!(
                title,
                self.input["title"].as_str().unwrap(),
                "{}",
                self.name
            );
        }
        self.frontend(
            "showDialog",
            json!([dialog.title.key, dialog.message.key, "ERROR", null, null]),
        );
    }

    fn notify(&self, title: &str, body: &Text) {
        self.next(json!({ "notify": { "title": title, "body": body.key } }))
            .unwrap();
    }

    fn warn(&self, line: &str) {
        // A log line carries fixed words only: no path.
        assert!(!line.contains('/'), "{}: {line}", self.name);
    }
}

fn request(input: &Value) -> ImportRequest {
    let optional = |key: &str| input[key].as_str().map(str::to_string);
    ImportRequest {
        app_name: text(&input["appName"]),
        runner: Runner::parse(input["runner"].as_str().unwrap()).unwrap(),
        path: text(&input["path"]),
        platform: text(&input["platform"]),
        wine_prefix: optional("winePrefix"),
        wine_version: input.get("wineVersion").cloned(),
        wine_crossover_bottle: optional("wineCrossoverBottle"),
        engine_override: optional("engineOverride"),
    }
}

/// Replays one case over `effects` and answers what the channel would have.
fn replay(name: &str, input: &Value, effects: &Value) -> Value {
    let ports = Scripted::new(name, input, effects);
    let answer = match import(&request(input), &ports) {
        Ok(imported) => imported.reply(),
        Err(error) => {
            // The path is never echoed back.
            assert!(
                error == REJECTED_PATH || error == "launch_epic_service_offline:failed",
                "{name}: {error}"
            );
            json!({ "rejected": true })
        }
    };
    let left = ports.remaining.borrow();
    assert!(left.is_empty(), "{name}: never made {left:?}");
    answer
}

#[test]
fn every_case_replays_with_its_named_deltas() {
    let deltas = deltas();
    let goldens = goldens();
    for (name, golden) in &goldens {
        let delta = deltas.get(name);
        let effects = delta
            .and_then(|delta| delta.get("effects"))
            .unwrap_or(&golden["effects"]);
        let expected = delta.map_or(&golden["answer"], |delta| &delta["answer"]);
        if let Some(delta) = delta {
            assert!(
                delta["answer"] != golden["answer"] || effects != &golden["effects"],
                "{name}: a delta that changes nothing"
            );
        }
        assert_eq!(&replay(name, &golden["input"], effects), expected, "{name}");
    }
    for case in deltas.keys() {
        assert!(
            goldens.iter().any(|(name, _)| name == case),
            "{case}: a delta for no golden"
        );
    }
}

#[test]
fn a_failed_or_aborted_run_is_never_answered_done() {
    // The deltas must cover every golden whose run failed, so none slips through as `done`.
    let deltas = deltas();
    for (name, golden) in goldens() {
        let failed = golden["effects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|effect| effect["notify"]["body"] == "notify.import.failed");
        let thrown = golden["answer"]["status"] == "error";
        if failed && !thrown {
            let status = &deltas[&name]["answer"]["status"];
            assert!(status == "error" || status == "abort", "{name}");
        }
    }
}

#[test]
fn the_family_is_at_or_above_its_floor() {
    let goldens = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert!(goldens.len() >= CASE_FLOOR, "{} cases", goldens.len());
    assert_eq!(manifest["count"].as_u64().unwrap() as usize, goldens.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);
    for (runner, floor) in RUNNER_FLOORS {
        let cases = goldens
            .iter()
            .filter(|(name, _)| name.starts_with(&format!("{runner}--")))
            .count();
        assert!(cases >= floor, "{runner}: {cases} cases");
    }
}
