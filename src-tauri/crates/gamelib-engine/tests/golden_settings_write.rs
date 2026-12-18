//! The settings writer against the TS goldens (98.1-01): `golden/settings_write` holds, per case, the
//! settings documents before a write by the real TypeScript, the call, the documents after it and what
//! was reported.
//!
//! Every replayed case lays the `before` documents down in a fake profile, makes the same call on
//! `gamelib_engine::settings_write` through the StoreHost, and compares the documents on disk as parsed
//! JSON with `after`, after the profile roots are turned back into `<HOME>`.
//!
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar, and a
//! replay that read no case fails. POSIX only, as the TS oracle's replays are.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{check_floor, fixtures, read_json, Profile};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform, WineInstallationView};
use gamelib_engine::settings_write::set_setting;
use gamelib_store::host::StoreHost;
use serde_json::{json, Value};

/// `golden/settings_write` holds at least this many cases; a later edit may raise it, never lower it.
const CASE_FLOOR: usize = 6;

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
        let case = read_json(&path);
        let id = case["case"].as_str().unwrap().to_string();
        assert_eq!(name, format!("{id}.json"), "file name is not the case id");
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
        self.read(&self.profile.app_folder.join("config.json"))
    }

    fn mirror(&self) -> Value {
        self.read(&self.profile.user_data.join("store").join("config.json"))["settings"].clone()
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
