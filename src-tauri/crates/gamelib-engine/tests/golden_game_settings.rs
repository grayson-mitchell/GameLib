//! The per-game settings merge against the TS goldens (91.1-03 recorded them, 91.1-07 ports them; D-24):
//! `golden/game_settings` holds one case per platform and behaviour of `GlobalConfig.getFactoryDefaults()`,
//! `GlobalConfig.getSettings()` and `GameConfig.getSettings()`.
//!
//! Every case replays over a fake HOME laid out as the oracle's profile, with the case's documents
//! written first and read back through the StoreHost (the engine's only reader). The three answers are
//! compared to the golden's `factoryDefaults`, `globalSettings` and `gameSettings` after the profile
//! roots are turned back into `<HOME>`.
//!
//! Which document is seeded: a plain case seeds what the oracle seeded (`seed`); a case that called
//! `setSetting` seeds what the flush put in the file (`stored`), because Rust reads files, never the TS
//! in-memory cache. The `after-set-setting` goldens are what that cache answered, so they may differ;
//! each difference is named in `deltas.json` (id -> text) and the Rust answer is then held to the
//! `fresh-from-file` sibling's golden. A delta that no longer differs fails, as does a difference with
//! no delta.
//!
//! The recorded answers still hold the retired `disableUMU` setting (quick 261227-k0y); [`golden`] removes it
//! from them, and from nothing else, so a reader that still answered the key fails.
//!
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar, and a
//! replay that read no case fails. POSIX only, as the TS oracle's replays are.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use common::{check_floor, drop_retired, fixtures, read_json, Profile};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{
    factory_defaults, game_settings, global_settings_merged, SettingsFacts,
};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform, WineInstallationView};
use gamelib_engine::settings_write::{set_setting, WriteRefusal};
use gamelib_store::host::StoreHost;
use gamelib_store::migrate::strip::accepts;
use gamelib_store::schema::schemas;
use serde_json::{Map, Value};

/// `golden/game_settings` holds 28 cases; a later edit may raise this, never lower it.
const CASE_FLOOR: usize = 28;

/// The app every case reads (`APP` in the oracle).
const APP: &str = "oracle-app";

fn golden_dir() -> PathBuf {
    fixtures().join("golden/game_settings")
}

/// Every case of the slice, by id (the file name is the id).
fn cases() -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(golden_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        let case = read_json(&path);
        let id = case["case"].as_str().unwrap().to_string();
        assert_eq!(name, format!("{id}.json"), "file name is not the case id");
        out.insert(id, case);
    }
    out
}

/// `deltas.json`: case id -> why Rust answers differently from the TS cache. Absent: none.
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
    check_floor("game_settings cases", found, floor)?;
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
    assert!(check_floor("game_settings cases", CASE_FLOOR - 1, CASE_FLOOR).is_err());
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
fn write_doc(path: &std::path::Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

struct Answers {
    factory: Value,
    global: Value,
    game: Value,
}

/// Replays one case over a new fake profile and answers the three settings, placeholders restored.
fn replay(case: &Value) -> Answers {
    let profile = Profile::new();
    // A case that seeded a global document (or called `setSetting`, which wrote one) is replayed over the
    // document the TS flushed and read back (`stored`); a case that seeded none keeps none, the empty edge.
    // The TS creates none there either since 98.1-04: the boot writes a fresh profile's, in Rust.
    let seeded = !case["seed"]["globalDoc"].is_null() || !case["seed"]["setSetting"].is_null();
    let global_doc = if seeded {
        &case["stored"]["globalDoc"]
    } else {
        &Value::Null
    };
    if !global_doc.is_null() {
        write_doc(&profile.app_folder.join("config.json"), global_doc);
    }
    let game_doc = &case["stored"]["gameDoc"];
    if !game_doc.is_null() {
        write_doc(
            &profile
                .app_folder
                .join("GamesConfig")
                .join(format!("{APP}.json")),
            game_doc,
        );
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
    let facts = SettingsFacts {
        is_flatpak: case["flatpak"].as_bool().unwrap_or(false),
        steam_root_default: None,
        program_files_x86: None,
    };
    let as_value = |map: Map<String, Value>| profile.normalise(Value::Object(map));
    Answers {
        factory: as_value(factory_defaults(&ctx, &facts)),
        global: as_value(global_settings_merged(&ctx, &facts)),
        game: as_value(game_settings(&ctx, &facts, APP)),
    }
}

/// The golden answers of a case, without the retired setting.
fn golden(case: &Value) -> Answers {
    let answer = |key: &str| {
        let mut value = case[key].clone();
        drop_retired(&mut value);
        value
    };
    Answers {
        factory: answer("factoryDefaults"),
        global: answer("globalSettings"),
        game: answer("gameSettings"),
    }
}

/// The keys two settings objects answer differently, with both values.
fn key_differences(want: &Value, got: &Value) -> String {
    let (empty, w, g) = (Map::new(), want.as_object(), got.as_object());
    let (w, g) = (w.unwrap_or(&empty), g.unwrap_or(&empty));
    let mut keys: Vec<&String> = w.keys().chain(g.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|key| w.get(*key) != g.get(*key))
        .map(|key| format!("{key}: golden {:?}, replay {:?}", w.get(key), g.get(key)))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The keys any of the three answers differ on.
fn differing_keys(want: &Answers, got: &Answers) -> Vec<String> {
    let mut out = Vec::new();
    for (w, g) in [
        (&want.factory, &got.factory),
        (&want.global, &got.global),
        (&want.game, &got.game),
    ] {
        let (empty, w, g) = (Map::new(), w.as_object(), g.as_object());
        let (w, g) = (w.unwrap_or(&empty), g.unwrap_or(&empty));
        for key in w.keys().chain(g.keys()) {
            if w.get(key) != g.get(key) && !out.contains(key) {
                out.push(key.clone());
            }
        }
    }
    out
}

/// The first difference of three answers, named; `None` when all agree.
fn compare(want: &Answers, got: &Answers) -> Option<String> {
    for (name, w, g) in [
        ("factoryDefaults", &want.factory, &got.factory),
        ("globalSettings", &want.global, &got.global),
        ("gameSettings", &want.game, &got.game),
    ] {
        if w != g {
            return Some(format!("{name}: {}", key_differences(w, g)));
        }
    }
    None
}

#[test]
fn every_fresh_from_file_case_answers_what_the_ts_answered() {
    let all = cases();
    check_floor("game_settings cases", all.len(), CASE_FLOOR).unwrap();
    let mut replayed = 0;
    let mut failures = Vec::new();
    for (id, case) in &all {
        if case["step"] == "after-set-setting" {
            continue;
        }
        replayed += 1;
        if let Some(diff) = compare(&golden(case), &replay(case)) {
            failures.push(format!("{id}: {diff}"));
        }
    }
    assert!(replayed > 0, "no case was replayed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The id of the `fresh-from-file` case that shares an `after-set-setting` case's seed.
fn fresh_sibling(id: &str) -> String {
    id.replace("--after-set-setting", "--fresh-from-file")
}

#[test]
fn every_after_set_setting_case_is_a_named_delta_held_to_its_fresh_sibling() {
    let all = cases();
    let deltas = deltas();
    let mut cached = 0;
    let mut failures = Vec::new();
    for (id, case) in &all {
        if case["step"] != "after-set-setting" {
            continue;
        }
        cached += 1;
        let sibling = &all[&fresh_sibling(id)];
        let got = replay(case);
        // Rust reads the flushed file: what a new process reads, the sibling's answer.
        if let Some(diff) = compare(&golden(sibling), &got) {
            failures.push(format!(
                "{id}: differs from its fresh-from-file sibling: {diff}"
            ));
        }
        // The TS answered from its cache: any difference from that must be named.
        match (compare(&golden(case), &got), deltas.get(id)) {
            (Some(_), None) => {
                failures.push(format!("{id}: differs from the TS cache with no delta"))
            }
            (None, Some(_)) => failures.push(format!("{id}: has a delta but matches the TS cache")),
            // The delta's text names every key that differs, so it cannot drift from the answers.
            (Some(_), Some(text)) => {
                for key in differing_keys(&golden(case), &got) {
                    if !text.contains(&format!("`{key}`")) {
                        failures.push(format!("{id}: the delta does not name `{key}`"));
                    }
                }
            }
            (None, None) => {}
        }
    }
    assert!(cached > 0, "no after-set-setting case was replayed");
    for id in deltas.keys() {
        if !id.contains("after-set-setting") || !all.contains_key(id) {
            failures.push(format!(
                "{id}: a delta must name an existing after-set-setting case"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T-91.1-12: a document that is not the shape the TS wrote answers defaults, never a panic. The TS
/// reads a game entry that is not an object as `{}` and an unreadable global document as no settings.
#[test]
fn a_malformed_document_answers_defaults() {
    let profile = Profile::new();
    write_doc(
        &profile.app_folder.join("config.json"),
        &serde_json::json!({ "defaultSettings": "not an object", "version": "v2" }),
    );
    write_doc(
        &profile
            .app_folder
            .join("GamesConfig")
            .join(format!("{APP}.json")),
        &serde_json::json!({ APP: ["not", "an", "object"], "version": "v2" }),
    );
    let ctx = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Linux,
        EnginePaths {
            app_folder: profile.app_folder.clone(),
            user_data: profile.user_data.clone(),
            tools_path: profile.tools.clone(),
            user_home: profile.root().to_path_buf(),
            temp: profile.root().join("tmp"),
        },
        Shutdown::new(),
    );
    let facts = SettingsFacts::default();
    let global = global_settings_merged(&ctx, &facts);
    assert_eq!(global["language"], "en");
    // A stored document with no `winePrefix` answers none (91.1-03 quirk 2); the game falls back to shared.
    assert!(!global.contains_key("winePrefix"));
    let game = game_settings(&ctx, &facts, APP);
    assert_eq!(game["language"], "");
    assert!(game["winePrefix"]
        .as_str()
        .is_some_and(|p| p.ends_with("Games/GameLib/Prefixes/shared")));
}

/// quick 261227-k0y: the retired `disableUMU` key is dropped by both readers, so a saved value reaches neither the
/// renderer nor a launch. A v2 document keeps unknown keys by design, and `runWineCommand` refuses settings the
/// strict `settings_game` schema does not declare, so a reader that still answered the key would break it.
#[test]
fn a_saved_retired_setting_is_dropped_when_read() {
    let profile = Profile::new();
    let global_path = profile.app_folder.join("config.json");
    write_doc(
        &global_path,
        &serde_json::json!({
            "defaultSettings": { "disableUMU": true, "nvidiaPrime": true },
            "version": "v2"
        }),
    );
    write_doc(
        &profile
            .app_folder
            .join("GamesConfig")
            .join(format!("{APP}.json")),
        &serde_json::json!({
            APP: { "disableUMU": true, "launcherArgs": "--stored" },
            "version": "v2"
        }),
    );
    let ctx_of = |profile: &Profile| {
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Linux,
            EnginePaths {
                app_folder: profile.app_folder.clone(),
                user_data: profile.user_data.clone(),
                tools_path: profile.tools.clone(),
                user_home: profile.root().to_path_buf(),
                temp: profile.root().join("tmp"),
            },
            Shutdown::new(),
        )
    };
    let ctx = ctx_of(&profile);
    let facts = SettingsFacts::default();

    let global = global_settings_merged(&ctx, &facts);
    assert!(!global.contains_key("disableUMU"), "global");
    assert_eq!(global["nvidiaPrime"], true);
    let game = game_settings(&ctx, &facts, APP);
    assert!(!game.contains_key("disableUMU"), "game");
    assert_eq!(game["launcherArgs"], "--stored");
    assert!(
        accepts(&schemas().settings_game, &Value::Object(game).into()),
        "the strict settings_game check of runWineCommand"
    );

    // Saving another setting still works, and the global write leaves the stale key behind.
    let yes = Value::Bool(true);
    set_setting(&ctx, &facts, "default", "showFps", Some(&yes)).expect("a global write");
    let stored = read_json(&global_path);
    assert_eq!(stored["defaultSettings"]["showFps"], true);
    assert_eq!(stored["defaultSettings"].get("disableUMU"), None);
    set_setting(&ctx, &facts, APP, "showFps", Some(&yes)).expect("a game write");
    assert_eq!(game_settings(&ctx, &facts, APP)["showFps"], true);
    for target in ["default", APP] {
        assert_eq!(
            set_setting(&ctx, &facts, target, "disableUMU", Some(&yes)).err(),
            Some(WriteRefusal::UnknownKey),
            "{target}"
        );
    }

    // With no document at all, neither the factory defaults nor a new game's settings hold it.
    let fresh = Profile::new();
    let ctx = ctx_of(&fresh);
    assert!(!factory_defaults(&ctx, &facts).contains_key("disableUMU"));
    assert!(!game_settings(&ctx, &facts, APP).contains_key("disableUMU"));
}

/// 99-14: `~` is the home folder only at the start of a stored `winePrefix`. Anywhere else it is part of the
/// path: a Windows 8.3 name (`C:\Users\RUNNER~1\...`) or a folder a user named with one must survive.
#[test]
fn only_a_leading_tilde_in_a_wine_prefix_is_the_home_folder() {
    let profile = Profile::new();
    let home = profile.root().to_string_lossy().into_owned();
    let facts = SettingsFacts::default();
    for (stored, wanted) in [
        ("~/Prefixes/shared", format!("{home}/Prefixes/shared")),
        (
            "/games/RUNNER~1/shared",
            "/games/RUNNER~1/shared".to_string(),
        ),
        ("/games/a~b", "/games/a~b".to_string()),
    ] {
        write_doc(
            &profile.app_folder.join("config.json"),
            &serde_json::json!({ "defaultSettings": { "winePrefix": stored }, "version": "v0" }),
        );
        write_doc(
            &profile
                .app_folder
                .join("GamesConfig")
                .join(format!("{APP}.json")),
            &serde_json::json!({ APP: { "winePrefix": stored }, "version": "v0" }),
        );
        // A context of its own: the store host keeps the documents it has read.
        let ctx = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Linux,
            EnginePaths {
                app_folder: profile.app_folder.clone(),
                user_data: profile.user_data.clone(),
                tools_path: profile.tools.clone(),
                user_home: profile.root().to_path_buf(),
                temp: profile.root().join("tmp"),
            },
            Shutdown::new(),
        );
        assert_eq!(
            global_settings_merged(&ctx, &facts)["winePrefix"],
            serde_json::json!(wanted),
            "global, stored {stored}"
        );
        assert_eq!(
            game_settings(&ctx, &facts, APP)["winePrefix"],
            serde_json::json!(wanted),
            "game, stored {stored}"
        );
    }
}
