//! The settings writer against the TS goldens (98.1-01): `golden/settings_write` holds, per case, the
//! settings documents before a write by the real TypeScript, the call, the documents after it and what
//! was reported.
//!
//! Every replayed case lays the `before` documents down in a fake profile, makes the same call on
//! `gamelib_engine::settings_write` through the StoreHost, and compares the documents on disk as parsed
//! JSON with `after`, after the profile roots are turned back into `<HOME>`.
//!
//! A game's writes deliberately differ from the TS (D-981-01: only the keys the user set are stored), so
//! every `game-` and `config-` case is named in `deltas.json`, must still differ from the TS golden, and is
//! held to the stated set-keys shape instead. A delta that no longer differs fails.
//!
//! A `refuse-` case is a call the renderer's guards in the TS dropped. The writer answers a refusal and
//! leaves every document byte for byte. The one the TS wrote part of is a named delta.
//!
//! A `fresh-` case is the boot's first `config.json` (98.1-04), replayed on `write_fresh_profile`. A
//! `first-load-` case was a game load resetting a game while there was no global document: Rust writes
//! the global document before any TS runs, so it no longer arises. Each is a named delta, and the boot's
//! writes are held to leave every game document as it was. A `resync-` case is the boot's
//! `store/config.json` mirror resync, replayed on `resync_settings_mirror`.
//!
//! The `hook-` cases are the launch funnel's write-back of the Wine it chose (98.1-08), replayed on
//! `write_wine_versions`: the global write is the TS's, the game's is a named set-keys delta.
//!
//! The recordings were made while the `disableUMU` setting existed (quick 261227-k0y). It is removed from each
//! case's `after.config` and `after.storeConfig` and from what the replay reads back of `config.json` and the
//! mirror (an existing mirror keeps the stale key, so both sides need it). `before` and the game documents are
//! as recorded.
//!
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar, and a
//! replay that read no case fails. POSIX only, as the TS oracle's replays are.
#![cfg(unix)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{check_floor, drop_retired, fixtures, read_json, Profile};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform, WineInstallationView};
use gamelib_engine::settings_write::{
    check_setting, resync_settings_mirror, set_setting, write_fresh_profile, write_game_config,
    write_wine_versions, WriteRefusal,
};
use gamelib_store::host::StoreHost;
use serde_json::{json, Map, Value};

/// `golden/settings_write` holds at least this many cases; a later edit may raise it, never lower it.
const CASE_FLOOR: usize = 34;

/// The families this file replays.
const REPLAYED: [&str; 8] = [
    "global-",
    "game-",
    "config-",
    "refuse-",
    "fresh-",
    "first-load-",
    "resync-",
    "hook-",
];

fn golden_dir() -> PathBuf {
    fixtures().join("golden/settings_write")
}

/// Every case, by id (the file name is the id).
fn cases() -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(golden_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        let mut case = read_json(&path);
        let id = case["case"].as_str().unwrap().to_string();
        assert_eq!(name, format!("{id}.json"), "file name is not the case id");
        for document in ["config", "storeConfig"] {
            if let Some(recorded) = case.get_mut("after").and_then(|a| a.get_mut(document)) {
                drop_retired(recorded);
            }
        }
        out.insert(id, case);
    }
    out
}

/// `deltas.json`: case id -> why Rust writes something else than the TS did. Absent: none.
fn deltas() -> BTreeMap<String, String> {
    let path = golden_dir().join("deltas.json");
    if !path.exists() {
        return BTreeMap::new();
    }
    read_json(&path)
        .as_object()
        .expect("deltas.json is an object")
        .iter()
        .map(|(id, text)| {
            (
                id.clone(),
                text.as_str().expect("a delta is text").to_string(),
            )
        })
        .collect()
}

fn check_manifest(found: usize, manifest: &Value, floor: usize) -> Result<(), String> {
    check_floor("settings_write cases", found, floor)?;
    let count = manifest["count"].as_u64().unwrap_or(0) as usize;
    if count != found {
        return Err(format!("MANIFEST count {count} != {found} cases"));
    }
    if (manifest["floor"].as_u64().unwrap_or(0) as usize) < floor {
        return Err(format!("MANIFEST floor is below {floor}"));
    }
    Ok(())
}

#[test]
fn the_manifest_holds_the_floor_and_one_file_per_case() {
    let manifest = read_json(&golden_dir().join("MANIFEST.json"));
    check_manifest(cases().len(), &manifest, CASE_FLOOR).unwrap();
}

#[test]
fn an_empty_case_list_fails_the_manifest_guard() {
    let manifest = read_json(&golden_dir().join("MANIFEST.json"));
    assert!(check_manifest(0, &manifest, CASE_FLOOR).is_err());
    assert!(check_floor("settings_write cases", CASE_FLOOR - 1, CASE_FLOOR).is_err());
}

fn platform_of(case: &Value) -> Platform {
    match case["platform"].as_str() {
        Some("linux") => Platform::Linux,
        Some("windows") => Platform::Windows,
        Some("mac") => Platform::Mac,
        other => panic!("unknown platform {other:?}"),
    }
}

/// Writes `value` as the document at `path` the way the shell does: two-space JSON, no trailing newline.
fn write_doc(path: &Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

/// A case laid down in a fake profile, with the context the writer is handed.
struct Replay {
    profile: Profile,
    ctx: EngineCtx,
    facts: SettingsFacts,
}

impl Replay {
    fn new(case: &Value) -> Replay {
        let profile = Profile::new();
        let before = profile.expand_value(&case["before"]);
        if !before["config"].is_null() {
            write_doc(&profile.app_folder.join("config.json"), &before["config"]);
        }
        if !before["storeConfig"].is_null() {
            write_doc(
                &profile.user_data.join("store").join("config.json"),
                &before["storeConfig"],
            );
        }
        for (app, doc) in before["games"].as_object().unwrap() {
            write_doc(&game_path(&profile, app), doc);
        }
        let paths = EnginePaths {
            app_folder: profile.app_folder.clone(),
            user_data: profile.user_data.clone(),
            tools_path: profile.tools.clone(),
            user_home: profile.root().to_path_buf(),
            temp: profile.root().join("tmp"),
        };
        let wine = case["defaultWine"].clone();
        let ctx = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            platform_of(case),
            paths,
            Shutdown::new(),
        )
        .with_default_wine(Arc::new(move || {
            if wine.is_null() {
                None
            } else {
                serde_json::from_value::<WineInstallationView>(wine.clone()).ok()
            }
        }));
        Replay {
            profile,
            ctx,
            facts: SettingsFacts::default(),
        }
    }

    /// The JSON at `path` with the profile roots as placeholders; `Null` when there is no file.
    fn read(&self, path: &Path) -> Value {
        if !path.exists() {
            return Value::Null;
        }
        self.profile.normalise(read_json(path))
    }

    fn config(&self) -> Value {
        let mut config = self.read(&self.profile.app_folder.join("config.json"));
        drop_retired(&mut config);
        config
    }

    fn mirror(&self) -> Value {
        let mut mirror = self.read(&self.profile.user_data.join("store").join("config.json"))
            ["settings"]
            .clone();
        drop_retired(&mut mirror);
        mirror
    }

    fn game(&self, app: &str) -> Value {
        self.read(&game_path(&self.profile, app))
    }

    /// The names of the documents under `GamesConfig/`.
    fn game_documents(&self) -> BTreeSet<String> {
        std::fs::read_dir(self.profile.app_folder.join("GamesConfig"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json").map(str::to_string)
            })
            .collect()
    }
}

fn game_path(profile: &Profile, app: &str) -> PathBuf {
    profile
        .app_folder
        .join("GamesConfig")
        .join(format!("{app}.json"))
}

/// The cases whose calls are all `setSetting` on the global document.
fn is_global_case(case: &Value) -> bool {
    let calls = case["calls"].as_array().unwrap();
    !calls.is_empty()
        && calls
            .iter()
            .all(|call| call["op"] == "setSetting" && call["appName"] == "default")
}

#[test]
fn a_global_set_setting_writes_what_the_ts_wrote() {
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("global-") {
            continue;
        }
        assert!(is_global_case(&case), "{id}: not a global setSetting case");
        replayed += 1;
        let replay = Replay::new(&case);
        let mut events = Vec::new();
        for call in case["calls"].as_array().unwrap() {
            let value = call.get("value").map(|v| replay.profile.expand_value(v));
            let key = call["key"].as_str().unwrap();
            match set_setting(&replay.ctx, &replay.facts, "default", key, value.as_ref()) {
                Ok(written) => events.push(replay.profile.normalise(json!({
                    "key": written.key,
                    "oldValue": written.old,
                    "newValue": written.new,
                }))),
                Err(refusal) => failures.push(format!("{id}: refused: {refusal:?}")),
            }
        }
        let want = &case["after"];
        if replay.config() != want["config"] {
            failures.push(format!(
                "{id}: config.json: golden {}, replay {}",
                want["config"],
                replay.config()
            ));
        }
        if replay.mirror() != want["storeConfig"]["settings"] {
            failures.push(format!(
                "{id}: mirror: golden {}, replay {}",
                want["storeConfig"]["settings"],
                replay.mirror()
            ));
        }
        if Value::Array(events.clone()) != case["events"] {
            failures.push(format!(
                "{id}: reported change: golden {}, replay {events:?}",
                case["events"]
            ));
        }
    }
    assert!(replayed >= 6, "only {replayed} global cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The keys a game case's calls write, with their values; `None` removes the key.
fn written_keys(case: &Value) -> BTreeMap<String, Option<Value>> {
    let mut written = BTreeMap::new();
    for call in case["calls"].as_array().unwrap() {
        if call["op"] == "writeConfig" {
            for (key, value) in call["config"].as_object().unwrap() {
                written.insert(key.clone(), Some(value.clone()));
            }
        } else {
            written.insert(
                call["key"].as_str().unwrap().to_string(),
                call.get("value").cloned(),
            );
        }
    }
    written
}

/// The D-981-01 shape: the stored entry with the written keys, and nothing inherited. A case that writes
/// no key leaves the document as it was.
fn set_keys_document(case: &Value, app: &str) -> Value {
    let before = &case["before"]["games"][app];
    let written = written_keys(case);
    if written.is_empty() {
        return before.clone();
    }
    let mut entry = before[app].as_object().cloned().unwrap_or_default();
    for (key, value) in written {
        match value {
            Some(value) => entry.insert(key, value),
            None => entry.remove(&key),
        };
    }
    let mut document = Map::new();
    document.insert(app.to_string(), Value::Object(entry));
    document.insert("version".to_string(), json!("v2"));
    Value::Object(document)
}

/// What a game case's replay must hold, whichever writer made it.
fn check_set_keys(
    id: &str,
    case: &Value,
    replay: &Replay,
    deltas: &BTreeMap<String, String>,
) -> Vec<String> {
    let app = case["calls"][0]["appName"].as_str().unwrap();
    let mut failures = Vec::new();
    let want = set_keys_document(case, app);
    let got = replay.game(app);
    if got != want {
        failures.push(format!("{id}: want {want}, replay {got}"));
    }
    if got == case["after"]["games"][app] {
        failures.push(format!(
            "{id}: matches the TS golden, so its delta is stale"
        ));
    }
    if !deltas
        .get(id)
        .is_some_and(|reason| reason.starts_with("D-981-01: "))
    {
        failures.push(format!("{id}: no D-981-01 delta names this difference"));
    }
    // A game's write touches no other document.
    let before = &case["before"];
    if replay.config() != before["config"] {
        failures.push(format!("{id}: config.json changed"));
    }
    if replay.mirror() != before["storeConfig"]["settings"] {
        failures.push(format!("{id}: the settings mirror changed"));
    }
    let mut documents: BTreeSet<String> = before["games"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    documents.insert(app.to_string());
    if replay.game_documents() != documents {
        failures.push(format!(
            "{id}: the game documents are {:?}",
            replay.game_documents()
        ));
    }
    failures
}

#[test]
fn a_per_game_set_setting_stores_only_the_keys_set() {
    let deltas = deltas();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("game-") {
            continue;
        }
        replayed += 1;
        let replay = Replay::new(&case);
        for call in case["calls"].as_array().unwrap() {
            assert_eq!(call["op"], "setSetting", "{id}");
            let value = call.get("value").map(|v| replay.profile.expand_value(v));
            let app = call["appName"].as_str().unwrap();
            let key = call["key"].as_str().unwrap();
            if let Err(refusal) = set_setting(&replay.ctx, &replay.facts, app, key, value.as_ref())
            {
                failures.push(format!("{id}: refused: {refusal:?}"));
            }
        }
        failures.extend(check_set_keys(&id, &case, &replay, &deltas));
    }
    assert!(replayed >= 5, "only {replayed} game cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_per_game_write_config_merges_the_payload_into_the_stored_entry() {
    let deltas = deltas();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("config-") {
            continue;
        }
        replayed += 1;
        let replay = Replay::new(&case);
        for call in case["calls"].as_array().unwrap() {
            assert_eq!(call["op"], "writeConfig", "{id}");
            let payload = replay.profile.expand_value(&call["config"]);
            let payload = payload.as_object().unwrap();
            let app = call["appName"].as_str().unwrap();
            let document = game_path(&replay.profile, app);
            let bytes = std::fs::read(&document).ok();
            if let Err(refusal) = write_game_config(&replay.ctx, app, payload) {
                failures.push(format!("{id}: refused with {refusal:?}"));
            }
            if payload.is_empty() && std::fs::read(&document).ok() != bytes {
                failures.push(format!("{id}: an empty payload wrote the document"));
            }
        }
        failures.extend(check_set_keys(&id, &case, &replay, &deltas));
    }
    assert!(replayed >= 3, "only {replayed} config cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The bytes of every file under `dir`, by path.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    out
}

/// The answer of one recorded call: the refusal, or `None` when the writer accepted it.
fn refusal_of(replay: &Replay, call: &Value) -> Option<WriteRefusal> {
    let app = call["appName"].as_str().unwrap();
    if call["op"] == "writeConfig" {
        let payload = call["config"].as_object().unwrap();
        write_game_config(&replay.ctx, app, payload).err()
    } else {
        let key = call["key"].as_str().unwrap();
        set_setting(&replay.ctx, &replay.facts, app, key, call.get("value")).err()
    }
}

#[test]
fn a_call_the_ts_guards_dropped_is_refused_and_writes_nothing() {
    let deltas = deltas();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("refuse-") {
            continue;
        }
        replayed += 1;
        let replay = Replay::new(&case);
        let before = tree(replay.profile.root());
        for call in case["calls"].as_array().unwrap() {
            let app = call["appName"].as_str().unwrap();
            let want = if gamelib_store::host::plain_segment(app) {
                WriteRefusal::BadEngineOverride
            } else {
                WriteRefusal::BadAppName
            };
            let got = refusal_of(&replay, call);
            if got != Some(want) {
                failures.push(format!("{id}: want {want:?}, answered {got:?}"));
            }
        }
        if tree(replay.profile.root()) != before {
            failures.push(format!("{id}: a refused call changed a file"));
        }
        // The TS either wrote nothing, or its write is a named delta.
        let ts_wrote = case["after"] != case["before"];
        if ts_wrote != deltas.contains_key(&id) {
            failures.push(format!(
                "{id}: the TS wrote: {ts_wrote}, a delta names it: {}",
                deltas.contains_key(&id)
            ));
        }
    }
    assert!(replayed >= 8, "only {replayed} refuse cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_fresh_profile_gets_the_factory_defaults_the_ts_wrote() {
    let mut platforms = BTreeSet::new();
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("fresh-") {
            continue;
        }
        assert_eq!(case["calls"][0]["op"], "freshProfile", "{id}");
        assert!(case["before"]["config"].is_null(), "{id}");
        platforms.insert(case["platform"].as_str().unwrap().to_string());
        let replay = Replay::new(&case);
        let written = write_fresh_profile(&replay.ctx, &replay.facts);
        if written != Ok(true) {
            failures.push(format!("{id}: answered {written:?}, want Ok(true)"));
        }
        let want = &case["after"];
        if replay.config() != want["config"] {
            failures.push(format!(
                "{id}: config.json: golden {}, replay {}",
                want["config"],
                replay.config()
            ));
        }
        // The mirror is the resync's write, and no game is touched.
        if !replay.mirror().is_null() || !replay.game_documents().is_empty() {
            failures.push(format!("{id}: more than config.json was written"));
        }
        let bytes = tree(replay.profile.root());
        let again = write_fresh_profile(&replay.ctx, &replay.facts);
        if again != Ok(false) || tree(replay.profile.root()) != bytes {
            failures.push(format!("{id}: a second boot wrote again: {again:?}"));
        }
    }
    assert_eq!(
        platforms.into_iter().collect::<Vec<_>>(),
        ["linux", "mac", "windows"]
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_first_game_load_no_longer_resets_a_game_because_the_boot_wrote_the_global_document() {
    let deltas = deltas();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("first-load-") {
            continue;
        }
        replayed += 1;
        if !deltas
            .get(&id)
            .is_some_and(|reason| reason.starts_with("no longer arises: "))
        {
            failures.push(format!("{id}: no delta says it no longer arises"));
        }
        let replay = Replay::new(&case);
        if write_fresh_profile(&replay.ctx, &replay.facts) != Ok(true) {
            failures.push(format!("{id}: the boot did not write config.json"));
        }
        let mut games = Map::new();
        for app in replay.game_documents() {
            games.insert(app.clone(), replay.game(&app));
        }
        let games = Value::Object(games);
        if games != case["before"]["games"] {
            failures.push(format!("{id}: a game document changed: {games}"));
        }
        if games == case["after"]["games"] {
            failures.push(format!(
                "{id}: matches the TS golden, so its delta is stale"
            ));
        }
    }
    assert!(
        replayed >= 2,
        "only {replayed} first-load cases were replayed"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_mirror_resync_leaves_the_store_the_ts_left() {
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("resync-") {
            continue;
        }
        assert_eq!(case["calls"][0]["op"], "resyncMirror", "{id}");
        replayed += 1;
        let replay = Replay::new(&case);
        let path = replay.profile.user_data.join("store").join("config.json");
        let stamp = |path: &Path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
                .zip(std::fs::read(path).ok())
        };
        let held = stamp(&path);
        // The TS wrote the mirror exactly when it reported a write.
        let want = !case["writes"].as_array().unwrap().is_empty();
        let written = resync_settings_mirror(&replay.ctx, &replay.facts);
        if written != Ok(want) {
            failures.push(format!("{id}: answered {written:?}, want Ok({want})"));
        }
        if !want && stamp(&path) != held {
            failures.push(format!("{id}: an agreeing mirror was written"));
        }
        let after = &case["after"];
        if replay.mirror() != after["storeConfig"]["settings"] {
            failures.push(format!(
                "{id}: mirror: golden {}, replay {}",
                after["storeConfig"]["settings"],
                replay.mirror()
            ));
        }
        if replay.config() != after["config"] || !replay.game_documents().is_empty() {
            failures.push(format!("{id}: more than the mirror was written"));
        }
        let held = stamp(&path);
        let again = resync_settings_mirror(&replay.ctx, &replay.facts);
        if again != Ok(false) || stamp(&path) != held {
            failures.push(format!("{id}: a second resync wrote again: {again:?}"));
        }
    }
    assert!(replayed >= 3, "only {replayed} resync cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The two `wineVersion` values a hook case's one call carries.
fn hook_wines(replay: &Replay, case: &Value) -> (Option<Value>, Option<Value>) {
    let call = &case["calls"][0];
    assert_eq!(call["op"], "wineSettingsWrite");
    let wine = |side: &str| call.get(side).map(|v| replay.profile.expand_value(v));
    (wine("global"), wine("game"))
}

#[test]
fn the_launch_hooks_wine_write_is_the_ts_one_with_only_wine_version_for_the_game() {
    let deltas = deltas();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in cases() {
        if !id.starts_with("hook-") {
            continue;
        }
        replayed += 1;
        let replay = Replay::new(&case);
        let before = tree(replay.profile.root());
        let app = case["calls"][0]["appName"].as_str().unwrap();
        let (global, game) = hook_wines(&replay, &case);
        let written = write_wine_versions(
            &replay.ctx,
            &replay.facts,
            app,
            global.as_ref(),
            game.as_ref(),
        );
        if id == "hook-refused-wine" {
            // One refused value refuses both, the good global one too.
            if written != Err(WriteRefusal::BadValue) {
                failures.push(format!("{id}: answered {written:?}"));
            }
            if tree(replay.profile.root()) != before {
                failures.push(format!("{id}: a refused write changed a file"));
            }
            continue;
        }
        if written != Ok(()) {
            failures.push(format!("{id}: answered {written:?}"));
        }
        let after = &case["after"];
        if replay.config() != after["config"] {
            failures.push(format!(
                "{id}: config.json: golden {}, replay {}",
                after["config"],
                replay.config()
            ));
        }
        if replay.mirror() != after["storeConfig"]["settings"] {
            failures.push(format!(
                "{id}: mirror: golden {}, replay {}",
                after["storeConfig"]["settings"],
                replay.mirror()
            ));
        }
        let Some(game) = game else {
            if replay.game(app) != after["games"][app] {
                failures.push(format!("{id}: the game document changed"));
            }
            continue;
        };
        let mut entry = case["before"]["games"][app][app].clone();
        entry["wineVersion"] = game;
        let got = replay.game(app);
        if got[app] != entry {
            failures.push(format!("{id}: want {entry}, replay {got}"));
        }
        if got == after["games"][app] {
            failures.push(format!(
                "{id}: matches the TS golden, so its delta is stale"
            ));
        }
        if !deltas
            .get(&id)
            .is_some_and(|reason| reason.starts_with("D-981-01: "))
        {
            failures.push(format!("{id}: no D-981-01 delta names this difference"));
        }
    }
    assert!(replayed >= 4, "only {replayed} hook cases were replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The global write comes first (the default wine was set when it was downloaded), so it stands when
/// the game's write then fails.
#[test]
fn the_launch_hook_writes_the_global_wine_before_the_games() {
    let case = &cases()["hook-both-wines"];
    let replay = Replay::new(case);
    let app = case["calls"][0]["appName"].as_str().unwrap();
    let document = game_path(&replay.profile, app);
    std::fs::remove_file(&document).unwrap();
    std::fs::create_dir(&document).unwrap();
    let (global, game) = hook_wines(&replay, case);
    let written = write_wine_versions(
        &replay.ctx,
        &replay.facts,
        app,
        global.as_ref(),
        game.as_ref(),
    );
    assert_eq!(written, Err(WriteRefusal::Io));
    assert_eq!(
        replay.config()["defaultSettings"]["wineVersion"],
        global.unwrap()
    );
}

/// `check_setting` is the validation half of `set_setting`: it answers what a write would, and writes
/// nothing.
#[test]
fn check_setting_refuses_what_set_setting_would_refuse() {
    let wine = json!({"bin": "/w/wine", "name": "Wine", "type": "wine"});
    assert_eq!(check_setting("app-a", "wineVersion", Some(&wine)), Ok(()));
    assert_eq!(check_setting("default", "wineVersion", Some(&wine)), Ok(()));
    assert_eq!(
        check_setting("app-a", "wineVersion", Some(&json!("Wine"))),
        Err(WriteRefusal::BadValue)
    );
    assert_eq!(
        check_setting("../up", "wineVersion", Some(&wine)),
        Err(WriteRefusal::BadAppName)
    );
    assert_eq!(
        check_setting("app-a", "noSuchKey", Some(&wine)),
        Err(WriteRefusal::UnknownKey)
    );
}

#[test]
fn every_case_is_replayed_here() {
    for id in cases().keys() {
        assert!(
            REPLAYED.iter().any(|family| id.starts_with(family)),
            "{id}: not one known family"
        );
    }
}

#[test]
fn every_delta_names_an_existing_case() {
    let all = cases();
    for id in deltas().keys() {
        assert!(
            all.contains_key(id),
            "{id}: a delta must name an existing case"
        );
    }
}
