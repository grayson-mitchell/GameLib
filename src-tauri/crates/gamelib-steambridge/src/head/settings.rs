//! The bridge bottle settings a bridged launch starts from, and the per-app runner state (97-09, `bridgeBottle.ts`).
//!
//! [`bridge_bottle_settings`] is `getBridgeBottleSettings`: a runner entry registered for the app wins; else a
//! non-CrossOver engine selection gives the fallback-engine settings (`fallbackBridgeBottleSettings`); else the stock
//! settings (`stockBridgeBottleSettings`: the global settings with the app's own bottle and CrossOver's wine). The
//! known-fix applier and the launch start from what it answers, so every wine spawn of a title shares one runner.
//!
//! [`RunnerRegistry`] is the per-app runner state the TypeScript held in `createDrmBridgeRunners`. Research Open
//! Question 6 (accepted default): it lives on the head context, not in the session record. 97.1 (the DRM runner) and
//! 97.2 (the overlay runner) insert its entries. Built dark (D-13): nothing in the live launch reads it before 97.3.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::Value;

use super::ports::SettingsSource;

/// The label of the CrossOver wine the stock settings carry (`stockBridgeBottleSettings`).
pub const STOCK_WINE_LABEL: &str = "CrossOver (bridge bottle runtime)";

/// The word for an app id that is not a Steam app id (`getBridgeBottleSettings: invalid appId`).
pub const BAD_APP_ID: &str = "steambridge:head-bad-app-id";

/// The word for settings the head could not read as game settings (no wine installation anywhere).
pub const SETTINGS_UNREADABLE: &str = "steambridge:head-settings-unreadable";

/// Which clone of CrossOver a registered runner is (`BridgeRunnerKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerKind {
    /// The patched CrossOver clone of a SteamStub title's DRM mode (97.1).
    Drm,
    /// The re-signed clone that carries the Steam overlay (97.2).
    Overlay,
}

/// One registered runner: its kind and the bottle settings every spawn of the title runs under.
#[derive(Debug, Clone)]
pub struct RunnerEntry {
    pub kind: RunnerKind,
    pub settings: GameSettingsView,
}

/// The directory of the registered runner's wineserver (its `bin`), when its settings name one.
pub fn runner_bin_dir(entry: &RunnerEntry) -> Option<String> {
    let wineserver = entry.settings.wine_version.wineserver.as_deref()?;
    std::path::Path::new(wineserver)
        .parent()
        .map(|dir| dir.to_string_lossy().into_owned())
}

/// A Steam app id: one to ten digits (`/^[0-9]{1,10}$/`).
fn is_steam_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|b| b.is_ascii_digit())
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The per-app runner state of the head: a runner per app id, per boot.
///
/// Research Open Question 6 (accepted default): this state is a registry on the head context, not a field of the
/// session record, so a runner outlives the session that began it only until the launch that registered it clears
/// it. 97.1 inserts DRM entries and 97.2 overlay entries. The TCP arm swaps a stale DRM entry out before a session
/// begins (`clear`). Construction allocates an empty map and nothing else (no timer, no handle).
#[derive(Debug, Default)]
pub struct RunnerRegistry {
    entries: Mutex<BTreeMap<String, RunnerEntry>>,
}

impl RunnerRegistry {
    pub fn new() -> RunnerRegistry {
        RunnerRegistry::default()
    }

    /// The runner registered for `app_id`, a copy.
    pub fn get(&self, app_id: &str) -> Option<RunnerEntry> {
        locked(&self.entries).get(app_id).cloned()
    }

    /// Registers `entry` for `app_id`, replacing the one there. `false` (and nothing stored) for an app id that is not a
    /// Steam app id, as the TypeScript's setters refused it.
    pub fn set(&self, app_id: &str, entry: RunnerEntry) -> bool {
        if !is_steam_app_id(app_id) {
            return false;
        }
        locked(&self.entries).insert(app_id.to_string(), entry);
        true
    }

    /// Removes the runner of `app_id`; `true` when there was one. The entries of other apps are untouched.
    pub fn clear(&self, app_id: &str) -> bool {
        locked(&self.entries).remove(app_id).is_some()
    }

    /// The kind of the runner registered for `app_id` (`getBridgeRunnerKind`).
    pub fn kind(&self, app_id: &str) -> Option<RunnerKind> {
        locked(&self.entries).get(app_id).map(|e| e.kind)
    }

    /// How many apps hold a runner.
    pub fn len(&self) -> usize {
        locked(&self.entries).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `stockBridgeBottleSettings`: the global settings with the app's bottle and CrossOver's wine (the global wine when
/// CrossOver's `wine` is not on disk).
fn stock_settings(source: &dyn SettingsSource, bottle: &str, global: &Value) -> Value {
    let mut settings = global.as_object().cloned().unwrap_or_default();
    settings.insert(
        "wineCrossoverBottle".to_string(),
        Value::String(bottle.to_string()),
    );
    if let Some(wine) = source.crossover_wine(STOCK_WINE_LABEL) {
        settings.insert("wineVersion".to_string(), wine);
    }
    Value::Object(settings)
}

/// `stockBridgeBottleSettings` for one app: the stock settings under the app's own bottle, with no runner or engine
/// choice applied. The DRM runner's settings (`clone::runner_settings`, 97.1-04) start from it, as
/// `getDrmBridgeBottleSettings` does. `Err` is [`BAD_APP_ID`] for an app id that is not a Steam app id.
pub fn stock_bridge_bottle_settings(
    source: &dyn SettingsSource,
    app_id: &str,
) -> Result<Value, &'static str> {
    let bottle = bridge_bottle_name_for(app_id).ok_or(BAD_APP_ID)?;
    Ok(stock_settings(source, &bottle, &source.global_settings()))
}

/// `getBridgeBottleSettings`: the settings a bridged launch of `app_id` starts from, in the TypeScript's order. A runner
/// registered for the app wins (every caller gets the clone runner, so the redist, known-fix, registry and launch
/// spawns share one wineserver, and the bottle name never changes); otherwise a registered non-CrossOver engine
/// (the phase 59 fallback or an override); otherwise stock CrossOver. `Err` is a fixed word: an app id that is not a
/// Steam app id (the TypeScript threw), or settings with no wine installation to run.
pub fn bridge_bottle_settings(
    source: &dyn SettingsSource,
    runners: &RunnerRegistry,
    app_id: &str,
) -> Result<GameSettingsView, &'static str> {
    if let Some(entry) = runners.get(app_id) {
        return Ok(entry.settings);
    }
    serde_json::from_value(composed_value(source, app_id)?).map_err(|_| SETTINGS_UNREADABLE)
}

/// The engine-or-stock arm of [`bridge_bottle_settings`], as the settings object (no runner is consulted).
fn composed_value(source: &dyn SettingsSource, app_id: &str) -> Result<Value, &'static str> {
    let bottle = bridge_bottle_name_for(app_id).ok_or(BAD_APP_ID)?;
    let global = source.global_settings();
    Ok(match source.engine_selection(app_id) {
        Some(engine) => source.fallback_settings(&bottle, &engine, &global),
        None => stock_settings(source, &bottle, &global),
    })
}

/// The composed bridge bottle settings of `app_id` and whether a runner or engine is live for it (97.3-12): the
/// TypeScript's `hasLiveRunner` (a registered DRM or overlay runner, or a registered selection of any kind, CrossOver
/// included: 97.3 review WR-64) beside
/// `getBridgeBottleSettings`'s value, in the same order (runner, engine, stock). A runner's settings answer as the head
/// reads them (the view's fields); the engine and stock arms answer the whole settings object. `Err` is a fixed word, as
/// [`bridge_bottle_settings`]'s.
pub fn composed_bridge_settings(
    source: &dyn SettingsSource,
    runners: &RunnerRegistry,
    app_id: &str,
) -> Result<(bool, Value), &'static str> {
    if let Some(entry) = runners.get(app_id) {
        let settings = serde_json::to_value(&entry.settings).map_err(|_| SETTINGS_UNREADABLE)?;
        return Ok((true, settings));
    }
    let live = bridge_bottle_name_for(app_id).is_some() && source.has_selection(app_id);
    let value = composed_value(source, app_id)?;
    serde_json::from_value::<GameSettingsView>(value.clone()).map_err(|_| SETTINGS_UNREADABLE)?;
    Ok((live, value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_engine::engines::NonCrossoverEngine;
    use serde_json::json;

    /// A source over fixed values; the fallback is a marker the tests can read.
    struct Fixed {
        global: Value,
        crossover: Option<Value>,
        engine: Option<NonCrossoverEngine>,
    }

    impl SettingsSource for Fixed {
        fn global_settings(&self) -> Value {
            self.global.clone()
        }
        fn crossover_wine(&self, label: &str) -> Option<Value> {
            self.crossover.as_ref().map(|wine| {
                let mut wine = wine.clone();
                wine["name"] = json!(label);
                wine
            })
        }
        fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
            self.engine.clone()
        }
        fn fallback_settings(
            &self,
            bottle: &str,
            engine: &NonCrossoverEngine,
            base: &Value,
        ) -> Value {
            let mut out = base.as_object().cloned().unwrap_or_default();
            out.insert("wineCrossoverBottle".into(), json!(bottle));
            out.insert(
                "wineVersion".into(),
                json!({ "type": "wine", "bin": engine.wine_bin, "name": engine.label,
                        "wineserver": engine.wineserver_bin }),
            );
            Value::Object(out)
        }
    }

    fn crossover() -> Value {
        json!({ "bin": "/cx/bin/wine", "name": "x", "type": "crossover", "wineserver": "/cx/bin/wineserver" })
    }

    fn global() -> Value {
        json!({
            "wineVersion": { "bin": "/g/wine", "name": "Global", "type": "wine", "wineserver": "/g/wineserver" },
            "enviromentOptions": [{ "key": "K", "value": "v" }],
        })
    }

    /// CR-01 (97-12): the head's own stock settings keep the stored global `winePrefix` (the TypeScript shape, unchanged)
    /// and pass the launch op's prefix check on the CrossOver wine; with CrossOver's wine absent (the global wine) the
    /// same prefix is refused (assumption A2, the dev/CI/non-macOS state).
    #[test]
    fn the_heads_stock_settings_with_a_stored_global_wine_prefix_pass_the_prefix_check() {
        let home = std::path::Path::new("/home/player");
        let shared = home.join("Games/GameLib/Prefixes/shared");
        let mut global = global();
        global["winePrefix"] = json!(shared.to_string_lossy());
        let source = |crossover: Option<Value>| Fixed {
            global: global.clone(),
            crossover,
            engine: None,
        };
        let settings =
            bridge_bottle_settings(&source(Some(crossover())), &RunnerRegistry::new(), "206060")
                .expect("settings");
        assert_eq!(settings.wine_prefix, shared.to_string_lossy());
        assert!(crate::session::launch::prefix_confined(
            &settings, "206060", home
        ));
        let global_wine = bridge_bottle_settings(&source(None), &RunnerRegistry::new(), "206060")
            .expect("settings");
        assert!(!crate::session::launch::prefix_confined(
            &global_wine,
            "206060",
            home
        ));
    }

    fn runner(name: &str) -> RunnerEntry {
        RunnerEntry {
            kind: RunnerKind::Drm,
            settings: serde_json::from_value(json!({
                "wineVersion": { "bin": "/r/wine", "name": name, "type": "crossover", "wineserver": "/r/ws" },
                "wineCrossoverBottle": "GameLibSteamBridge-7",
                "enviromentOptions": [],
            }))
            .unwrap(),
        }
    }

    fn engine() -> NonCrossoverEngine {
        NonCrossoverEngine {
            wine_bin: "/e/wine".into(),
            wineserver_bin: "/e/wineserver".into(),
            label: "Engine".into(),
            version: "1".into(),
            dxvk: None,
        }
    }

    #[test]
    fn stock_settings_carry_the_apps_bottle_and_crossovers_wine() {
        let source = Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: None,
        };
        let view = bridge_bottle_settings(&source, &RunnerRegistry::new(), "7").unwrap();
        assert_eq!(view.wine_crossover_bottle, "GameLibSteamBridge-7");
        assert_eq!(view.wine_version.name, STOCK_WINE_LABEL);
        assert_eq!(view.environment_options.len(), 1);
    }

    #[test]
    fn stock_settings_keep_the_global_wine_when_crossover_is_not_on_disk() {
        let source = Fixed {
            global: global(),
            crossover: None,
            engine: None,
        };
        let view = bridge_bottle_settings(&source, &RunnerRegistry::new(), "7").unwrap();
        assert_eq!(view.wine_version.name, "Global");
    }

    #[test]
    fn a_non_crossover_selection_gives_the_fallback_settings() {
        let source = Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: Some(engine()),
        };
        let view = bridge_bottle_settings(&source, &RunnerRegistry::new(), "7").unwrap();
        assert_eq!(view.wine_version.name, "Engine");
        assert_eq!(view.wine_crossover_bottle, "GameLibSteamBridge-7");
    }

    /// [`Fixed`] with a registered CrossOver selection: a selection, and no non-CrossOver engine.
    struct OnCrossover(Fixed);

    impl SettingsSource for OnCrossover {
        fn global_settings(&self) -> Value {
            self.0.global_settings()
        }
        fn crossover_wine(&self, label: &str) -> Option<Value> {
            self.0.crossover_wine(label)
        }
        fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
            None
        }
        fn has_selection(&self, _app_id: &str) -> bool {
            true
        }
        fn fallback_settings(
            &self,
            bottle: &str,
            engine: &NonCrossoverEngine,
            base: &Value,
        ) -> Value {
            self.0.fallback_settings(bottle, engine, base)
        }
    }

    /// WR-64 (97.3 review): Wine tools run on what the title is running on, so a title running on CrossOver is live and
    /// answers the stock CrossOver settings; with no selection at all it is not live.
    #[test]
    fn a_registered_crossover_selection_is_live_on_the_stock_settings() {
        let fixed = || Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: None,
        };
        let runners = RunnerRegistry::new();
        let (live, settings) =
            composed_bridge_settings(&OnCrossover(fixed()), &runners, "7").unwrap();
        assert!(live);
        assert_eq!(settings["wineVersion"]["type"], json!("crossover"));
        assert_eq!(
            settings["wineCrossoverBottle"],
            json!("GameLibSteamBridge-7")
        );
        let (live, _) = composed_bridge_settings(&fixed(), &runners, "7").unwrap();
        assert!(!live);
    }

    #[test]
    fn a_registered_runner_wins_over_both() {
        let runners = RunnerRegistry::new();
        assert!(runners.set("7", runner("Runner")));
        let source = Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: Some(engine()),
        };
        let view = bridge_bottle_settings(&source, &runners, "7").unwrap();
        assert_eq!(view.wine_version.name, "Runner");
        // Another app is not affected by it.
        let other = bridge_bottle_settings(&source, &runners, "8").unwrap();
        assert_eq!(other.wine_version.name, "Engine");
    }

    #[test]
    fn composed_settings_report_a_runner_then_an_engine_then_nothing_live() {
        let runners = RunnerRegistry::new();
        assert!(runners.set("7", runner("Runner")));
        let source = Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: Some(engine()),
        };
        let (live, settings) = composed_bridge_settings(&source, &runners, "7").unwrap();
        assert!(live);
        assert_eq!(settings["wineVersion"]["name"], "Runner");
        let (live, settings) = composed_bridge_settings(&source, &runners, "8").unwrap();
        assert!(live);
        assert_eq!(settings["wineVersion"]["name"], "Engine");
        let stock = Fixed {
            global: global(),
            crossover: Some(crossover()),
            engine: None,
        };
        let (live, settings) = composed_bridge_settings(&stock, &runners, "8").unwrap();
        assert!(!live);
        assert_eq!(settings["wineVersion"]["name"], STOCK_WINE_LABEL);
        assert_eq!(settings["wineCrossoverBottle"], "GameLibSteamBridge-8");
    }

    #[test]
    fn composed_settings_refuse_an_app_id_that_is_not_numeric() {
        let source = Fixed {
            global: global(),
            crossover: None,
            engine: Some(engine()),
        };
        assert_eq!(
            composed_bridge_settings(&source, &RunnerRegistry::new(), "x").unwrap_err(),
            BAD_APP_ID
        );
    }

    #[test]
    fn an_app_id_that_is_not_numeric_is_refused_with_a_word() {
        let source = Fixed {
            global: global(),
            crossover: None,
            engine: None,
        };
        assert_eq!(
            bridge_bottle_settings(&source, &RunnerRegistry::new(), "x").unwrap_err(),
            BAD_APP_ID
        );
    }

    #[test]
    fn settings_with_no_wine_anywhere_are_unreadable_not_a_guess() {
        let source = Fixed {
            global: json!({}),
            crossover: None,
            engine: None,
        };
        assert_eq!(
            bridge_bottle_settings(&source, &RunnerRegistry::new(), "7").unwrap_err(),
            SETTINGS_UNREADABLE
        );
    }

    #[test]
    fn the_registry_sets_reads_and_clears_by_app() {
        let runners = RunnerRegistry::new();
        assert!(runners.is_empty());
        assert!(runners.set("7", runner("A")));
        assert!(runners.set(
            "8",
            RunnerEntry {
                kind: RunnerKind::Overlay,
                ..runner("B")
            }
        ));
        assert_eq!(runners.len(), 2);
        assert_eq!(runners.kind("7"), Some(RunnerKind::Drm));
        assert_eq!(runners.kind("8"), Some(RunnerKind::Overlay));
        assert!(runners.clear("7"));
        assert!(!runners.clear("7"));
        assert!(runners.get("7").is_none());
        assert_eq!(runners.get("8").unwrap().settings.wine_version.name, "B");
    }

    #[test]
    fn the_registry_refuses_an_app_id_that_is_not_a_steam_app_id() {
        let runners = RunnerRegistry::new();
        for bad in ["", "abc", "12345678901", "1 2", "../1"] {
            assert!(!runners.set(bad, runner("A")), "{bad:?}");
        }
        assert!(runners.is_empty());
        assert!(runners.set("0123456789", runner("A")));
    }

    #[test]
    fn setting_again_replaces_the_runner() {
        let runners = RunnerRegistry::new();
        runners.set("7", runner("A"));
        runners.set(
            "7",
            RunnerEntry {
                kind: RunnerKind::Overlay,
                ..runner("B")
            },
        );
        assert_eq!(runners.len(), 1);
        assert_eq!(runners.kind("7"), Some(RunnerKind::Overlay));
    }
}
