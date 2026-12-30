//! Replays the `golden/check_updates` cases against `gamelib_app::updates` (98.2-21).
//!
//! The goldens were recorded from the real TypeScript `checkGameUpdates` handler, Steam list methods and `autoUpdate`
//! (`src/backend/testUtils/updatesOracle/`). A case holds what every read answers (`input`), every log line and every
//! enqueued element in order (`effects`) and the handler's answer (`answer`). The port here answers the same reads, so
//! the lines and the games queued must be equal. The port is handed a game, not a queue element, so an enqueue is
//! compared by the game it names and that game's entry; the shell's replay (`updates_native.rs`) compares the whole
//! element.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::uninstall::Runner;
use gamelib_app::updates::{
    check_updates, installed_version, Level, Line, Scope, StoreUpdate, UpdatePorts,
};
use serde_json::{json, Value};

/// The named departures from the TypeScript: for each case they name, the effects expected instead.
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

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens
/// (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 23;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/check_updates")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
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

fn answered(recorded: &Value) -> Result<Value, String> {
    match recorded.get("error").and_then(Value::as_str) {
        Some(error) => Err(error.to_string()),
        None => Ok(recorded.clone()),
    }
}

/// Answers each read from the golden's input and records the effects in the golden's own shape.
struct Replay<'a> {
    input: &'a Value,
    effects: RefCell<Vec<Value>>,
    /// The attempts the check recorded: the app and its target build.
    attempts: RefCell<Vec<(String, Option<String>)>>,
    /// The Epic, GOG and Amazon updates the check noted: the runner and the app.
    noted: RefCell<Vec<(String, String)>>,
}

impl Replay<'_> {
    fn game(&self, runner: Runner, app_id: &str) -> &Value {
        &self.input["games"][format!("{}/{app_id}", runner.as_str())]
    }
}

/// The TypeScript `LogPrefix` words the goldens hold.
fn prefix(scope: Scope) -> &'static str {
    match scope {
        Scope::General => "General",
        Scope::Backend => "Backend",
        Scope::Store(Runner::Legendary) => "Legendary",
        Scope::Store(Runner::Gog) => "Gog",
        Scope::Store(Runner::Nile) => "Nile",
        Scope::Store(Runner::Sideload) => "Sideload",
        Scope::Store(Runner::Steam) => "Steam",
    }
}

impl UpdatePorts for Replay<'_> {
    fn auto_update_games(&self) -> bool {
        self.input["autoUpdateGames"] == true
    }

    fn list_updateable(&self, runner: Runner) -> Result<Value, String> {
        answered(&self.input["lists"][runner.as_str()])
    }

    fn detect_steam_updates(&self) -> Result<Value, String> {
        answered(&self.input["steam"])
    }

    fn auto_update_attempted(&self, app_id: &str, target_build: Option<&str>) -> bool {
        match self.input["attempted"][app_id].as_str() {
            Some("*") => true,
            Some(build) => Some(build) == target_build,
            None => false,
        }
    }

    fn ignores_updates(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        Ok(self.game(runner, app_id)["ignoreGameUpdates"] == true)
    }

    fn game_info(&self, runner: Runner, app_id: &str) -> Result<Value, String> {
        Ok(self.game(runner, app_id)["info"].clone())
    }

    fn is_available(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        Ok(self.game(runner, app_id)["available"] == true)
    }

    fn is_queued(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        if let Some(error) = self.input["queueError"].as_str() {
            return Err(format!("Error: {error}"));
        }
        Ok(self.input["queued"]
            .as_array()
            .unwrap()
            .iter()
            .any(|held| held["appName"] == app_id && held["runner"] == runner.as_str()))
    }

    fn enqueue(&self, app_id: &str, game_info: &Value) -> Result<(), String> {
        self.effects
            .borrow_mut()
            .push(json!({ "enqueue": { "appName": app_id, "gameInfo": game_info } }));
        match self.input["enqueueErrors"][app_id].as_str() {
            Some(error) => Err(format!("Error: {error}")),
            None => Ok(()),
        }
    }

    fn note_auto_update_attempt(&self, app_id: &str, target_build: Option<&str>) {
        self.attempts
            .borrow_mut()
            .push((app_id.to_string(), target_build.map(str::to_string)));
    }

    fn store_update_tried(&self, _update: &StoreUpdate) -> bool {
        false
    }

    fn note_store_update(&self, update: &StoreUpdate) {
        let runner = update.runner.as_str().to_string();
        self.noted
            .borrow_mut()
            .push((runner, update.app_id.to_string()));
    }

    fn stopped(&self) -> bool {
        false
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            Level::Info => "info",
            Level::Warning => "warning",
        };
        let mut effect = json!({
            "log": level,
            "prefix": prefix(line.scope),
            "message": line.message,
        });
        if let Some(error) = &line.error {
            effect["error"] = json!(error);
        }
        self.effects.borrow_mut().push(effect);
    }
}

/// The recorded effects as the port sees them: an element becomes the game it queues and that game's entry.
fn expected(effects: &Value) -> Vec<Value> {
    effects
        .as_array()
        .unwrap()
        .iter()
        .map(|effect| match effect.get("enqueue") {
            Some(element) => json!({ "enqueue": {
                "appName": element["params"]["appName"],
                "gameInfo": element["params"]["gameInfo"],
            } }),
            None => effect.clone(),
        })
        .collect()
}

#[test]
fn check_updates_goldens_replay() {
    let goldens = goldens();
    assert!(
        goldens.len() >= CASE_FLOOR,
        "{} update goldens, below the floor of {CASE_FLOOR}",
        goldens.len()
    );
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert_eq!(manifest["count"], json!(goldens.len()));
    assert!(manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64);

    let mut deltas = deltas();
    let mut recorded = 0;
    let mut noted = 0;
    let mut failures = Vec::new();
    for (name, golden) in &goldens {
        let ports = Replay {
            input: &golden["input"],
            effects: RefCell::default(),
            attempts: RefCell::default(),
            noted: RefCell::default(),
        };
        let answer = json!(check_updates(&ports));
        let effects = ports.effects.into_inner();
        let delta = deltas.remove(name);
        let wanted = expected(match &delta {
            Some(delta) => &delta["effects"],
            None => &golden["effects"],
        });
        // Each recorded attempt is one the lines name, and there is none where no delta names one.
        let attempts = ports.attempts.into_inner();
        let lines: Vec<String> = attempts
            .iter()
            .map(|(app, build)| {
                format!(
                    "Steam: auto-update attempt recorded for appId {app} (build {}); not retried for this build this session",
                    build.as_deref().unwrap_or("*")
                )
            })
            .collect();
        let named: Vec<&str> = wanted
            .iter()
            .filter_map(|effect| effect["message"].as_str())
            .filter(|message| message.contains("attempt recorded"))
            .collect();
        if lines != named {
            failures.push(format!("{name}: attempts {lines:?} != {named:?}"));
        }
        recorded += attempts.len();
        // The noted store updates are the games of the other stores whose enqueue succeeded.
        let queued: Vec<(String, String)> = wanted
            .iter()
            .filter_map(|effect| effect.get("enqueue"))
            .filter_map(|element| {
                let runner = element["gameInfo"]["runner"].as_str()?;
                let app = element["appName"].as_str()?;
                let refused = golden["input"]["enqueueErrors"][app].is_string();
                (runner != "steam" && !refused).then(|| (runner.to_string(), app.to_string()))
            })
            .collect();
        let store_updates = ports.noted.into_inner();
        if store_updates != queued {
            failures.push(format!("{name}: noted {store_updates:?} != {queued:?}"));
        }
        noted += store_updates.len();
        if effects != wanted {
            failures.push(format!(
                "{name}: effects {} != {}",
                json!(effects),
                json!(wanted)
            ));
        }
        if answer != golden["answer"] {
            failures.push(format!("{name}: answer {answer} != {}", golden["answer"]));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let unused: Vec<&String> = deltas.keys().collect();
    assert!(
        unused.is_empty(),
        "deltas with no replayed case: {unused:?}"
    );
    assert!(recorded >= 1, "no case recorded an attempt");
    assert!(noted >= 1, "no case noted a store update");
}

/// A store whose list is not a list of app names is that store's failure, and a game whose reads fail is that game's: the
/// others are still checked and queued. Neither has a TypeScript golden (the TypeScript left a game's failure unhandled).
struct Broken {
    effects: RefCell<Vec<String>>,
    stopped: bool,
}

impl UpdatePorts for Broken {
    fn auto_update_games(&self) -> bool {
        true
    }

    fn list_updateable(&self, runner: Runner) -> Result<Value, String> {
        Ok(match runner {
            Runner::Gog => json!(["bad", "good"]),
            Runner::Legendary => json!(["ok", 7]),
            _ => json!([]),
        })
    }

    fn detect_steam_updates(&self) -> Result<Value, String> {
        // One malformed state is no states at all, as the TypeScript's narrowing did.
        Ok(json!([
            { "appId": "10", "kind": "bridge", "state": "stale", "installedBuild": "1", "branch": "public", "checkedAt": 1 },
            { "appId": "11" },
        ]))
    }

    fn auto_update_attempted(&self, _app_id: &str, _target_build: Option<&str>) -> bool {
        false
    }

    fn ignores_updates(&self, _runner: Runner, app_id: &str) -> Result<bool, String> {
        match app_id {
            "bad" => Err("settings unreadable".to_string()),
            _ => Ok(false),
        }
    }

    fn game_info(&self, _runner: Runner, app_id: &str) -> Result<Value, String> {
        Ok(json!({ "title": app_id }))
    }

    fn is_available(&self, _runner: Runner, _app_id: &str) -> Result<bool, String> {
        Ok(true)
    }

    fn is_queued(&self, _runner: Runner, _app_id: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn enqueue(&self, app_id: &str, _game_info: &Value) -> Result<(), String> {
        self.effects.borrow_mut().push(format!("enqueue {app_id}"));
        Ok(())
    }

    fn note_auto_update_attempt(&self, app_id: &str, _target_build: Option<&str>) {
        self.effects.borrow_mut().push(format!("attempt {app_id}"));
    }

    fn store_update_tried(&self, _update: &StoreUpdate) -> bool {
        false
    }

    fn note_store_update(&self, _update: &StoreUpdate) {}

    fn stopped(&self) -> bool {
        self.stopped
    }

    fn log(&self, line: &Line) {
        if line.level == Level::Warning {
            self.effects
                .borrow_mut()
                .push(format!("warn {}", line.message));
        }
    }
}

#[test]
fn a_malformed_list_or_an_unreadable_game_leaves_the_rest_checked() {
    let ports = Broken {
        effects: RefCell::default(),
        stopped: false,
    };
    assert_eq!(check_updates(&ports), vec!["bad", "good"]);
    assert_eq!(
        ports.effects.into_inner(),
        vec![
            "warn listUpdateableGames not implemented on Sideload Library Manager",
            "warn Auto-update could not queue bad: settings unreadable",
            "enqueue good",
            "warn checkGameUpdates: legendary failed to list updateable games:",
        ]
    );
}

#[test]
fn a_check_that_must_stop_starts_nothing() {
    let ports = Broken {
        effects: RefCell::default(),
        stopped: true,
    };
    assert_eq!(check_updates(&ports), Vec::<String>::new());
    assert_eq!(ports.effects.into_inner(), Vec::<String>::new());
}

/// One GOG list reply, and nothing from the other stores. The port calls an update tried when its target is `old`.
struct Listing {
    reply: Value,
    effects: RefCell<Vec<String>>,
}

impl UpdatePorts for Listing {
    fn auto_update_games(&self) -> bool {
        true
    }

    fn list_updateable(&self, runner: Runner) -> Result<Value, String> {
        Ok(match runner {
            Runner::Gog => self.reply.clone(),
            _ => json!([]),
        })
    }

    fn detect_steam_updates(&self) -> Result<Value, String> {
        Ok(json!([]))
    }

    fn auto_update_attempted(&self, _app_id: &str, _target_build: Option<&str>) -> bool {
        false
    }

    fn ignores_updates(&self, _runner: Runner, _app_id: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn game_info(&self, _runner: Runner, app_id: &str) -> Result<Value, String> {
        Ok(json!({ "title": app_id, "install": { "version": "1" } }))
    }

    fn is_available(&self, _runner: Runner, _app_id: &str) -> Result<bool, String> {
        Ok(true)
    }

    fn is_queued(&self, _runner: Runner, _app_id: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn enqueue(&self, app_id: &str, _game_info: &Value) -> Result<(), String> {
        self.effects.borrow_mut().push(format!("enqueue {app_id}"));
        Ok(())
    }

    fn note_auto_update_attempt(&self, _app_id: &str, _target_build: Option<&str>) {}

    fn store_update_tried(&self, update: &StoreUpdate) -> bool {
        update.target == Some("old")
    }

    fn note_store_update(&self, update: &StoreUpdate) {
        self.effects.borrow_mut().push(format!(
            "note {}/{} at {:?} for {:?}",
            update.runner.as_str(),
            update.app_id,
            update.installed,
            update.target
        ));
    }

    fn stopped(&self) -> bool {
        false
    }

    fn log(&self, line: &Line) {
        if line.scope == Scope::Store(Runner::Gog) || line.scope == Scope::Backend {
            self.effects.borrow_mut().push(line.message.clone());
        }
    }
}

fn listing(reply: Value) -> (Vec<String>, Vec<String>) {
    let ports = Listing {
        reply,
        effects: RefCell::default(),
    };
    let answer = check_updates(&ports);
    (answer, ports.effects.into_inner())
}

#[test]
fn a_list_may_mix_names_and_targets_and_a_tried_game_is_still_answered() {
    let (answer, effects) = listing(json!([
        "plain",
        { "appName": "named", "target": "new" },
        { "appName": "nulled", "target": null },
        { "appName": "bare" },
        { "appName": "held", "target": "old" },
    ]));
    assert_eq!(answer, vec!["plain", "named", "nulled", "bare", "held"]);
    assert_eq!(
        effects,
        vec![
            "Auto-Updating plain",
            "enqueue plain",
            r#"note gog/plain at Some("1") for None"#,
            "Auto-Updating named",
            "enqueue named",
            r#"note gog/named at Some("1") for Some("new")"#,
            "Auto-Updating nulled",
            "enqueue nulled",
            r#"note gog/nulled at Some("1") for None"#,
            "Auto-Updating bare",
            "enqueue bare",
            r#"note gog/bare at Some("1") for None"#,
            "Skipping auto-update for held: version old already attempted this session",
        ]
    );
}

#[test]
fn a_wrong_list_entry_is_that_stores_failure() {
    for reply in [
        json!(["ok", 7]),
        json!(["ok", ["a"]]),
        json!([{ "target": "a" }]),
        json!([{ "appName": 7, "target": "a" }]),
        json!([{ "appName": "a", "target": 7 }]),
    ] {
        let (answer, effects) = listing(reply.clone());
        assert!(answer.is_empty(), "{reply}: {answer:?}");
        assert_eq!(
            effects,
            vec!["checkGameUpdates: gog failed to list updateable games:"],
            "{reply}"
        );
    }
}

#[test]
fn the_installed_version_is_the_etag_and_else_the_version_text() {
    let installed = |install: Value| {
        let info = json!({ "install": install });
        installed_version(&info).map(str::to_string)
    };
    assert_eq!(
        installed(json!({ "version": "1", "versionEtag": "\"a\"" })),
        Some("\"a\"".to_string())
    );
    assert_eq!(
        installed(json!({ "version": "1", "versionEtag": "" })),
        Some("1".to_string())
    );
    assert_eq!(installed(json!({ "version": "" })), None);
    assert_eq!(installed(json!({ "version": 1 })), None);
    assert_eq!(installed(json!({})), None);
    assert_eq!(installed_version(&json!({})), None);
}
