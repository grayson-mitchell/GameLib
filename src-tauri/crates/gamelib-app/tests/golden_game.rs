//! Replays every `golden/game` case against `gamelib_app::game` (98-10, 98-11, 98-12).
//!
//! The goldens were recorded from the real registrations, `gamedetails/dispatch.ts` and the five production library managers, by a
//! TypeScript oracle recorder (`src/backend/testUtils/gameDetailsOracle`, deleted in 98-12 with the TypeScript it drove: the goldens
//! stay, byte for byte, and this replay is the check). Every channel has a Rust port now: `getGameInfo` is replayed through
//! `shape_game_info` (the Epic fast path, the runner's read or miss stub, the empty check, the override attach and its failure
//! fallback), and the log lines the read and the attach wrote are held to the recorded ones. The Steam enrichment trigger is checked
//! on every Steam golden that reads a library entry (`getGameInfo`, `getExtraInfo` and `isGameAvailable`): the recorded run started one
//! enrichment exactly when `steam_needs_enrichment` says so. 98-11 added `getExtraInfo`, `getInstallInfo` and `getLaunchOptions`;
//! 98-12 added `isNative`, `isGameAvailable`, `changeInstallPath` and `changeGameVersionPinnedStatus`. Each family is held to the
//! manifest (one golden per case, none dropped) and to its recorded shape.
//!
//! A case named in `deltas.json` is a deliberate Rust difference: it is not replayed, and the replay checks the difference holds
//! instead (the file is optional).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::game::{
    change_install_path_op, extra_info_is_skipped, extra_info_op, extra_info_source,
    finish_availability, info_or_stub, install_info_op, is_native, launch_options_op,
    native_needs_read, pinned_status_op, prefix_of, read_install_platform,
    shape_change_install_path, shape_extra_info, shape_game_info, shape_install_info,
    shape_launch_options, shape_pinned_status, stage_availability, steam_enrich_failed_line,
    steam_needs_enrichment, ExtraRead, ExtraSource, GameLog, HostOs, DEFAULT_LAUNCH_NAME,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case tables.
const CASE_FLOOR: usize = 130;

/// The fewest `getGameInfo` goldens this plan's replay must cover.
const GAME_INFO_FLOOR: usize = 21;

/// The fewest `getExtraInfo` goldens the replay must cover (98-11).
const EXTRA_INFO_FLOOR: usize = 15;

/// The fewest `getInstallInfo` goldens the replay must cover (98-11).
const INSTALL_INFO_FLOOR: usize = 11;

/// The fewest `getLaunchOptions` goldens the replay must cover (98-11).
const LAUNCH_OPTIONS_FLOOR: usize = 13;

/// The fewest goldens of the four 98-12 channels the replay must cover.
const IS_NATIVE_FLOOR: usize = 39;
const IS_GAME_AVAILABLE_FLOOR: usize = 26;
const CHANGE_INSTALL_PATH_FLOOR: usize = 7;
const PINNED_STATUS_FLOOR: usize = 8;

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

/// What the recorder scripted for `op`: the crate's answer or its rejection.
fn scripted_op(golden: &Value, op: &str) -> Result<Value, String> {
    let script = &golden["scenario"]["rust"][op];
    if let Some(error) = script.get("error").and_then(Value::as_str) {
        return Err(error.to_string());
    }
    Ok(script["answer"].clone())
}

/// The `rustInvoke` calls the recording made, in order, as `(channel, args)`.
fn recorded_calls(golden: &Value) -> Vec<(String, Value)> {
    golden["rust"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| (text(call, "channel").to_string(), call["args"].clone()))
        .collect()
}

/// The reply the recording made: its value, or the text it rejected with.
fn recorded_reply(golden: &Value) -> Result<Value, String> {
    match golden["reply"].get("threw").and_then(Value::as_str) {
        Some(error) => Err(error.to_string()),
        None => Ok(golden["reply"]["value"].clone()),
    }
}

/// Whether the account holds the Epic title: the scenario's `allGames`, held when it lists none.
fn account_holds(golden: &Value, app: &str) -> bool {
    golden["scenario"]["legendary"]["allGames"]
        .as_array()
        .map_or(true, |all| all.iter().any(|name| name == app))
}

/// The recorded and the replayed log lines hold the same lines (a background task's place among them is not fixed).
fn assert_logs(id: &str, golden: &Value, shaped: &[GameLog]) {
    let mut ours = logs_of(shaped);
    let mut recorded = golden_logs(golden);
    ours.sort();
    recorded.sort();
    assert_eq!(recorded, ours, "{id}: the log lines");
}

fn replay_get_extra_info(id: &str, golden: &Value, delta: bool) {
    let runner = text(golden, "runner");
    let app = golden["args"][0].as_str().unwrap();
    let mut expected_calls: Vec<(String, Value)> = vec![];

    if extra_info_is_skipped(runner, account_holds(golden, app)) {
        assert_eq!(recorded_reply(golden), Ok(Value::Null), "{id}: the reply");
        assert!(recorded_calls(golden).is_empty(), "{id}: no call");
        assert_logs(id, golden, &[]);
        return;
    }
    if runner == "steam" {
        expected_calls.push((
            "steamsvc_note_auth_trigger".to_string(),
            json!([{ "trigger": "game-page" }]),
        ));
    }
    let read = match extra_info_source(runner) {
        ExtraSource::Op => {
            let (op, args) = extra_info_op(runner, app).unwrap();
            expected_calls.push((op.to_string(), Value::Array(args)));
            ExtraRead::Op(scripted_op(golden, op))
        }
        ExtraSource::Entry => {
            let found = seeded_entry(golden, runner, app);
            if runner == "steam" {
                let metadata = golden["scenario"]["steam"]["metadata"].get(app).cloned();
                if found
                    .as_ref()
                    .is_some_and(|entry| steam_needs_enrichment(entry, metadata.as_ref()))
                {
                    expected_calls
                        .push(("steamlaunch_enrich".to_string(), json!([{ "appId": app }])));
                }
            }
            ExtraRead::Entry {
                found,
                first_steam_miss: true,
            }
        }
        ExtraSource::Nothing => ExtraRead::Nothing,
    };
    let shaped = shape_extra_info(runner, app, read);

    assert_eq!(recorded_calls(golden), expected_calls, "{id}: the calls");
    if delta {
        // The TypeScript's own reply check refused this answer; the Rust crate answers a typed value that cannot fail it, so the
        // answer passes through. The difference holds when the recording threw and ours answers.
        assert!(golden["reply"].get("threw").is_some(), "{id}: delta");
        assert!(shaped.reply.is_ok(), "{id}: the Rust answer passes");
    } else {
        assert_eq!(shaped.reply, recorded_reply(golden), "{id}: the reply");
    }
    // The enrichment failure warning is written by a background task, so it is added to ours from the recording.
    let mut lines = shaped.logs.clone();
    if let Some(failure) = enrichment_failure(golden, runner, app) {
        lines.push(steam_enrich_failed_line(app, &failure));
    }
    assert_logs(id, golden, &lines);
}

#[test]
fn every_get_extra_info_golden_replays() {
    let deltas = load_deltas();
    let cases = load_channel("getExtraInfo");
    assert!(
        cases.len() >= EXTRA_INFO_FLOOR,
        "only {} getExtraInfo goldens, the floor is {EXTRA_INFO_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        let delta = deltas.contains_key(&format!("getExtraInfo/{id}"));
        replay_get_extra_info(id, golden, delta);
    }
}

#[test]
fn every_runner_has_a_get_extra_info_golden() {
    let cases = load_channel("getExtraInfo");
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner),
            "{runner} has no getExtraInfo golden"
        );
    }
}

fn replay_get_install_info(id: &str, golden: &Value, delta: bool) {
    let runner = text(golden, "runner");
    let args = golden["args"].as_array().unwrap();
    let app = args[0].as_str().unwrap();
    let platform = args[2].as_str().unwrap();
    let build = args.get(3).and_then(Value::as_str);
    let branch = args.get(4).and_then(Value::as_str);

    let call = install_info_op(runner, app, platform, build, branch);
    let expected_calls: Vec<(String, Value)> = call
        .iter()
        .map(|(op, args)| (op.to_string(), Value::Array(args.clone())))
        .collect();
    assert_eq!(recorded_calls(golden), expected_calls, "{id}: the calls");

    let answer = call.map(|(op, _)| scripted_op(golden, op));
    let shaped = shape_install_info(runner, answer);
    assert_eq!(
        recorded_reply(golden),
        Ok(shaped.reply.clone()),
        "{id}: the reply"
    );

    if delta {
        // The TypeScript logged every failure that was not Epic's under GOG's category, Amazon's included; Rust logs under the runner's
        // own. The difference holds when the recording carries GOG's prefix and ours carries the runner's, the rest the same.
        let mut recorded = golden_logs(golden);
        assert!(!recorded.is_empty(), "{id}: the delta needs a log line");
        for line in &mut recorded {
            assert_eq!(line.1, "Gog", "{id}: the recorded category");
            assert_ne!(prefix_of(runner), "Gog", "{id}: the Rust category differs");
            line.1 = prefix_of(runner).to_string();
        }
        assert_eq!(recorded, logs_of(&shaped.logs), "{id}: the log lines");
    } else {
        assert_logs(id, golden, &shaped.logs);
    }
}

#[test]
fn every_get_install_info_golden_replays() {
    let deltas = load_deltas();
    let cases = load_channel("getInstallInfo");
    assert!(
        cases.len() >= INSTALL_INFO_FLOOR,
        "only {} getInstallInfo goldens, the floor is {INSTALL_INFO_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        let delta = deltas.contains_key(&format!("getInstallInfo/{id}"));
        replay_get_install_info(id, golden, delta);
    }
}

#[test]
fn every_runner_has_a_get_install_info_golden_and_a_rejection_for_each_runner_that_reads() {
    let cases = load_channel("getInstallInfo");
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner),
            "{runner} has no getInstallInfo golden"
        );
    }
    for runner in ["legendary", "gog", "nile"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner
                && !g["scenario"]["rust"].is_null()
                && g["logs"].as_array().is_some_and(|l| !l.is_empty())),
            "{runner} has no rejection golden"
        );
    }
}

fn replay_get_launch_options(id: &str, golden: &Value, delta: bool) {
    let runner = text(golden, "runner");
    let app = golden["args"][0].as_str().unwrap();

    let call = launch_options_op(runner, app);
    let expected_calls: Vec<(String, Value)> = call
        .iter()
        .map(|(op, args)| (op.to_string(), Value::Array(args.clone())))
        .collect();
    assert_eq!(recorded_calls(golden), expected_calls, "{id}: the calls");

    // The recording ran the real i18next in English, so the basic option is named by the catalog's English text.
    let answer = call.map(|(op, _)| scripted_op(golden, op));
    let shaped = shape_launch_options(answer, DEFAULT_LAUNCH_NAME);
    if delta {
        // The TypeScript refused an answer that was not a list with its zod message; Rust refuses it with a fixed text. The difference
        // holds when both refuse.
        assert!(recorded_reply(golden).is_err(), "{id}: the recording threw");
        assert!(shaped.is_err(), "{id}: the Rust answer refuses too");
    } else {
        assert_eq!(recorded_reply(golden), shaped, "{id}: the reply");
    }
    assert_logs(id, golden, &[]);
}

#[test]
fn every_get_launch_options_golden_replays() {
    let deltas = load_deltas();
    let cases = load_channel("getLaunchOptions");
    assert!(
        cases.len() >= LAUNCH_OPTIONS_FLOOR,
        "only {} getLaunchOptions goldens, the floor is {LAUNCH_OPTIONS_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        let delta = deltas.contains_key(&format!("getLaunchOptions/{id}"));
        replay_get_launch_options(id, golden, delta);
    }
}

#[test]
fn the_launch_option_goldens_cover_every_runner_and_the_default_being_added() {
    let cases = load_channel("getLaunchOptions");
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner),
            "{runner} has no getLaunchOptions golden"
        );
    }
    let added = cases
        .iter()
        .filter(|(_, g)| {
            g["reply"]["value"][0]["type"] == "basic"
                && g["reply"]["value"].as_array().is_some_and(|l| {
                    l.len()
                        == g["scenario"]["rust"]
                            .as_object()
                            .and_then(|rust| rust.values().next())
                            .and_then(|script| script["answer"].as_array())
                            .map_or(0, |answer| answer.len())
                            + 1
                })
        })
        .count();
    assert!(added >= 3, "only {added} goldens added the basic default");
}

// ---------------------------------------------------------------------------------------------
// isNative, isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus (98-12)
// ---------------------------------------------------------------------------------------------

fn replay_is_native(id: &str, golden: &Value) {
    let runner = text(golden, "runner");
    assert!(recorded_calls(golden).is_empty(), "{id}: no call");
    if runner == "steam" {
        // Steam's rule is `gamelib_steamlaunch::route::is_native` over the metadata: the shell's `game_native.rs` replays these.
        return;
    }
    let os = HostOs::from_word(text(golden, "host")).unwrap_or_else(|| panic!("{id}: host"));
    let app = golden["args"][0]["appName"].as_str().unwrap();
    let (platform, logs) = if native_needs_read(runner, os) {
        let read = read_install_platform(runner, app, seeded_entry(golden, runner, app));
        (read.platform, read.logs)
    } else {
        (None, vec![])
    };
    assert_eq!(
        golden["reply"]["value"],
        json!(is_native(runner, os, platform.as_deref())),
        "{id}: the answer"
    );
    assert_logs(id, golden, &logs);
}

#[test]
fn every_is_native_golden_replays() {
    let cases = load_channel("isNative");
    assert!(
        cases.len() >= IS_NATIVE_FLOOR,
        "only {} isNative goldens, the floor is {IS_NATIVE_FLOOR}",
        cases.len()
    );
    let mut replayed = 0;
    for (id, golden) in &cases {
        replay_is_native(id, golden);
        if golden["runner"] != "steam" {
            replayed += 1;
        }
    }
    assert!(replayed >= 32, "only {replayed} non-Steam isNative goldens");
}

#[test]
fn every_runner_has_an_is_native_golden_on_every_host_it_decides_by() {
    let cases = load_channel("isNative");
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        for host in ["darwin", "linux", "win32"] {
            assert!(
                cases
                    .iter()
                    .any(|(_, g)| g["runner"] == runner && g["host"] == host),
                "{runner} has no isNative golden on {host}"
            );
        }
    }
}

fn replay_is_game_available(id: &str, golden: &Value) {
    let runner = text(golden, "runner");
    let app = golden["args"][0]["appName"].as_str().unwrap();
    let tree: Vec<String> = golden["scenario"]["tree"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| text(entry, "path").to_string())
                .collect()
        })
        .unwrap_or_default();
    let stage = stage_availability(runner, app, seeded_entry(golden, runner, app), true);
    let answer = finish_availability(&stage.check, |path| {
        path.strip_prefix("{root}/")
            .is_some_and(|relative| tree.iter().any(|entry| entry == relative))
    });
    assert_eq!(golden["reply"]["value"], json!(answer), "{id}: the answer");
    let mut lines = stage.logs.clone();
    if let Some(failure) = enrichment_failure(golden, runner, app) {
        lines.push(steam_enrich_failed_line(app, &failure));
    }
    assert_logs(id, golden, &lines);
    // The only call a recording made was the Steam enrichment, held to its trigger by `check_steam_enrichment`.
    assert!(
        recorded_calls(golden)
            .iter()
            .all(|(channel, _)| channel == "steamlaunch_enrich"),
        "{id}: the calls"
    );
}

#[test]
fn every_is_game_available_golden_replays() {
    let cases = load_channel("isGameAvailable");
    assert!(
        cases.len() >= IS_GAME_AVAILABLE_FLOOR,
        "only {} isGameAvailable goldens, the floor is {IS_GAME_AVAILABLE_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        replay_is_game_available(id, golden);
    }
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases
                .iter()
                .any(|(_, g)| g["runner"] == runner && g["reply"]["value"] == true),
            "{runner} has no available golden"
        );
        assert!(
            cases
                .iter()
                .any(|(_, g)| g["runner"] == runner && g["reply"]["value"] == false),
            "{runner} has no not-available golden"
        );
    }
}

fn replay_change_install_path(id: &str, golden: &Value, delta: bool) {
    let runner = text(golden, "runner");
    let args = &golden["args"][0];
    let app = text(args, "appName");
    let path = text(args, "path");
    let call = change_install_path_op(runner, app, path);
    let expected_calls: Vec<(String, Value)> = call
        .iter()
        .map(|(op, args)| (op.to_string(), Value::Array(args.clone())))
        .collect();
    // Quick 261227-hqf gave GOG its op, which the recording of `gog-not-routed` does not have: it recorded no call.
    let new_gog_op = delta && runner == "gog";
    if new_gog_op {
        assert!(recorded_calls(golden).is_empty(), "{id}: the recording");
        assert_eq!(
            expected_calls,
            [("gog_change_install_path".to_string(), json!([app, path]))],
            "{id}: the calls"
        );
    } else {
        assert_eq!(recorded_calls(golden), expected_calls, "{id}: the calls");
    }

    let moved = call.is_some();
    let answer = call.map(|(op, _)| {
        if new_gog_op {
            Ok(Value::Null)
        } else {
            scripted_op(golden, op)
        }
    });
    let shaped = shape_change_install_path(runner, answer);
    assert_eq!(shaped.reply, recorded_reply(golden), "{id}: the reply");

    if !delta {
        assert_logs(id, golden, &shaped.logs);
        return;
    }
    // The TypeScript wrote `Finished changing install path of <app> to <path>.` for every runner, the renderer's app name and path in it,
    // even a runner that changed nothing. Rust writes a `Finished` line only for a runner that moved the path, names the runner, and
    // never the app or the path; a runner that changed nothing says so instead. The difference holds when the recorded lines without the
    // old line equal ours without the new one (Steam, which wrote nothing else, now writes its one `not supported` line).
    let recorded = golden_logs(golden);
    let is_old =
        |line: &(String, String, String)| line.2.starts_with("Finished changing install path of ");
    assert_eq!(
        recorded.iter().filter(|line| is_old(line)).count(),
        1,
        "{id}: the recording wrote the old line"
    );
    let recorded_rest: Vec<_> = recorded
        .iter()
        .filter(|line| !is_old(line))
        .cloned()
        .collect();
    let ours = logs_of(&shaped.logs);
    let is_new = |line: &(String, String, String)| {
        line.2
            .starts_with("Finished changing the install path of a ")
    };
    let ours_new: Vec<_> = ours.iter().filter(|line| is_new(line)).collect();
    let ours_rest: Vec<_> = ours.iter().filter(|line| !is_new(line)).cloned().collect();
    if new_gog_op {
        // The recording's other line is the warning that GOG had no op; Rust now writes the one `Finished` line.
        assert_eq!(
            recorded_rest,
            [(
                "warning".to_string(),
                "Gog".to_string(),
                "changeGameInstallPath is not routed to Rust for GOG".to_string()
            )],
            "{id}: the recording's warning"
        );
        assert_eq!(ours_new.len(), 1, "{id}: the new Finished line");
        assert!(ours_rest.is_empty(), "{id}: no other line");
    } else if moved {
        assert_eq!(ours_new.len(), 1, "{id}: the new Finished line");
        assert!(
            !ours_new[0].2.contains(app) && !ours_new[0].2.contains(path),
            "{id}: the line names neither the app nor the path"
        );
        assert_eq!(ours_rest, recorded_rest, "{id}: the other lines");
    } else {
        assert!(
            ours_new.is_empty(),
            "{id}: a runner that moved nothing writes no Finished line"
        );
        if runner == "steam" {
            assert!(recorded_rest.is_empty(), "{id}: Steam wrote nothing else");
            assert_eq!(ours_rest.len(), 1, "{id}: Steam says it is not supported");
        } else {
            assert_eq!(ours_rest, recorded_rest, "{id}: the warning");
        }
    }
    for line in &ours {
        assert!(
            !line.2.contains(path) && !line.2.contains(app),
            "{id}: no line names the app or the path"
        );
    }
}

#[test]
fn every_change_install_path_golden_replays() {
    let deltas = load_deltas();
    let cases = load_channel("changeInstallPath");
    assert!(
        cases.len() >= CHANGE_INSTALL_PATH_FLOOR,
        "only {} changeInstallPath goldens, the floor is {CHANGE_INSTALL_PATH_FLOOR}",
        cases.len()
    );
    let mut deltas_seen = 0;
    for (id, golden) in &cases {
        let delta = deltas.contains_key(&format!("changeInstallPath/{id}"));
        deltas_seen += usize::from(delta);
        replay_change_install_path(id, golden, delta);
    }
    // Every case that logged the old line is a delta; the two rejections wrote nothing and are not.
    assert_eq!(deltas_seen, 5);
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner),
            "{runner} has no changeInstallPath golden"
        );
    }
}

fn replay_pinned_status(id: &str, golden: &Value) {
    let runner = text(golden, "runner");
    let args = golden["args"].as_array().unwrap();
    let app = args[0].as_str().unwrap();
    let status = args[2].as_bool().unwrap();
    let call = pinned_status_op(runner, app, status);
    let expected_calls: Vec<(String, Value)> = call
        .iter()
        .map(|(op, args)| (op.to_string(), Value::Array(args.clone())))
        .collect();
    assert_eq!(recorded_calls(golden), expected_calls, "{id}: the calls");
    let answer = call.map(|(op, _)| scripted_op(golden, op));
    let logs = shape_pinned_status(runner, app, answer);
    assert_eq!(
        golden["reply"]["value"],
        Value::Null,
        "{id}: a send answers nothing"
    );
    assert_logs(id, golden, &logs);
}

#[test]
fn every_pinned_status_golden_replays() {
    let cases = load_channel("changeGameVersionPinnedStatus");
    assert!(
        cases.len() >= PINNED_STATUS_FLOOR,
        "only {} changeGameVersionPinnedStatus goldens, the floor is {PINNED_STATUS_FLOOR}",
        cases.len()
    );
    for (id, golden) in &cases {
        replay_pinned_status(id, golden);
    }
    for runner in ["legendary", "gog", "nile", "sideload", "steam"] {
        assert!(
            cases.iter().any(|(_, g)| g["runner"] == runner),
            "{runner} has no pinned-status golden"
        );
    }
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
