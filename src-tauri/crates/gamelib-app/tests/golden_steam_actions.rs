//! Replays every `golden/steam_actions` case against `gamelib_app::steam_actions` (98.2-04).
//!
//! The goldens are recorded from the real TypeScript handlers by `src/backend/testUtils/steamActionsOracle` before those
//! handlers were deleted. Each case holds the renderer's args, the raw crate reply (or rejection) the recorder fed in,
//! the appIds that reached the crate and the answer the renderer got.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use gamelib_app::steam_actions::{
    once_reply, play_here_reply, verdict_view, Shaped, SteamActionsPort,
};
use serde_json::Value;

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous.
const CASE_FLOOR: usize = 66;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/steam_actions")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Answers the case's recorded crate reply and records which op was asked for which appId.
struct Scripted<'a> {
    crate_script: &'a Value,
    calls: RefCell<Vec<(&'static str, String)>>,
}

impl Scripted<'_> {
    fn answer(&self, op: &'static str, app_id: &str) -> Result<Value, String> {
        self.calls.borrow_mut().push((op, app_id.to_string()));
        match self.crate_script.get("error") {
            Some(error) => Err(error.as_str().unwrap().to_string()),
            None => Ok(self.crate_script["reply"].clone()),
        }
    }
}

impl SteamActionsPort for Scripted<'_> {
    fn direct_launch_verdict(&self, app_id: &str) -> Result<Value, String> {
        self.answer("verdict", app_id)
    }

    fn launch_without_steam_once(&self, app_id: &str) -> Result<Value, String> {
        self.answer("once", app_id)
    }

    fn play_here(&self, app_id: &str) -> Result<Value, String> {
        self.answer("play-here", app_id)
    }
}

type Shaper = for<'a, 'b> fn(Option<&'a Value>, &'a Scripted<'b>) -> Shaped;

fn shaper(channel: &str) -> (&'static str, Shaper) {
    match channel {
        "steamDirectLaunchVerdict" => ("verdict", |arg, port| verdict_view(arg, port)),
        "steamLaunchWithoutSteamOnce" => ("once", |arg, port| once_reply(arg, port)),
        "steamPlayHere" => ("play-here", |arg, port| play_here_reply(arg, port)),
        other => panic!("unknown channel {other}"),
    }
}

#[test]
fn golden_steam_actions_replay_every_case() {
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
        let port = Scripted {
            crate_script: &golden["crate"],
            calls: RefCell::new(Vec::new()),
        };
        let (op, shape) = shaper(golden["channel"].as_str().unwrap());
        let args = golden["args"].as_array().unwrap();
        let shaped = shape(args.first(), &port);
        assert_eq!(shaped.answer, golden["answer"], "{name}");
        let mut calls: Vec<(&str, String)> = golden["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| (op, id.as_str().unwrap().to_string()))
            .collect();
        // The TypeScript's `getGame` threw before its call. The port has no such step, so it makes the call and reads
        // the recorded error: the same failed call to the renderer.
        if golden["getGameThrows"] == true {
            calls = vec![(op, args[0].as_str().unwrap().to_string())];
        }
        assert_eq!(*port.calls.borrow(), calls, "{name}");
        // A failure is reported exactly when a call was made and the op did not answer in its own shape.
        if calls.is_empty() {
            assert_eq!(shaped.failure, None, "{name}");
        } else if golden["crate"].get("error").is_some() {
            let (app_id, error) = shaped.failure.expect("a failed call is reported");
            assert_eq!(app_id, calls[0].1, "{name}");
            assert_eq!(error, golden["crate"]["error"].as_str().unwrap(), "{name}");
        }
    }
}
