//! The facts a bottled Play reads (96.3-02): the Steam bottle's name, its `steam.exe`, whether it is ready and the
//! settings the wine launch runs with. The Rust port of the pure half of `steam/bottle.ts` (`getBottleSteamExePath`,
//! `isBottleReady`, `getSteamBottleSettings`).
//!
//! **Pure reads (Pitfall 2).** Nothing here writes. The TypeScript `isBottleReady` set `provisioned: true` as a side
//! effect of a ready check, and `getSteamBottleSettings` persisted a corrected CrossOver `wineVersion` as a side effect
//! of a read (the open todo "uninstall poll tick writes wineVersion while resolving a bottle root"). Here
//! [`is_ready`] only answers, and [`settings`] answers the corrected engine in [`Composed::corrected_wine`] for the Play
//! to persist once, where the TypeScript would have written.
//!
//! **No path from an unchecked name (T-96.3-05).** The bottle name comes from the config row. A name that
//! [`sanitize_bottle_name`] would change (blank, a separator, `..`, a NUL, padding) yields no `steam.exe` path and is
//! never ready, so no traversal or padded name reaches a path.
//!
//! Secret hygiene (T-28-04): nothing here logs.

use std::path::{Path, PathBuf};

use gamelib_steaminstall::bridge_facts::{
    bottle_steam_root, is_bridge_bottle_ready, sanitize_bottle_name,
};
use serde_json::{Map, Value};

use super::{BottleConfig, CrossoverLocator, GlobalSettings};
use crate::bottle::guard::STEAM_BOTTLE_DEFAULT_NAME;

/// The Steam bottle's name: the row's `bottleName`, else the shared default (`GameLibSteam`).
pub fn steam_bottle_name(config: &dyn BottleConfig) -> String {
    match config.get("bottleName") {
        Some(Value::String(name)) => name,
        _ => STEAM_BOTTLE_DEFAULT_NAME.to_string(),
    }
}

/// The bottle's `steam.exe` (`getBottleSteamExePath`): under whichever Windows Steam root the bottle holds. `None` for a
/// name [`sanitize_bottle_name`] would change.
pub fn steam_exe_path(home: &Path, bottle_name: &str) -> Option<PathBuf> {
    if sanitize_bottle_name(bottle_name) != Some(bottle_name) {
        return None;
    }
    Some(bottle_steam_root(home, bottle_name).join("steam.exe"))
}

/// The bottle was created (`isSteamBottleProvisioned`): its `cxbottle.conf` exists. A name [`sanitize_bottle_name`] would
/// change is never provisioned. Writes nothing.
pub fn is_provisioned(home: &Path, bottle_name: &str) -> bool {
    is_bridge_bottle_ready(home, bottle_name)
}

/// The bottle is ready (`isBottleReady`): it was created (`cxbottle.conf`) and the bottled `steam.exe` exists. Writes
/// nothing: no readiness flag is stored anywhere, every reader asks this (96.3 review IN-10).
pub fn is_ready(home: &Path, bottle_name: &str) -> bool {
    is_provisioned(home, bottle_name)
        && steam_exe_path(home, bottle_name).is_some_and(|exe| exe.exists())
}

/// The composed settings of the Steam bottle and the engine correction the TypeScript would have persisted.
pub struct Composed {
    /// A `GameSettings`-shaped object: the global settings, with `wineCrossoverBottle` and `wineVersion` of the bottle.
    pub settings: Value,
    /// The CrossOver engine to store in the row's `wineVersion`: set exactly when the TypeScript getter wrote (the
    /// composed engine is a CrossOver and the row's is not).
    pub corrected_wine: Option<Value>,
}

fn is_crossover(wine: &Value) -> bool {
    wine.get("type").and_then(Value::as_str) == Some("crossover")
}

/// `getSteamBottleSettings`: the global settings with the bottle row's `wineCrossoverBottle` (else the default) and
/// `wineVersion`. The engine is the row's, else the global one; when that is not a CrossOver the located CrossOver
/// replaces it (the shared bottle is CrossOver-created and can only be dispatched into by CrossOver's own `wine`, D-08),
/// and the candidate stays only when CrossOver is nowhere on disk.
pub fn settings(
    global: &dyn GlobalSettings,
    config: &dyn BottleConfig,
    locator: &dyn CrossoverLocator,
) -> Composed {
    let global = global.settings();
    let stored_wine = config.get("wineVersion").filter(|v| !v.is_null());
    let stored_bottle = match config.get("wineCrossoverBottle") {
        Some(Value::String(name)) => name,
        _ => STEAM_BOTTLE_DEFAULT_NAME.to_string(),
    };
    let candidate = stored_wine
        .clone()
        .or_else(|| global.get("wineVersion").filter(|v| !v.is_null()).cloned());
    let wine = match candidate {
        Some(candidate) if is_crossover(&candidate) => Some(candidate),
        other => {
            let hints: Vec<String> = stored_wine
                .iter()
                .filter_map(|w| w.get("bin").and_then(Value::as_str))
                .filter(|bin| !bin.is_empty())
                .map(str::to_string)
                .collect();
            locator.wine(&hints).or(other)
        }
    };
    let corrected_wine = wine
        .clone()
        .filter(|w| is_crossover(w) && !stored_wine.as_ref().is_some_and(is_crossover));

    let mut object: Map<String, Value> = global.as_object().cloned().unwrap_or_default();
    object.insert(
        "wineCrossoverBottle".to_string(),
        Value::String(stored_bottle),
    );
    match wine {
        Some(wine) => {
            object.insert("wineVersion".to_string(), wine);
        }
        None => {
            object.remove("wineVersion");
        }
    }
    Composed {
        settings: Value::Object(object),
        corrected_wine,
    }
}

/// The keys where the title's own file wins over the bottle and global settings.
/// They are the title's launch options and what the renderer shows for them; every other key of the title's file is
/// bottle-shaped, and a file that predates the bridge still carries it.
pub const TITLE_AUTHORITATIVE_KEYS: [&str; 12] = [
    "launcherArgs",
    "targetExe",
    "enviromentOptions",
    "wrapperOptions",
    "beforeLaunchScriptPath",
    "afterLaunchScriptPath",
    "language",
    "verboseLogs",
    "showFps",
    "showMangohud",
    "lastUsedLaunchOption",
    "launchWithoutSteam",
];

/// The settings of a bridged title (`getBottleGameSettings`): the bottle settings `base`, then the
/// [`TITLE_AUTHORITATIVE_KEYS`] its stored entry carries, then its engine override (`engineOverride` when a string, else
/// `steamEngineOverride`) under both keys, then its overlay override when it is `on` or `off`. `base` comes back
/// unchanged when there is no entry or the entry carries none of these.
pub fn bottle_game_settings(mut base: Value, title_entry: Option<&Map<String, Value>>) -> Value {
    let (Some(settings), Some(entry)) = (base.as_object_mut(), title_entry) else {
        return base;
    };
    for key in TITLE_AUTHORITATIVE_KEYS {
        if let Some(value) = entry.get(key) {
            settings.insert(key.to_string(), value.clone());
        }
    }
    let engine = ["engineOverride", "steamEngineOverride"]
        .iter()
        .find_map(|key| entry.get(*key).and_then(Value::as_str));
    if let Some(engine) = engine {
        for key in ["engineOverride", "steamEngineOverride"] {
            settings.insert(key.to_string(), Value::String(engine.to_string()));
        }
    }
    if let Some(overlay @ ("on" | "off")) =
        entry.get("steamOverlayOverride").and_then(Value::as_str)
    {
        settings.insert(
            "steamOverlayOverride".to_string(),
            Value::String(overlay.to_string()),
        );
    }
    base
}

/// The wineserver of the engine a bottled Play runs the launcher with, as `engine_bottle_kill_wineserver` takes it (the
/// bin directory's `wineserver` and `CX_ROOT`, the bin directory's parent), and the CrossOver bottle it serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WineserverTarget {
    /// The CrossOver bottle the launcher is dispatched into (`wineCrossoverBottle`).
    pub bottle: String,
    /// `<engine bin dir>/wineserver`.
    pub bin: String,
    /// `CX_ROOT`: the engine bin directory's parent.
    pub cx_root: String,
}

/// The wineserver of the composed settings' CrossOver engine, `None` when the engine is not a CrossOver with an absolute
/// bin that has a bin directory and a root above it, or the bottle name is not one [`sanitize_bottle_name`] keeps. The
/// server that matters is the one the launcher is about to join, so it is derived from the very engine the spawn uses
/// (96.4-10-G1), never from a second lookup.
pub fn wineserver_target(settings: &Value) -> Option<WineserverTarget> {
    let wine = settings.get("wineVersion").filter(|w| is_crossover(w))?;
    let bin = Path::new(wine.get("bin")?.as_str()?);
    // `has_root`, not `is_absolute`: a macOS path, on whatever host runs this (99-24). The two agree on macOS.
    if !bin.has_root() {
        return None;
    }
    let bin_dir = bin.parent()?;
    let cx_root = bin_dir.parent()?;
    let bottle = settings.get("wineCrossoverBottle")?.as_str()?;
    if sanitize_bottle_name(bottle) != Some(bottle) {
        return None;
    }
    Some(WineserverTarget {
        bottle: bottle.to_string(),
        bin: crate::clone::fs::join(&bin_dir.to_string_lossy(), "wineserver"),
        cx_root: cx_root.to_string_lossy().into_owned(),
    })
}

/// Whether a process listing (`ps -axo pid=,command=`, one process per line) holds Windows Steam's client: a command
/// that names a `steam.exe` program, on a path or alone (not `steamwebhelper.exe`, not `SteamSetup.exe`, not a name that
/// merely ends in it). Any such process counts, in whichever bottle: a false yes only leaves the bottle's wineserver
/// alone, which is the safe side.
pub fn lists_steam_client(listing: &str) -> bool {
    listing.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.match_indices("steam.exe").any(|(at, word)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + word.len()..].chars().next();
            before.is_none_or(|c| matches!(c, '\\' | '/' | ' ' | '"' | '\''))
                && after.is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '\''))
        })
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Row(Mutex<HashMap<String, Value>>);

    impl Row {
        fn with(pairs: &[(&str, Value)]) -> Arc<Row> {
            let row = Row::default();
            for (k, v) in pairs {
                row.0.lock().unwrap().insert((*k).to_string(), v.clone());
            }
            Arc::new(row)
        }
    }

    impl BottleConfig for Row {
        fn get(&self, key: &str) -> Option<Value> {
            self.0.lock().unwrap().get(key).cloned()
        }
        fn set(&self, key: &str, value: Value) -> Result<(), String> {
            self.0.lock().unwrap().insert(key.to_string(), value);
            Ok(())
        }
    }

    struct Global(Value);

    impl GlobalSettings for Global {
        fn settings(&self) -> Value {
            self.0.clone()
        }
    }

    /// A locator that answers `found` and remembers the hints it was asked with.
    struct Locator {
        found: Option<Value>,
        hints: Mutex<Vec<Vec<String>>>,
    }

    impl Locator {
        fn new(found: Option<Value>) -> Locator {
            Locator {
                found,
                hints: Mutex::new(Vec::new()),
            }
        }
    }

    impl CrossoverLocator for Locator {
        fn wine(&self, hints: &[String]) -> Option<Value> {
            self.hints.lock().unwrap().push(hints.to_vec());
            self.found.clone()
        }
    }

    fn wine(kind: &str, bin: &str) -> Value {
        json!({ "bin": bin, "name": kind, "type": kind })
    }

    #[test]
    fn the_bottle_name_is_the_rows_or_the_shared_default() {
        assert_eq!(steam_bottle_name(&*Row::with(&[])), "GameLibSteam");
        assert_eq!(
            steam_bottle_name(&*Row::with(&[("bottleName", json!("Mine"))])),
            "Mine"
        );
        assert_eq!(
            steam_bottle_name(&*Row::with(&[("bottleName", Value::Null)])),
            "GameLibSteam"
        );
    }

    #[test]
    fn the_exe_is_under_whichever_steam_root_the_bottle_holds_and_an_unsafe_name_has_none() {
        let home = tempfile::tempdir().unwrap();
        let drive_c = bridge_dir(home.path(), "GameLibSteam").join("drive_c");
        assert_eq!(
            steam_exe_path(home.path(), "GameLibSteam"),
            Some(drive_c.join("Program Files (x86)/Steam/steam.exe")),
            "the first layout when nothing is installed yet"
        );
        fs::create_dir_all(drive_c.join("Program Files/Steam")).unwrap();
        fs::write(drive_c.join("Program Files/Steam/steam.exe"), "MZ").unwrap();
        assert_eq!(
            steam_exe_path(home.path(), "GameLibSteam"),
            Some(drive_c.join("Program Files/Steam/steam.exe")),
            "the layout holding steam.exe"
        );
        for unsafe_name in ["", "  ", "../x", "a/b", "a\\b", " padded ", "a\0b"] {
            assert_eq!(
                steam_exe_path(home.path(), unsafe_name),
                None,
                "{unsafe_name:?}"
            );
        }
    }

    fn bridge_dir(home: &Path, name: &str) -> PathBuf {
        gamelib_steaminstall::bridge_facts::bottle_dir(home, name)
    }

    #[test]
    fn ready_means_created_and_a_steam_exe_and_a_check_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let dir = bridge_dir(home.path(), "GameLibSteam");
        assert!(!is_ready(home.path(), "GameLibSteam"), "no bottle");
        fs::create_dir_all(dir.join("drive_c/Program Files (x86)/Steam")).unwrap();
        assert!(!is_ready(home.path(), "GameLibSteam"), "no cxbottle.conf");
        fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        assert!(!is_ready(home.path(), "GameLibSteam"), "no steam.exe yet");
        fs::write(
            dir.join("drive_c/Program Files (x86)/Steam/steam.exe"),
            "MZ",
        )
        .unwrap();
        assert!(is_ready(home.path(), "GameLibSteam"));
        assert!(!is_ready(home.path(), "../GameLibSteam"), "never by a path");
        assert!(
            !is_ready(home.path(), " GameLibSteam"),
            "never by a padded name"
        );
    }

    #[test]
    fn provisioned_means_only_that_the_bottle_was_created_and_never_by_a_padded_name() {
        let home = tempfile::tempdir().unwrap();
        let dir = bridge_dir(home.path(), "MySteam");
        assert!(!is_provisioned(home.path(), "MySteam"), "no bottle");
        fs::create_dir_all(&dir).unwrap();
        assert!(!is_provisioned(home.path(), "MySteam"), "no cxbottle.conf");
        fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        assert!(is_provisioned(home.path(), "MySteam"));
        assert!(
            !is_ready(home.path(), "MySteam"),
            "no steam.exe: created is not ready"
        );
        assert!(!is_provisioned(home.path(), " MySteam"));
        assert!(!is_provisioned(home.path(), "../MySteam"));
    }

    #[test]
    fn a_crossover_engine_in_the_row_is_used_as_it_is_and_nothing_is_corrected() {
        let cx = wine("crossover", "/cx/bin/wine");
        let row = Row::with(&[("wineVersion", cx.clone())]);
        let locator = Locator::new(Some(wine("crossover", "/located/wine")));
        let global = Global(json!({ "wineVersion": wine("wine", "/g/wine"), "showFps": true }));
        let composed = settings(&global, &*row, &locator);
        assert_eq!(composed.settings["wineVersion"], cx);
        assert_eq!(composed.settings["wineCrossoverBottle"], "GameLibSteam");
        assert_eq!(
            composed.settings["showFps"], true,
            "the global settings are spread"
        );
        assert_eq!(composed.corrected_wine, None);
        assert!(
            locator.hints.lock().unwrap().is_empty(),
            "nothing was located"
        );
    }

    #[test]
    fn a_non_crossover_engine_is_replaced_by_the_located_crossover_and_the_correction_is_returned()
    {
        let located = wine("crossover", "/located/wine");
        let row = Row::with(&[
            ("wineVersion", wine("toolkit", "/gptk/wine")),
            ("wineCrossoverBottle", json!("Steam2")),
        ]);
        let locator = Locator::new(Some(located.clone()));
        let composed = settings(&Global(json!({})), &*row, &locator);
        assert_eq!(composed.settings["wineVersion"], located);
        assert_eq!(composed.settings["wineCrossoverBottle"], "Steam2");
        assert_eq!(composed.corrected_wine, Some(located));
        assert_eq!(
            locator.hints.lock().unwrap().clone(),
            vec![vec!["/gptk/wine".to_string()]],
            "the row's own engine hints the search"
        );
        assert_eq!(
            row.get("wineVersion"),
            Some(wine("toolkit", "/gptk/wine")),
            "composing wrote nothing"
        );
    }

    #[test]
    fn with_no_row_engine_the_global_crossover_is_used_and_is_the_one_to_persist() {
        let cx = wine("crossover", "/cx/bin/wine");
        let composed = settings(
            &Global(json!({ "wineVersion": cx })),
            &*Row::with(&[]),
            &Locator::new(None),
        );
        assert_eq!(composed.settings["wineVersion"], cx);
        assert_eq!(
            composed.corrected_wine,
            Some(cx),
            "the row had none: the TypeScript wrote"
        );
    }

    #[test]
    fn with_no_crossover_anywhere_the_candidate_stays_and_nothing_is_corrected() {
        let plain = wine("wine", "/g/wine");
        let composed = settings(
            &Global(json!({ "wineVersion": plain })),
            &*Row::with(&[]),
            &Locator::new(None),
        );
        assert_eq!(composed.settings["wineVersion"], plain);
        assert_eq!(composed.corrected_wine, None);

        let none = settings(&Global(Value::Null), &*Row::with(&[]), &Locator::new(None));
        assert!(
            none.settings.get("wineVersion").is_none(),
            "no engine at all"
        );
        assert_eq!(none.settings["wineCrossoverBottle"], "GameLibSteam");
    }

    #[test]
    fn the_wineserver_target_is_the_crossover_engines_own_server_and_root() {
        let settings = json!({
            "wineVersion": wine("crossover", "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine"),
            "wineCrossoverBottle": "GameLibSteam",
        });
        assert_eq!(
            wineserver_target(&settings),
            Some(WineserverTarget {
                bottle: "GameLibSteam".to_string(),
                bin: "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver"
                    .to_string(),
                cx_root: "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver".to_string(),
            })
        );
    }

    #[test]
    fn no_wineserver_target_for_an_engine_or_bottle_that_is_not_safe_to_name() {
        let target = |kind: &str, bin: &str, bottle: &str| {
            wineserver_target(&json!({
                "wineVersion": wine(kind, bin),
                "wineCrossoverBottle": bottle,
            }))
        };
        assert!(target("crossover", "/cx/bin/wine", "GameLibSteam").is_some());
        assert!(
            target("wine", "/cx/bin/wine", "GameLibSteam").is_none(),
            "not CrossOver"
        );
        assert!(
            target("crossover", "bin/wine", "GameLibSteam").is_none(),
            "relative bin"
        );
        assert!(
            target("crossover", "/wine", "GameLibSteam").is_none(),
            "no root above the bin dir"
        );
        assert!(
            target("crossover", "/cx/bin/wine", "../Other").is_none(),
            "a name that would change"
        );
        assert!(target("crossover", "/cx/bin/wine", "").is_none());
        assert!(wineserver_target(&json!({ "wineCrossoverBottle": "GameLibSteam" })).is_none());
        assert!(
            wineserver_target(&json!({ "wineVersion": wine("crossover", "/cx/bin/wine") }))
                .is_none()
        );
    }

    #[test]
    fn the_steam_client_is_found_by_its_program_name_only() {
        assert!(lists_steam_client(
            "  202 C:\\Program Files (x86)\\Steam\\steam.exe -silent"
        ));
        assert!(lists_steam_client(
            "1 /x/wine64-preloader /b/drive_c/Program Files (x86)/Steam/steam.exe -silent"
        ));
        assert!(lists_steam_client("1 STEAM.EXE"));
        assert!(lists_steam_client("9 /usr/bin/wine \"/b/Steam/steam.exe\""));
        assert!(lists_steam_client(
            "1 /sbin/launchd\n202 C:\\Steam\\steam.exe"
        ));
        assert!(!lists_steam_client(""));
        assert!(!lists_steam_client(
            "1 /sbin/launchd\n2 C:\\Steam\\steamwebhelper.exe -lang en"
        ));
        assert!(!lists_steam_client("3 C:\\Steam\\SteamSetup.exe"));
        assert!(!lists_steam_client("4 C:\\Games\\mysteam.exe"));
        assert!(!lists_steam_client(
            "5 /Applications/Steam.app/Contents/MacOS/steam_osx"
        ));
    }
}
