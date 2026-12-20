//! Replays the `golden/kill` cases against `gamelib_app::kill` (98.3-09).
//!
//! The goldens were recorded from the real TypeScript `dispatch.kill` and the routers' `stop`
//! (`src/backend/testUtils/killOracle/`, deleted with that TypeScript). A case holds the facts the run read (`input`),
//! every call it made in order (`effects`) and how the invoke settled. The port here answers each call with the recorded
//! reply and fails on the first call that is not the next recorded one. Steam's port runs the real [`stop_cascade`] over
//! the recorded steps. The wine shutdown is one port call here; which command it runs is replayed against the same
//! goldens by `gamelib_launch::wine_shutdown`'s tests.
//!
//! Where the port departs from the TypeScript, `deltas.json` names the departure, its reason and its cases, and this file
//! derives what is expected instead from the recording. The named cases must be exactly the ones the departure's
//! condition picks.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;

use gamelib_app::kill::{
    kill, stop_cascade, KillLevel, KillLine, KillPorts, KillRequest, KillSource, StopSteps,
};
use gamelib_app::uninstall::Runner;
use serde_json::{json, Value};

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 36;

/// The fewest cases each runner replays.
const RUNNER_FLOORS: [(&str, usize); 5] = [
    ("gog", 11),
    ("legendary", 10),
    ("nile", 4),
    ("sideload", 2),
    ("steam", 9),
];

const PROBE_DROPPED: &str = "the-delegated-install-probe-is-not-run";
const RUN_CANCELLED: &str = "a-steam-stop-cancels-the-bridge-run";

const PROBE_FAILED_LINE: &str = "kill: steampoll status read failed";

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/kill")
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

fn miss_line(app_name: &str) -> Value {
    json!({ "log": {
        "level": "info",
        "prefix": "Backend",
        "message": format!("No abort controller for {app_name} - nothing to abort"),
    } })
}

fn is_probe(effect: &Value) -> bool {
    effect["rust"] == "steampoll_status"
        || effect["log"]["message"]
            .as_str()
            .is_some_and(|message| message.starts_with(PROBE_FAILED_LINE))
}

/// What the port is expected to do: the recording, or what the case's departures derive from it.
fn expected(golden: &Value) -> Vec<Value> {
    let mut effects: Vec<Value> = golden["effects"].as_array().unwrap().clone();
    if golden["input"]["runner"] != "steam" {
        return effects;
    }
    let app_name = text(&golden["input"]["appName"]);
    effects.retain(|effect| !is_probe(effect));

    // A delegated install recorded no abort at all: the port runs it, and its miss is the info line.
    if !effects.iter().any(|effect| effect.get("abort").is_some()) {
        let found = golden["input"]["abortFound"].as_bool().unwrap();
        let mut abort = vec![json!({ "abort": app_name, "ifMissing": "info", "found": found })];
        if !found {
            abort.push(miss_line(&app_name));
        }
        effects.splice(0..0, abort);
    }

    let found = effects[0]["found"].as_bool().unwrap();
    let after_abort = if found { 1 } else { 2 };
    effects.insert(after_abort, json!({ "cancelBridgeRun": app_name }));
    effects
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
            .unwrap_or_else(|| panic!("{}: {what} after the last recorded effect", self.name))
    }

    /// The next expected effect, which must be the `channel` call: its arguments and how it answered.
    fn call(&self, channel: &str) -> (Value, Result<Value, String>) {
        let effect = self.next(channel);
        assert_eq!(effect["rust"], channel, "{}: {effect}", self.name);
        let answer = match effect["reject"].as_str() {
            Some(error) => Err(error.to_string()),
            None => Ok(effect["reply"].clone()),
        };
        (effect["args"].clone(), answer)
    }

    fn app_name(&self) -> String {
        text(&self.input["appName"])
    }

    fn steam_step(&self, phase: &str) -> Value {
        let (args, answer) = self.call("steamlaunch_stop");
        assert_eq!(
            args,
            json!([{ "appId": self.app_name(), "phase": phase }]),
            "{}",
            self.name
        );
        answer.unwrap()
    }

    fn step(&self, channel: &str, args: Value) -> Result<(), String> {
        let (recorded, answer) = self.call(channel);
        assert_eq!(recorded, args, "{}: {channel}", self.name);
        answer.map(drop)
    }
}

impl StopSteps for Scripted<'_> {
    fn before_bridge(&self) -> bool {
        !self.steam_step("before-bridge")["stopped"].is_null()
    }

    fn session_stop(&self) -> Result<bool, String> {
        let (args, answer) = self.call("steambridge_session_stop");
        assert_eq!(args, json!([{ "appId": self.app_name() }]), "{}", self.name);
        answer.map(|reply| reply["stopped"].as_bool().unwrap())
    }

    fn session_stop_rejected(&self, word: &str) {
        let expected = self.next("the rejected session stop's line");
        assert_eq!(
            expected,
            json!({ "log": {
                "level": "warning",
                "prefix": "Steam",
                "message": format!("steambridge_session_stop: rejected ({word})"),
            } }),
            "{}",
            self.name
        );
    }

    fn after_bridge(&self) {
        self.steam_step("after-bridge");
    }
}

impl KillPorts for Scripted<'_> {
    fn abort(&self) -> bool {
        let effect = self.next("abort");
        assert_eq!(effect["abort"], self.input["appName"], "{}", self.name);
        assert_eq!(effect["ifMissing"], "info", "{}", self.name);
        effect["found"].as_bool().unwrap()
    }

    fn cancel_bridge_run(&self) {
        let effect = self.next("cancel_bridge_run");
        assert_eq!(
            effect,
            json!({ "cancelBridgeRun": self.app_name() }),
            "{}",
            self.name
        );
    }

    fn steam_stop(&self) -> Result<(), String> {
        // A Stop that cannot run at all never reaches the cascade: it rejects with the first step's word.
        let unavailable = self
            .remaining
            .borrow()
            .front()
            .and_then(|effect| effect["reject"].as_str().map(str::to_string));
        match unavailable {
            Some(error) => {
                let _ = self.call("steamlaunch_stop");
                Err(error)
            }
            None => {
                stop_cascade(self);
                Ok(())
            }
        }
    }

    fn tracked_kill(&self) -> Result<(), String> {
        let runner = text(&self.input["runner"]);
        self.step(
            "launch_tracked_kill",
            json!([{ "runner": runner, "key": self.app_name() }]),
        )
    }

    fn is_native(&self) -> bool {
        self.input["native"].as_bool().unwrap()
    }

    /// The whole recorded shutdown: the settings read, then whatever it ran and warned, which is the last thing a Stop
    /// does.
    fn shutdown_wine(&self) -> Result<(), String> {
        let (args, answer) = self.call("engine_launch_settings_get");
        let key = format!("{}:{}", text(&self.input["runner"]), self.app_name());
        assert_eq!(args[0]["key"], key.as_str(), "{}", self.name);
        answer?;
        let ran = self.remaining.borrow_mut().drain(..).count();
        assert!(ran > 0, "{}: the shutdown ran nothing", self.name);
        Ok(())
    }

    fn nile_stop(&self) -> Result<(), String> {
        self.step("nile_stop", json!([self.app_name()]))
    }

    fn nile_stop_game(&self) -> Result<(), String> {
        self.step("nile_stop_game", json!([self.app_name(), true]))
    }

    fn sideload_stop(&self) -> Result<(), String> {
        self.step("sideload_stop", json!([self.app_name()]))
    }

    fn log(&self, line: &KillLine) {
        let level = match line.level {
            KillLevel::Info => "info",
            KillLevel::Warning => "warning",
        };
        let prefix = match line.source {
            KillSource::App => "Backend".to_string(),
            KillSource::Store => {
                let runner = text(&self.input["runner"]);
                match runner.as_str() {
                    "gog" => "Gog",
                    "legendary" => "Legendary",
                    "nile" => "Nile",
                    "sideload" => "Sideload",
                    "steam" => "Steam",
                    other => panic!("{}: unknown runner {other}", self.name),
                }
                .to_string()
            }
        };
        let expected = self.next("log");
        assert_eq!(
            expected,
            json!({ "log": { "level": level, "prefix": prefix, "message": line.message } }),
            "{}",
            self.name
        );
    }
}

#[test]
fn every_golden_replays() {
    for (name, golden) in goldens() {
        let input = &golden["input"];
        let scripted = Scripted {
            name: &name,
            input,
            remaining: RefCell::new(expected(&golden).into()),
        };
        let request = KillRequest {
            app_name: scripted.app_name(),
            runner: Runner::parse(&text(&input["runner"])).unwrap(),
        };

        let settled = kill(&request, &scripted);

        let want = match golden["settle"]["rejected"].as_str() {
            Some(error) => Err(error.to_string()),
            None => Ok(()),
        };
        assert_eq!(settled, want, "{name}");
        assert_eq!(
            scripted.remaining.into_inner(),
            VecDeque::new(),
            "{name}: recorded effects the port did not make"
        );
    }
}

/// The delegated install is the case the dropped probe was for: the abort now runs, and says only an info line.
#[test]
fn a_delegated_install_aborts_quietly() {
    let golden = read_json(&family_dir().join("steam--delegated-install.json"));
    assert!(golden["effects"]
        .as_array()
        .unwrap()
        .iter()
        .all(|effect| effect.get("abort").is_none()));
    let effects = expected(&golden);
    assert_eq!(effects[1], miss_line("730"));
    assert!(effects
        .iter()
        .all(|effect| effect["log"]["level"] != "error"));
}

#[test]
fn every_departure_names_exactly_its_cases() {
    let deltas = read_json(&family_dir().join("deltas.json"));
    let steam: BTreeSet<String> = goldens()
        .into_iter()
        .filter(|(_, golden)| golden["input"]["runner"] == "steam")
        .map(|(name, _)| name)
        .collect();
    let names: BTreeSet<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(names, BTreeSet::from([PROBE_DROPPED, RUN_CANCELLED]));
    for name in names {
        let cases: BTreeSet<String> = deltas[name]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(text)
            .collect();
        assert_eq!(cases, steam, "{name}");
    }
}

#[test]
fn the_family_holds_its_floor_of_cases() {
    let cases = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert!(cases.len() >= CASE_FLOOR, "{} cases", cases.len());
    assert_eq!(manifest["count"].as_u64().unwrap() as usize, cases.len());
    assert!(manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR);
    for (runner, floor) in RUNNER_FLOORS {
        let count = cases
            .iter()
            .filter(|(_, golden)| golden["input"]["runner"] == runner)
            .count();
        assert!(count >= floor, "{runner}: {count} cases");
    }
}
