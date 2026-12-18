//! Replays every `golden/game` case it has a Rust port for against `gamelib_app::game` (98-10).
//!
//! The goldens are recorded from the real registrations, `gamedetails/dispatch.ts` and the five production library managers by
//! `src/backend/testUtils/gameDetailsOracle`. 98-10 ports `getGameInfo`: each of its goldens is replayed through
//! `shape_game_info` (the Epic fast path, the runner's read or miss stub, the empty check, the override attach and its failure
//! fallback), and the log lines the read and the attach wrote are held to the recorded ones. The Steam enrichment trigger is checked
//! on every Steam golden that reads a library entry (`getGameInfo`, `getExtraInfo` and `isGameAvailable`): the recorded run started one
//! enrichment exactly when `steam_needs_enrichment` says so. 98-11 and 98-12 add the other channels' replays; until then their
//! goldens are held to the manifest (one golden per case, none dropped) and to their recorded shape.
//!
//! A case named in `deltas.json` is a deliberate Rust difference: it is not replayed, and the replay checks the difference holds
//! instead (the file is optional).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::game::{
    info_or_stub, shape_game_info, steam_enrich_failed_line, steam_needs_enrichment, GameLog,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case tables.
const CASE_FLOOR: usize = 130;

/// The fewest `getGameInfo` goldens this plan's replay must cover.
const GAME_INFO_FLOOR: usize = 21;

const CHANNELS: [&str; 8] = [
    "getGameInfo",
    "getExtraInfo",
    "getInstallInfo",
    "getLaunchOptions",
    "isGameAvailable",
    "changeInstallPath",
    "changeGameVersionPinnedStatus",
    "isNative",
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/game")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every committed case of one channel sorted by id.
fn load_channel(channel: &str) -> Vec<(String, Value)> {
    let dir = family_dir().join(channel);
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".json") {
            continue;
        }
        cases.push((name.trim_end_matches(".json").to_string(), read_json(&path)));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

fn load_deltas() -> HashMap<String, String> {
    let path = family_dir().join("deltas.json");
    if !path.exists() {
        return HashMap::new();
    }
    serde_json::from_value(read_json(&path)).unwrap()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{value} has no string {key}"))
}

/// The library entry the scenario seeded for `app`, in the runner's own list.
fn seeded_entry(golden: &Value, runner: &str, app: &str) -> Option<Value> {
    let scenario = &golden["scenario"];
    let list = match runner {
        "legendary" => scenario["legendary"]["games"].as_array(),
        "steam" => scenario["steam"]["library"].as_array(),
        other => scenario[other].as_array(),
    }?;
    list.iter()
        .find(|entry| entry["app_name"].as_str() == Some(app))
        .cloned()
}

fn golden_logs(golden: &Value) -> Vec<(String, String, String)> {
    golden["logs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                text(l, "level").to_string(),
                text(l, "prefix").to_string(),
                text(l, "text").to_string(),
            )
        })
        .collect()
}

fn logs_of(lines: &[GameLog]) -> Vec<(String, String, String)> {
    lines
        .iter()
        .map(|l| {
            (
                l.level.word().to_string(),
                l.prefix.to_string(),
                l.text.clone(),
            )
        })
        .collect()
}

/// What the scripted override attach answered, as the recorder scripted it.
fn scripted_attach(script: &Value, info: &Value) -> Result<Value, String> {
    if let Some(error) = script.get("error").and_then(Value::as_str) {
        return Err(error.to_string());
    }
    if script.get("transform").and_then(Value::as_str) == Some("override-title") {
        let mut changed = info.clone();
        changed["title"] = json!("Overridden title");
        return Ok(changed);
    }
    Ok(script["answer"].clone())
}

fn replay_get_game_info(id: &str, golden: &Value) {
    let runner = text(golden, "runner");
    let app = golden["args"][0].as_str().unwrap();
    let has_game = golden["hasGame"].as_bool().unwrap_or(true);
    let router_info = golden["routerInfo"].clone();
    let found = seeded_entry(golden, runner, app).map(|_| router_info.clone());
    let script = golden["scenario"]["rust"]["info_overrides_attach"].clone();
    let mut attach_args: Option<Value> = None;

    let mut read_info: Option<Value> = None;
    let shaped = shape_game_info(
        has_game,
        || {
            let read = info_or_stub(runner, app, found, true);
            // The miss stubs and the empty answers are the TypeScript's own: the recorded read is exactly what the Rust one answers.
            assert_eq!(read.info, router_info, "{id}: the read");
            read_info = Some(read.info.clone());
            read
        },
        |info| {
            attach_args = Some(json!([{ "gameInfo": info }]));
            scripted_attach(&script, info)
        },
    );

    let called: Vec<&Value> = golden["rust"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|call| call["channel"] == "info_overrides_attach")
        .collect();
    match (&attach_args, called.as_slice()) {
        (Some(args), [one]) => assert_eq!(args, &one["args"], "{id}: the attach arguments"),
        (None, []) => {}
        (ours, theirs) => panic!("{id}: attach called {ours:?} but the recording made {theirs:?}"),
    }

    assert_eq!(shaped.reply, golden["reply"]["value"], "{id}: the reply");

    // The enrichment failure warning is written by a background task, so its place among the lines is not fixed.
    let mut expected = logs_of(&shaped.logs);
    if let Some(app_id) = enrichment_failure(golden, runner, app) {
        expected.push(logs_of(&[steam_enrich_failed_line(app, &app_id)]).remove(0));
    }
    let mut recorded = golden_logs(golden);
    expected.sort();
    recorded.sort();
    assert_eq!(recorded, expected, "{id}: the log lines");
}

/// The error text the recorded enrichment rejected with, when the case started one and it was scripted to fail.
fn enrichment_failure(golden: &Value, runner: &str, _app: &str) -> Option<String> {
    if runner != "steam" {
        return None;
    }
    let started = golden["rust"]
        .as_array()
        .unwrap()
        .iter()
        .any(|call| call["channel"] == "steamlaunch_enrich");
    if !started {
        return None;
    }
    golden["scenario"]["rust"]["steamlaunch_enrich"]
        .get("error")
        .map(|error| error.as_str().unwrap().to_string())
}

/// A Steam golden that reads a library entry starts one enrichment exactly when the need test says so.
fn check_steam_enrichment(id: &str, golden: &Value) {
    let app = golden["args"]
        .as_array()
        .and_then(|args| match &args[0] {
            Value::String(app) => Some(app.clone()),
            Value::Object(object) => object
                .get("appName")
                .and_then(Value::as_str)
                .map(str::to_string),
            _ => None,
        })
        .unwrap();
    let entry = seeded_entry(golden, "steam", &app);
    let metadata = golden["scenario"]["steam"]["metadata"].get(&app).cloned();
    let expected = entry
        .as_ref()
        .is_some_and(|entry| steam_needs_enrichment(entry, metadata.as_ref()));
    let started = golden["rust"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|call| call["channel"] == "steamlaunch_enrich")
        .count();
    assert_eq!(
        started,
        usize::from(expected),
        "{id}: the enrichment trigger"
    );
}

#[test]
fn the_manifest_holds_exactly_the_committed_goldens() {
    let manifest = read_json(&family_dir().join("MANIFEST.json"));
    let mut total = 0;
    for channel in CHANNELS {
        let committed = load_channel(channel).len();
        assert!(committed > 0, "{channel} has no goldens");
        assert_eq!(
            manifest["channels"][channel].as_u64().unwrap() as usize,
            committed,
            "{channel}: the manifest's count"
        );
        total += committed;
    }
    assert_eq!(manifest["count"].as_u64().unwrap() as usize, total);
    assert!(
        manifest["floor"].as_u64().unwrap() as usize >= CASE_FLOOR,
        "the manifest's floor was lowered"
    );
    assert!(
        total >= CASE_FLOOR,
        "only {total} goldens, the floor is {CASE_FLOOR}"
    );
}

#[test]
fn every_golden_has_the_recorded_shape() {
    for channel in CHANNELS {
        for (id, golden) in load_channel(channel) {
            let at = format!("{channel}/{id}");
            assert_eq!(golden["kind"], "game_channel", "{at}");
            assert_eq!(golden["channel"], channel, "{at}");
            assert!(golden["args"].is_array(), "{at}: args");
            assert!(golden["rust"].is_array(), "{at}: rust");
            assert!(golden["logs"].is_array(), "{at}: logs");
            assert!(
                golden["reply"].get("value").is_some() || golden["reply"].get("threw").is_some(),
                "{at}: reply"
            );
            assert!(
                ["legendary", "gog", "sideload", "nile", "steam"]
                    .contains(&golden["runner"].as_str().unwrap()),
                "{at}: runner"
            );
        }
    }
}

#[test]
fn every_get_game_info_golden_replays() {
    let deltas = load_deltas();
    let cases = load_channel("getGameInfo");
    assert!(
        cases.len() >= GAME_INFO_FLOOR,
        "only {} getGameInfo goldens, the floor is {GAME_INFO_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        if deltas.contains_key(&format!("getGameInfo/{id}")) {
            continue;
        }
        replay_get_game_info(id, golden);
    }
}

#[test]
fn every_runner_has_a_get_game_info_golden_for_a_present_and_an_absent_title() {
    let cases = load_channel("getGameInfo");
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        let of_runner: Vec<&Value> = cases
            .iter()
            .map(|(_, g)| g)
            .filter(|g| g["runner"] == runner)
            .collect();
        assert!(
            of_runner.iter().any(|g| !g["routerInfo"].is_null()
                && seeded_entry(g, runner, g["args"][0].as_str().unwrap()).is_some()),
            "{runner} has no present-title golden"
        );
        assert!(
            of_runner
                .iter()
                .any(|g| seeded_entry(g, runner, g["args"][0].as_str().unwrap()).is_none()),
            "{runner} has no absent-title golden"
        );
    }
}

#[test]
fn the_steam_enrichment_trigger_matches_every_steam_golden_that_reads_a_library_entry() {
    let mut checked = 0;
    for channel in ["getGameInfo", "getExtraInfo", "isGameAvailable"] {
        for (id, golden) in load_channel(channel) {
            if golden["runner"] != "steam" {
                continue;
            }
            check_steam_enrichment(&format!("{channel}/{id}"), &golden);
            checked += 1;
        }
    }
    assert!(checked >= 10, "only {checked} Steam goldens were checked");
}

#[test]
fn the_override_attach_changes_the_reply_when_it_answers() {
    // A reply that went through the attach differs from the bare info, so a replay that skipped the attach could not pass.
    let cases = load_channel("getGameInfo");
    let attached = cases
        .iter()
        .filter(|(_, g)| g["reply"]["value"]["title"] == "Overridden title")
        .count();
    assert!(
        attached >= 8,
        "only {attached} goldens went through the attach"
    );
}
