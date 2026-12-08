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
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar, and a
//! replay that read no case fails. POSIX only, as the TS oracle's replays are.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use common::{check_floor, fixtures, read_json, Profile};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{
    factory_defaults, game_settings, global_settings_merged, SettingsFacts,
};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform, WineInstallationView};
use gamelib_store::host::StoreHost;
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
#[allow(dead_code)] // read by the after-set-setting replay (Task 2)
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
    // document the TS flushed and read back (`stored`); a case that seeded none keeps none, the empty edge
    // (91.1-03 quirk 3: the TS created one itself, which `stored` then shows).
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

/// The golden answers of a case.
fn golden(case: &Value) -> Answers {
    Answers {
        factory: case["factoryDefaults"].clone(),
        global: case["globalSettings"].clone(),
        game: case["gameSettings"].clone(),
    }
}

/// The first difference of three answers, named; `None` when all agree.
fn compare(want: &Answers, got: &Answers) -> Option<String> {
    for (name, w, g) in [
        ("factoryDefaults", &want.factory, &got.factory),
        ("globalSettings", &want.global, &got.global),
        ("gameSettings", &want.game, &got.game),
    ] {
        if w != g {
            return Some(format!("{name}: {}", common::first_difference(w, g)));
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
        // The cache cases are held to their fresh-from-file siblings (see the header).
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
