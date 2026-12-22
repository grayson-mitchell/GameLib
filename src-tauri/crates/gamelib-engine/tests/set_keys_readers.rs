//! The reader census of D-981-01: a game's file holds only the keys its user set, so every reader of
//! it has to take the rest from the global settings, and take them as they are now, not as they were
//! when the game was installed.
//!
//! Each test starts from a game whose entry is `{showFps: true}` (what an install dialog's save
//! leaves), changes a global value through `set_setting`, and reads the game again. No reader adds a
//! key to the game's entry.

#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::Profile;
use gamelib_engine::config::{
    engine_id_of, game_settings, read_engine_for_game, read_stored_game_config, SettingsFacts,
};
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::settings_write::set_setting;
use gamelib_engine::state::engine_state::non_steam_facts;
use gamelib_engine::testing::RecordingLog;
use serde_json::{json, Value};

const APP: &str = "set-keys-app";
const RUNNER: &str = "legendary";

/// A Wine GameLib does not manage: its engine is Legacy, labelled with its name.
fn wine(name: &str) -> Value {
    json!({"bin": format!("/opt/{name}/wine"), "name": name, "type": "wine"})
}

struct Rig {
    profile: Profile,
    ctx: EngineCtx,
}

impl Rig {
    /// A profile with the old global values and the one game holding `entry`.
    fn new(entry: Value) -> Rig {
        let profile = Profile::new();
        std::fs::create_dir_all(profile.app_folder.join("GamesConfig")).unwrap();
        let ctx = profile.ctx(Arc::new(RecordingLog::default()));
        let rig = Rig { profile, ctx };
        let config = json!({
            "defaultSettings": {
                "wineVersion": wine("Old Wine"),
                "launcherArgs": "--old",
                "enviromentOptions": [{"key": "OLD", "value": "1"}],
                "showFps": false
            },
            "version": "v0"
        });
        std::fs::write(
            rig.profile.app_folder.join("config.json"),
            serde_json::to_vec_pretty(&config).unwrap(),
        )
        .unwrap();
        let game = json!({APP: entry, "version": "v0", "explicit": true});
        std::fs::write(rig.game_file(), serde_json::to_vec_pretty(&game).unwrap()).unwrap();
        rig
    }

    fn game_file(&self) -> PathBuf {
        self.profile
            .app_folder
            .join("GamesConfig")
            .join(format!("{APP}.json"))
    }

    fn set_global(&self, key: &str, value: Value) {
        set_setting(
            &self.ctx,
            &SettingsFacts::default(),
            "default",
            key,
            Some(&value),
        )
        .unwrap_or_else(|refusal| panic!("{key}: {refusal:?}"));
    }

    fn settings(&self) -> serde_json::Map<String, Value> {
        game_settings(&self.ctx, &SettingsFacts::default(), APP)
    }

    fn engine(&self) -> String {
        engine_id_of(&read_engine_for_game(&self.ctx, RUNNER, APP))
    }
}

#[test]
fn a_set_keys_entry_takes_the_new_globals_and_keeps_its_own_key() {
    let rig = Rig::new(json!({"showFps": true}));
    assert_eq!(rig.settings()["launcherArgs"], json!("--old"));

    rig.set_global("wineVersion", wine("New Wine"));
    rig.set_global("launcherArgs", json!("--new"));
    rig.set_global("enviromentOptions", json!([{"key": "NEW", "value": "2"}]));

    let settings = rig.settings();
    assert_eq!(settings["wineVersion"], wine("New Wine"));
    assert_eq!(settings["launcherArgs"], json!("--new"));
    assert_eq!(
        settings["enviromentOptions"],
        json!([{"key": "NEW", "value": "2"}])
    );
    assert_eq!(settings["showFps"], json!(true));
    // Neither the reads nor the global writes added a key to the game's entry. (The store may stamp
    // the file's own format version on open, so the bytes are not compared.)
    let stored = read_stored_game_config(&rig.ctx, APP).expect("the entry");
    assert_eq!(Value::Object(stored), json!({"showFps": true}));
}

#[test]
fn a_game_with_no_wine_of_its_own_derives_its_engine_from_the_new_global_wine() {
    let rig = Rig::new(json!({"showFps": true}));
    assert_eq!(rig.engine(), "legacy:Old Wine");

    rig.set_global("wineVersion", wine("New Wine"));

    assert_eq!(rig.engine(), "legacy:New Wine");
    let stored = read_stored_game_config(&rig.ctx, APP).expect("the entry");
    assert_eq!(Value::Object(stored), json!({"showFps": true}));
}

#[test]
fn the_engine_state_facts_use_the_new_global_wine_and_bottle() {
    let rig = Rig::new(json!({"showFps": true}));
    assert_eq!(
        non_steam_facts(&rig.ctx, RUNNER, APP)
            .prefix_kind
            .as_deref(),
        Some("legacy")
    );

    rig.set_global(
        "wineVersion",
        json!({"bin": "/opt/cx/wine", "name": "CrossOver", "type": "crossover"}),
    );
    rig.set_global("wineCrossoverBottle", json!("NewBottle"));

    let facts = non_steam_facts(&rig.ctx, RUNNER, APP);
    assert_eq!(facts.prefix_kind.as_deref(), Some("bottle"));
    assert_eq!(facts.bottle.as_deref(), Some("NewBottle"));
}

#[test]
fn a_game_holding_its_own_wine_keeps_it_when_the_global_changes() {
    let rig = Rig::new(json!({"wineVersion": wine("Own Wine")}));

    rig.set_global(
        "wineVersion",
        json!({"bin": "/opt/cx/wine", "name": "CrossOver", "type": "crossover"}),
    );

    assert_eq!(rig.settings()["wineVersion"], wine("Own Wine"));
    assert_eq!(rig.engine(), "legacy:Own Wine");
    assert_eq!(
        non_steam_facts(&rig.ctx, RUNNER, APP)
            .prefix_kind
            .as_deref(),
        Some("legacy")
    );
}
