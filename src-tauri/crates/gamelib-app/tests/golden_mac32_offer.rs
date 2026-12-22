//! Replays the `golden/mac32_offer` cases against `gamelib_app::mac32` (98.3-11).
//!
//! The goldens were recorded from the real TypeScript `offerWindowsReinstall` and `steamMacArchVerdict` listener
//! (`src/backend/testUtils/mac32OfferOracle/`, deleted with that TypeScript). A case holds what the offer was asked
//! (`input`) and every call it made in order (`effects`). The port here answers each call with the recorded reply, fails
//! on the first call that is not the next recorded one, and every recorded effect must be consumed.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

use gamelib_app::mac32::{offer, Level, Mac32Ports, Offer, Prompt, Text};
use gamelib_app::uninstall::{Runner, UninstallRequest};
use serde_json::{json, Value};

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 28;

/// The fewest cases each runner replays.
const RUNNER_FLOORS: [(&str, usize); 3] = [("gog", 11), ("legendary", 11), ("steam", 6)];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/mac32_offer")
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

fn word(text: &Text) -> Value {
    json!({ "key": text.key, "default": text.default })
}

/// The dialog options the TypeScript handed `showMessageBox`.
fn options(prompt: &Prompt) -> Value {
    let mut options = json!({
        "title": word(&prompt.title),
        "message": word(&prompt.message),
        "buttons": prompt.buttons.iter().map(word).collect::<Vec<_>>(),
        "cancelId": prompt.cancel_id,
    });
    if let Some(detail) = &prompt.detail {
        options["detail"] = json!(detail);
    }
    options
}

/// Answers each call with the reply recorded for it, in the recorded order.
struct Scripted<'a> {
    name: &'a str,
    app_name: &'a str,
    remaining: RefCell<VecDeque<Value>>,
}

impl Scripted<'_> {
    /// The next recorded effect, which must be of `kind`: what it was asked, and how it answered.
    fn call(&self, kind: &str) -> (Value, Result<Value, String>) {
        let effect = self
            .remaining
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| panic!("{}: {kind} after the last recorded effect", self.name));
        let asked = effect
            .get(kind)
            .unwrap_or_else(|| panic!("{}: {kind} where {effect} was recorded", self.name))
            .clone();
        let answer = match effect.get("reject") {
            Some(error) => Err(error.as_str().unwrap().to_string()),
            None => Ok(effect["reply"].clone()),
        };
        (asked, answer)
    }
}

impl Mac32Ports for Scripted<'_> {
    fn windows_install_info(&self) -> Result<Value, String> {
        let (asked, answer) = self.call("installInfo");
        assert_eq!(
            asked,
            json!({ "appName": self.app_name, "platform": "Windows" }),
            "{}",
            self.name
        );
        answer
    }

    fn choose(&self, prompt: &Prompt) -> Option<u8> {
        let (asked, answer) = self.call("dialog");
        assert_eq!(asked, options(prompt), "{}", self.name);
        answer
            .ok()
            .map(|button| u8::try_from(button.as_u64().unwrap()).unwrap())
    }

    fn game_info(&self, refreshed: bool) -> Result<Option<Value>, String> {
        let (asked, answer) = self.call("gameInfo");
        assert_eq!(
            asked,
            json!({ "appName": self.app_name, "refreshed": refreshed }),
            "{}",
            self.name
        );
        answer.map(|info| (!info.is_null()).then_some(info))
    }

    fn uninstall(&self, request: &UninstallRequest) -> Result<(), String> {
        let (asked, answer) = self.call("uninstall");
        assert_eq!(
            asked,
            json!({
                "appName": request.app_name,
                "runner": request.runner.as_str(),
                "shouldRemovePrefix": request.should_remove_prefix,
                "shouldRemoveSetting": request.should_remove_setting,
            }),
            "{}",
            self.name
        );
        answer.map(drop)
    }

    fn now_ms(&self) -> u64 {
        0
    }

    fn enqueue(&self, element: &Value) -> Result<(), String> {
        let (asked, answer) = self.call("enqueue");
        assert_eq!(&asked, element, "{}", self.name);
        answer.map(drop)
    }

    fn steam_clear(&self) -> Result<(), String> {
        let (asked, answer) = self.call("steamClear");
        assert_eq!(asked, json!(self.app_name), "{}", self.name);
        answer.map(drop)
    }

    fn steam_install(&self) -> Result<(), String> {
        let (asked, answer) = self.call("steamInstall");
        assert_eq!(asked, json!(self.app_name), "{}", self.name);
        answer.map(drop)
    }

    fn log(&self, level: Level, runner: Runner, message: &str) {
        let (asked, _) = self.call("log");
        let level = match level {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        };
        let prefix = match runner {
            Runner::Gog => "Gog",
            Runner::Legendary => "Legendary",
            Runner::Steam => "Steam",
            other => panic!("{}: a log line for {other:?}", self.name),
        };
        assert_eq!(
            asked,
            json!({ "level": level, "prefix": prefix, "message": message }),
            "{}",
            self.name
        );
    }
}

#[test]
fn every_recorded_offer_replays() {
    let goldens = goldens();
    for (name, golden) in &goldens {
        let input = &golden["input"];
        let request = Offer {
            runner: Runner::parse(input["runner"].as_str().unwrap()).unwrap(),
            app_name: input["appName"].as_str().unwrap().to_string(),
            title: input["title"].as_str().map(str::to_string),
        };
        let ports = Scripted {
            name,
            app_name: &request.app_name,
            remaining: RefCell::new(
                golden["effects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .cloned()
                    .collect(),
            ),
        };
        offer(&request, &ports);
        assert!(
            ports.remaining.borrow().is_empty(),
            "{name}: effects never made: {:?}",
            ports.remaining.borrow()
        );
    }
}

#[test]
fn the_family_holds_its_floors() {
    let goldens = goldens();
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    assert_eq!(manifest["count"], json!(goldens.len()));
    assert!(goldens.len() >= CASE_FLOOR, "{}", goldens.len());
    assert!(manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64);
    for (runner, floor) in RUNNER_FLOORS {
        let held = goldens
            .iter()
            .filter(|(_, golden)| golden["input"]["runner"] == runner)
            .count();
        assert!(held >= floor, "{runner}: {held} of {floor}");
    }
}

/// No case in which the dialog did not answer its first button may hold an uninstall, a clear or an install (T-98.3-23).
#[test]
fn no_recorded_refusal_changes_anything() {
    let mut refusals = 0;
    for (name, golden) in goldens() {
        let effects = golden["effects"].as_array().unwrap();
        let confirmed = effects
            .iter()
            .any(|effect| effect.get("dialog").is_some() && effect["reply"] == 0);
        if confirmed {
            continue;
        }
        refusals += 1;
        for effect in effects {
            for change in ["uninstall", "enqueue", "steamClear", "steamInstall"] {
                assert!(effect.get(change).is_none(), "{name}: {effect}");
            }
        }
    }
    assert!(refusals >= 10, "{refusals}");
}
