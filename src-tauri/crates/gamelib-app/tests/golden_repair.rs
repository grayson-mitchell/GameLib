//! Replays the `golden/repair` cases against `gamelib_app::repair` (98.3-08).
//!
//! The goldens were recorded from the real TypeScript `dispatch.repair` and the routers' `repair`
//! (`src/backend/testUtils/repairOracle/`, deleted with that TypeScript). A case holds the facts the run read (`input`),
//! every call it made in order (`effects`) and how the invoke settled. The port here answers each call with the recorded
//! reply and fails on the first call that is not the next recorded one.
//!
//! Where the port departs from the TypeScript, `deltas.json` names the departure, its reason and its cases, and this file
//! derives what is expected instead from the recording. The named cases must be exactly the ones the departure's
//! condition picks.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;

use gamelib_app::repair::{
    repair, LineSource, ProgressUpdate, RepairLevel, RepairLine, RepairPorts, RepairRequest,
    SteamWait, Text,
};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use serde_json::{json, Value};

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 28;

/// The fewest cases each runner replays.
const RUNNER_FLOORS: [(&str, usize); 5] = [
    ("gog", 7),
    ("legendary", 4),
    ("nile", 4),
    ("sideload", 1),
    ("steam", 12),
];

const ERROR_ANSWER: &str = "a-store-answer-with-an-error-is-a-failure";
const FAILED_NOTICE: &str = "a-notification-that-fails-does-not-strand-the-tile";
const NO_EVIDENCE: &str = "a-store-answer-without-evidence-is-not-finished";
const SAME_WORDS: &str = "the-notification-says-what-the-app-says";
const ALWAYS_ANNOUNCED: &str = "every-ending-but-a-stop-is-announced";
const UNCONFIRMED_KEY: &str = "gamelib:gamepage.installTab.verifyResult.unconfirmed";
/// The failure key the TypeScript notified, retired since.
const RETIRED_KEY: &str = "notify.error.reparing";
const FAILED_KEY: &str = "gamelib:gamepage.installTab.failure.verify";
const BUSY_KEY: &str = "gamelib:gamepage.installTab.verifyResult.busy";
const OFFLINE_KEY: &str = "gamelib:gamepage.installTab.verifyResult.offline";
const STEAM_KEY: &str = "gamelib:gamepage.installTab.verifyResult.steam";
const HANDED_LINE: &str = "Verify handed to Steam";

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/repair")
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

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_string()
}

/// The recorded effects the port is held to. The Amazon router's abort registration is not one of them: the crate's
/// `repair` claims the app's abort id itself, which both `nile_stop` and a forwarded abort reach.
fn recorded(golden: &Value) -> Vec<Value> {
    golden["effects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|effect| {
            effect.get("abortRegistered").is_none() && effect.get("abortReleased").is_none()
        })
        .cloned()
        .collect()
}

/// The text of the error the case's store call answered.
fn answered_error(golden: &Value) -> Option<String> {
    golden["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|effect| effect["reply"]["error"].as_str())
        .map(str::to_string)
}

fn notify_throws(golden: &Value) -> bool {
    golden["input"]["notifyThrows"] == true
}

/// A store (not Steam) whose recording says finished without having answered an error: the answer holds no evidence
/// that the check ran to its end.
fn without_evidence(golden: &Value) -> bool {
    golden["input"]["runner"] != "steam"
        && answered_error(golden).is_none()
        && recorded(golden)
            .iter()
            .any(|effect| effect["notify"]["body"] == "notify.finished.reparing")
}

/// The recorded store call was refused because another task holds the game.
fn refused_as_busy(golden: &Value) -> bool {
    golden["effects"].as_array().unwrap().iter().any(|effect| {
        effect["reject"]
            .as_str()
            .is_some_and(|error| error.ends_with(":already-running"))
    })
}

/// The recording notified the retired failure key.
fn notified_the_retired_key(golden: &Value) -> bool {
    recorded(golden)
        .iter()
        .any(|effect| effect["notify"]["body"] == RETIRED_KEY)
}

/// The recording handed the verify to Steam.
fn handed_to_steam(golden: &Value) -> bool {
    recorded(golden)
        .iter()
        .any(|effect| effect["log"]["message"] == HANDED_LINE)
}

/// An ending the TypeScript did not notify, though the user did not stop it.
fn was_not_notified(golden: &Value) -> bool {
    golden["input"]["online"] == false || handed_to_steam(golden)
}

fn log_effect(level: &str, message: &str) -> Value {
    json!({ "log": { "level": level, "message": message } })
}

/// What the port is expected to do: the recording, or what the case's departure derives from it.
fn expected(golden: &Value) -> Vec<Value> {
    let mut effects = recorded(golden);
    if answered_error(golden).is_some() {
        effects.retain(|effect| effect["log"]["message"] != "Finished repairing");
        let notice = effects
            .iter_mut()
            .find(|effect| effect.get("notify").is_some())
            .expect("an error answer was notified as finished");
        assert_eq!(notice["notify"]["body"], "notify.finished.reparing");
        notice["notify"]["body"] = json!(FAILED_KEY);
    }
    if notified_the_retired_key(golden) {
        let body = if refused_as_busy(golden) {
            BUSY_KEY
        } else {
            FAILED_KEY
        };
        for effect in &mut effects {
            if effect["notify"]["body"] == RETIRED_KEY {
                effect["notify"]["body"] = json!(body);
            }
        }
    }
    if was_not_notified(golden) {
        // The notification comes before the recorded log line of the ending.
        let (at, body) = match effects
            .iter()
            .position(|effect| effect["log"]["message"] == HANDED_LINE)
        {
            Some(at) => (at, STEAM_KEY),
            None => (0, OFFLINE_KEY),
        };
        let title = &golden["input"]["title"];
        effects.insert(at, json!({ "notify": { "title": title, "body": body } }));
    }
    if notify_throws(golden) {
        // The recording stops at the notification that threw; the rest is what a delivered one is followed by.
        let failed = effects
            .iter()
            .find_map(|effect| effect["reject"].as_str())
            .map(str::to_string);
        effects.push(match failed {
            Some(error) => log_effect("error", &error),
            None => log_effect("info", "Finished repairing"),
        });
        let mut done = effects[0].clone();
        done["payload"]["status"] = json!("done");
        effects.push(done);
    }
    if without_evidence(golden) {
        for effect in &mut effects {
            if effect.get("notify").is_some() {
                effect["notify"]["body"] = json!(UNCONFIRMED_KEY);
            }
            if effect["log"]["message"] == "Finished repairing" {
                *effect = log_effect("warning", "Repair ended without saying how it went");
            }
        }
    }
    effects
}

/// The report the renderer is answered, read off what the port is expected to do.
fn expected_report(golden: &Value) -> Value {
    if golden["input"]["online"] == false {
        return json!({ "outcome": "offline" });
    }
    // A store that refused because another task holds the game: logged as an error, answered as busy.
    if refused_as_busy(golden) {
        return json!({ "outcome": "busy" });
    }
    let outcome = expected(golden)
        .iter()
        .find_map(|effect| {
            let body = effect["notify"]["body"].as_str();
            match (body, effect["log"]["message"].as_str()) {
                (Some("gamelib:steam.verify.clean"), _) => Some("clean"),
                (Some("gamelib:steam.verify.repaired"), _) => Some("repaired"),
                (Some("notify.finished.reparing"), _) => Some("finished"),
                (Some(FAILED_KEY), _) => Some("failed"),
                (Some(UNCONFIRMED_KEY), _) => Some("unconfirmed"),
                (_, Some(HANDED_LINE)) => Some("handedOffToSteam"),
                (_, Some("Verify stopped")) => Some("stopped"),
                _ => None,
            }
        })
        .expect("an online case says how it ended");
    json!({ "outcome": outcome })
}

/// Answers the case's recorded facts, and each call with the reply recorded for it.
struct Scripted<'a> {
    name: &'a str,
    input: &'a Value,
    remaining: RefCell<VecDeque<Value>>,
}

impl Scripted<'_> {
    /// The next expected effect.
    fn next(&self, what: &str) -> Value {
        self.remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: an extra {what}", self.name))
    }

    fn is(&self, call: Value) {
        let effect = self.next("call");
        assert_eq!(call, effect, "{}", self.name);
    }

    /// The next effect, which `is_it` must accept, answered with its recorded reply or rejection.
    fn answered(&self, what: &str, is_it: impl Fn(&Value) -> bool) -> Result<Value, String> {
        let effect = self.next(what);
        assert!(is_it(&effect), "{}: {what} is not {effect}", self.name);
        match effect.get("reject") {
            Some(message) => Err(text(message)),
            None => Ok(effect["reply"].clone()),
        }
    }

    fn channel(&self, channel: &str, args: Value) -> Result<Value, String> {
        self.answered(channel, |effect| {
            effect["rust"] == channel && effect["args"] == args
        })
    }
}

impl RepairPorts for Scripted<'_> {
    fn is_online(&self) -> bool {
        self.input["online"].as_bool().unwrap()
    }

    /// The TypeScript never looked at the connection after a failure.
    fn looks_offline(&self) -> bool {
        false
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.is(json!({ "frontend": "gameStatusUpdate", "payload": update }));
    }

    fn send_progress(&self, update: &ProgressUpdate) {
        self.is(json!({ "frontend": "progressUpdate", "payload": update }));
    }

    /// The TypeScript notified whatever was in front.
    fn in_front(&self) -> bool {
        false
    }

    fn title(&self) -> String {
        text(&self.input["title"])
    }

    fn notify(&self, title: &str, body: &Text, _count: Option<u64>) {
        self.is(json!({ "notify": { "title": title, "body": body.key } }));
    }

    fn log(&self, line: &RepairLine) {
        // The dispatcher's lines are the app's; a router's are the store's own.
        let store = line.message.starts_with("Failed to repair ")
            || line.message.starts_with("repair not implemented");
        assert_eq!(line.source == LineSource::Store, store, "{}", self.name);
        let level = match line.level {
            RepairLevel::Info => "info",
            RepairLevel::Warning => "warning",
            RepairLevel::Error => "error",
        };
        self.is(log_effect(level, &line.message));
    }

    fn store_repair(&self) -> Result<Value, String> {
        let app_name = &self.input["appName"];
        match self.input["runner"].as_str().unwrap() {
            "gog" => self.channel("gog_repair", json!([app_name])),
            "legendary" => self.channel("legendary_repair", json!([{ "appName": app_name }])),
            "nile" => self.channel("nile_repair", json!([app_name])),
            other => panic!("{}: a store repair for {other}", self.name),
        }
    }

    fn bridge_install(&self) -> bool {
        self.input["bridgeBottle"].as_bool().unwrap()
    }

    fn bridge_verify(&self) -> Result<Value, String> {
        self.answered("the bridge verify", |effect| {
            effect["verify"] == self.input["appName"]
        })
    }

    fn acf_listed(&self) -> bool {
        let args = json!([{ "appId": self.input["appName"], "source": "native" }]);
        !self
            .channel("steampoll_acf_read_update", args)
            .unwrap()
            .is_null()
    }

    /// The recorded TypeScript never asked: every recorded validate is of a game Steam had loaded.
    fn steam_wait(&self) -> Option<SteamWait> {
        None
    }

    fn steam_validate(&self) -> Result<Value, String> {
        let args = json!([{ "appId": self.input["appName"] }]);
        self.channel("steaminstall_validate", args)
    }
}

#[test]
fn every_repair_golden_replays() {
    let goldens = goldens();
    for (name, golden) in &goldens {
        let input = &golden["input"];
        let ports = Scripted {
            name,
            input,
            remaining: RefCell::new(expected(golden).into()),
        };
        let request = RepairRequest {
            app_name: text(&input["appName"]),
            runner: Runner::parse(input["runner"].as_str().unwrap()).unwrap(),
        };
        let report = repair(&request, &ports);
        assert_eq!(json!(report), expected_report(golden), "{name}");
        let left = ports.remaining.borrow();
        assert!(left.is_empty(), "{name}: not done: {left:?}");
        // The port always resolves; only a departure's case settled any other way.
        assert_eq!(
            golden["settle"] != "resolved",
            notify_throws(golden),
            "{name}: {}",
            golden["settle"]
        );
    }
}

#[test]
fn each_departure_names_exactly_the_cases_its_condition_picks() {
    let deltas = read_json(&family_dir().join("deltas.json"));
    let deltas = deltas.as_object().unwrap();
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            ERROR_ANSWER,
            FAILED_NOTICE,
            NO_EVIDENCE,
            SAME_WORDS,
            ALWAYS_ANNOUNCED
        ])
    );
    let goldens = goldens();
    for (delta, body) in deltas {
        assert!(!body["reason"].as_str().unwrap().is_empty(), "{delta}");
        let named: BTreeSet<String> = body["cases"].as_array().unwrap().iter().map(text).collect();
        let picked: BTreeSet<String> = goldens
            .iter()
            .filter(|(_, golden)| match delta.as_str() {
                ERROR_ANSWER => answered_error(golden).is_some(),
                NO_EVIDENCE => without_evidence(golden),
                SAME_WORDS => notified_the_retired_key(golden),
                ALWAYS_ANNOUNCED => was_not_notified(golden),
                FAILED_NOTICE => notify_throws(golden),
                other => panic!("{other}: a departure without a condition"),
            })
            .map(|(name, _)| name.clone())
            .collect();
        assert_eq!(named, picked, "{delta}");
        assert!(!picked.is_empty(), "{delta}: no case");
    }
}

#[test]
fn the_family_is_at_or_above_its_floors() {
    let goldens = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert_eq!(manifest["count"], goldens.len());
    assert!(manifest["floor"].as_u64().unwrap() >= 28);
    assert!(goldens.len() >= CASE_FLOOR, "{}", goldens.len());
    for (runner, floor) in RUNNER_FLOORS {
        let held = goldens
            .iter()
            .filter(|(_, golden)| golden["input"]["runner"] == runner)
            .count();
        assert!(held >= floor, "{runner}: {held}");
    }
}

#[test]
fn a_steam_app_id_that_is_not_digits_reaches_no_bottle_or_manifest() {
    for app_id in ["", "../730", "730a"] {
        let input = json!({
            "appName": app_id, "runner": "steam", "online": true, "title": "t"
        });
        let status = |word: &str| {
            json!({ "frontend": "gameStatusUpdate",
                    "payload": { "appName": app_id, "runner": "steam", "status": word } })
        };
        let refusal = format!("Steam verifies this game inside its bottle (appId {app_id})");
        let ports = Scripted {
            name: "non-numeric",
            input: &input,
            remaining: RefCell::new(
                [
                    status("repairing"),
                    json!({ "frontend": "progressUpdate", "payload": {
                        "appName": app_id, "runner": "steam", "status": "repairing",
                        "progress": { "percent": 0, "bytes": "0.00MB", "eta": "" } } }),
                    json!({ "notify": { "title": "t", "body": FAILED_KEY } }),
                    log_effect("error", &refusal),
                    status("done"),
                ]
                .into(),
            ),
        };
        let request = RepairRequest {
            app_name: app_id.to_string(),
            runner: Runner::Steam,
        };
        // `bridge_install` and `acf_listed` would panic here: the input has no bottle flag and no manifest is scripted.
        repair(&request, &ports);
        assert!(ports.remaining.borrow().is_empty(), "{app_id}");
    }
}
