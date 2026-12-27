//! The engine key and its read-time migration (Phase 61 D-05..D-09, ported from `engineConfig.ts`).
//!
//! `GameSettings.engineOverride` holds a closed-grammar id (`ids`) for every store. A game with no
//! key gets its engine derived from its stored `wineVersion` on every read; nothing is ever written
//! here (D-08). Legacy is never a stored value: it is a derived variant for a Wine outside the
//! option list.
//!
//! `GamesConfig/<app>.json` and `config.json` are read through the StoreHost (T-87-73), never with
//! file I/O of this crate's own: the host's view is the one the shell writes through, so a setting
//! written a moment ago is seen. Values are unvalidated JSON and are treated as such.

use std::path::Path;

use gamelib_safety::{protected_roots_for, RootInputs};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::ctx::{EngineCtx, Platform};
use crate::engines::pinned_engine_paths;
use crate::engines::{is_installed_macos_release, release_bin_dir, wine_manager_releases};
use crate::game_engine::per_game_bottle_name_for;
use crate::ids::{parse_engine_override, parse_engine_override_str, AUTOMATIC};
use crate::jsutil::{js_to_string, js_trim, js_truthy, path_join, prop, utf16_len};
use crate::key::uses_bottle_runtime;
use crate::pins::pins;

/// Whether the engine was stored in the config or derived from the Wine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineSource {
    Stored,
    Derived,
}

/// The engine a game or the global default is on (`EffectiveEngine`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum EffectiveEngine {
    Override {
        id: String,
        source: EngineSource,
    },
    /// A Wine outside the option list. `label` is whatever the stored Wine called itself: absent
    /// when it named nothing (`undefined` in the TS), any JSON otherwise.
    Legacy {
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<Value>,
    },
}

const AUTOMATIC_DERIVED: fn() -> EffectiveEngine = || EffectiveEngine::Override {
    id: AUTOMATIC.to_string(),
    source: EngineSource::Derived,
};

fn stored_override(id: String) -> EffectiveEngine {
    EffectiveEngine::Override {
        id,
        source: EngineSource::Stored,
    }
}

impl EffectiveEngine {
    /// The JSON the TS answered (`{kind, id, source}` or `{kind, label}`).
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// `engineIdOf`: the override id, or `legacy:<label>` for display only. Never parse this back into
/// a launch path.
pub fn engine_id_of(engine: &EffectiveEngine) -> String {
    match engine {
        EffectiveEngine::Override { id, .. } => id.clone(),
        EffectiveEngine::Legacy { label } => format!(
            "legacy:{}",
            label.as_ref().map_or("undefined".to_string(), js_to_string)
        ),
    }
}

/// `engineIdOf` over an untyped engine object, as a golden hands it.
pub fn engine_id_of_value(engine: &Value) -> String {
    if prop(engine, "kind").and_then(Value::as_str) == Some("override") {
        return prop(engine, "id").map_or("undefined".to_string(), js_to_string);
    }
    format!(
        "legacy:{}",
        prop(engine, "label").map_or("undefined".to_string(), js_to_string)
    )
}

/// `isWritableEngineOverride`: true only for a value that survives the closed grammar unchanged.
pub fn is_writable_engine_override(value: &Value) -> bool {
    match value.as_str() {
        Some(text) => parse_engine_override_str(text) == text,
        None => false,
    }
}

/// `importEngineSettings` (Phase 61 D-17, T-61-58, T-61-59): the settings an engine-choice import adds to a
/// game's config. `None` when the renderer sent no writable engine id (the caller then keeps the Wine
/// prefix/version path). The bottle name is computed from the game identity here; a renderer-sent name is
/// never trusted, and a game with no per-game bottle (a Steam game, an unclean name, a non-string
/// identity) keeps only the override. The three inputs are untyped JSON, as the renderer sends them.
pub fn import_engine_settings(
    runner: &Value,
    app_name: &Value,
    engine_override: &Value,
) -> Option<Value> {
    if !is_writable_engine_override(engine_override) {
        return None;
    }
    let mut out = Map::new();
    out.insert("engineOverride".to_string(), engine_override.clone());
    let identity = serde_json::json!({ "runner": runner, "appName": app_name });
    if let Some(bottle) = per_game_bottle_name_for(&identity) {
        out.insert("wineCrossoverBottle".to_string(), Value::String(bottle));
    }
    Some(Value::Object(out))
}

/// The document at `path` opened through the host, as its top-level entries. A missing file, an
/// unreadable one or a refused key has no entries.
fn read_doc(ctx: &EngineCtx, key: &str, path: &Path) -> Option<Vec<(String, Json)>> {
    read_doc_in(&ctx.host, key, path)
}

fn read_doc_in(host: &StoreHost, key: &str, path: &Path) -> Option<Vec<(String, Json)>> {
    if !path.exists() {
        return None;
    }
    let store = host.open_doc(key, path.to_path_buf()).ok()?;
    Some(store.snapshot())
}

/// The folders no removal made by this crate, or by one built on it, may take or hold: the shell's list
/// (`gamelib_safety::protected_roots_for`, 98.2-03) over the app's paths and the stored `defaultInstallPath` and
/// `sharedWinePrefix` global settings. The factory values of those two are in the list without being read, so a missing
/// or unreadable `config.json` still protects them. It takes no [`EngineCtx`], so a task that outlives its call can ask.
pub fn protected_roots(host: &StoreHost, user_home: &Path, app_folder: &Path) -> Vec<String> {
    let stored =
        read_doc_in(host, "settings/global", &app_folder.join("config.json")).and_then(|entries| {
            entries
                .into_iter()
                .find(|(key, _)| key == "defaultSettings")
                .map(|(_, value)| value.to_value())
        });
    let setting = |key: &str| {
        stored
            .as_ref()
            .and_then(|settings| settings.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    protected_roots_for(&RootInputs {
        user_home: user_home.to_path_buf(),
        app_folder: app_folder.to_path_buf(),
        default_install_path: setting("defaultInstallPath"),
        shared_wine_prefix: setting("sharedWinePrefix"),
    })
}

/// `readStoredGameConfig`: the game's stored GamesConfig entry. `None` on a bad appName, a missing
/// or corrupt file, or an entry that is not an object. Never creates a file (59-UAT G11).
pub fn read_stored_game_config(ctx: &EngineCtx, app_name: &str) -> Option<Map<String, Value>> {
    let entries = read_game_doc(ctx, app_name)?;
    let entry = entries
        .into_iter()
        .find(|(key, _)| key == app_name)
        .map(|(_, value)| value.to_value())?;
    match entry {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The global settings the engine layer reads: `config.json`'s `defaultSettings` over the factory
/// default Wine. A profile that never picked a Wine has the PATH default (D-25 (b)), reported by
/// the `default_wine` hook the shell fills from `gamelib-wine`; the TS factory default is an empty
/// object on Windows, so there the key stays absent.
pub fn global_settings(ctx: &EngineCtx) -> Map<String, Value> {
    let path = ctx.paths.app_folder.join("config.json");
    let mut settings = read_doc(ctx, "settings/global", &path)
        .and_then(|entries| {
            entries
                .into_iter()
                .find(|(key, _)| key == "defaultSettings")
                .map(|(_, value)| value.to_value())
        })
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    if !settings.contains_key("wineVersion") && ctx.platform != Platform::Windows {
        if let Some(wine) = (ctx.default_wine)() {
            if let Ok(value) = serde_json::to_value(wine) {
                settings.insert("wineVersion".to_string(), value);
            }
        }
    }
    settings
}

/// What `GlobalConfig.getFactoryDefaults()` reads from process state (D-24). The shell fills
/// [`EngineCtx::settings_facts`] once, and an op's settings read takes it from there, never a default of its own
/// (91.1 review WR-01: a launch that did lost the Flatpak GameMode default). A test injects it.
///
/// The home directory is not here: `ctx.paths.user_home` is the one source of it.
#[derive(Debug, Clone, Default)]
pub struct SettingsFacts {
    /// `isFlatpak` (`FLATPAK_ID` is set): `checkForUpdatesOnStartup` and `useGameMode` follow it.
    pub is_flatpak: bool,
    /// The Steam root the shell discovered; blank or absent falls back to the per-OS default
    /// (`steamRootDefault`).
    pub steam_root_default: Option<String>,
    /// `PROGRAMFILES(X86)`, the Windows fallback's base (empty when unset, as the TS `?? ''`).
    pub program_files_x86: Option<String>,
}

/// `steamRootDefault`: the discovered root, else the plain per-OS fallback.
fn steam_root_default(ctx: &EngineCtx, facts: &SettingsFacts) -> String {
    if let Some(found) = facts
        .steam_root_default
        .as_deref()
        .map(js_trim)
        .filter(|s| !s.is_empty())
    {
        return found.to_string();
    }
    let home = &ctx.paths.user_home;
    let path = match ctx.platform {
        Platform::Windows => {
            Path::new(facts.program_files_x86.as_deref().unwrap_or("")).join("Steam")
        }
        Platform::Mac => home.join("Library/Application Support/Steam"),
        Platform::Linux => home.join(".steam/steam"),
    };
    path.to_string_lossy().into_owned()
}

fn text(path: &Path) -> Value {
    Value::String(path.to_string_lossy().into_owned())
}

/// `GlobalConfig.getFactoryDefaults()`: the 58 settings of a profile that stored nothing. The
/// platform and Flatpak decide eight of them, the default Wine two more. The map is not ordered
/// (`serde_json` keeps keys sorted here), so the TS key order is not reproduced; no reader depends on it.
pub fn factory_defaults(ctx: &EngineCtx, facts: &SettingsFacts) -> Map<String, Value> {
    let (is_mac, is_linux, is_windows) = (
        ctx.platform == Platform::Mac,
        ctx.platform == Platform::Linux,
        ctx.platform == Platform::Windows,
    );
    let heroic_install = ctx.paths.user_home.join("Games").join("GameLib");
    let default_prefix_dir = heroic_install.join("Prefixes");
    let shared_prefix = default_prefix_dir.join("shared");
    // `getDefaultWineBinary()`, never asked on Windows (the factory Wine there is `{}`).
    let default_wine = if is_windows {
        Value::Object(Map::new())
    } else {
        match (ctx.default_wine)().and_then(|w| serde_json::to_value(w).ok()) {
            Some(wine) => wine,
            None => serde_json::json!({
                "bin": "",
                "name": "Default Wine - Not Found",
                "type": "wine",
            }),
        }
    };
    let is_toolkit = prop(&default_wine, "type").and_then(Value::as_str) == Some("toolkit");
    let mut out = Map::new();
    let mut put = |key: &str, value: Value| {
        out.insert(key.to_string(), value);
    };
    put("notifyHumbleExpirations", Value::Bool(true));
    put("shareDetectedFixes", Value::Bool(false));
    put("checkUpdatesInterval", Value::from(10));
    put("enableUpdates", Value::Bool(false));
    put("addDesktopShortcuts", Value::Bool(false));
    put("addStartMenuShortcuts", Value::Bool(false));
    put("autoInstallDxvk", Value::Bool(is_linux || is_mac));
    put("autoInstallVkd3d", Value::Bool(is_linux));
    put("autoInstallDxvkNvapi", Value::Bool(is_linux));
    put("addSteamShortcuts", Value::Bool(false));
    put("preferSystemLibs", Value::Bool(false));
    put("checkForUpdatesOnStartup", Value::Bool(!facts.is_flatpak));
    put("autoUpdateGames", Value::Bool(true));
    put("customWinePaths", Value::Array(Vec::new()));
    put("defaultInstallPath", text(&heroic_install));
    put("focusRow", Value::Null);
    put("dismissedSignInNotices", Value::Array(Vec::new()));
    put("trayIconVariant", Value::String("auto".to_string()));
    put(
        "defaultSteamPath",
        Value::String(steam_root_default(ctx, facts)),
    );
    put("loginBackgroundPath", Value::String(String::new()));
    put("defaultWinePrefix", text(&default_prefix_dir));
    put("defaultWinePrefixDir", text(&default_prefix_dir));
    put("hideChangelogsOnStartup", Value::Bool(false));
    put("language", Value::String("en".to_string()));
    put("maxWorkers", Value::from(0));
    put("minimizeOnLaunch", Value::Bool(false));
    put("nvidiaPrime", Value::Bool(false));
    put("enviromentOptions", Value::Array(Vec::new()));
    put("wrapperOptions", Value::Array(Vec::new()));
    put("showFps", Value::Bool(false));
    put("useGameMode", Value::Bool(facts.is_flatpak));
    put("wineCrossoverBottle", Value::String("GameLib".to_string()));
    put(
        "winePrefix",
        if is_windows {
            Value::String(String::new())
        } else {
            text(&shared_prefix)
        },
    );
    put("wineVersion", default_wine);
    put("enableEsync", Value::Bool(true));
    put("enableFsync", Value::Bool(is_linux));
    put("enableMsync", Value::Bool(is_mac));
    put("enableWineWayland", Value::Bool(false));
    put("enableHDR", Value::Bool(false));
    put("enableWoW64", Value::Bool(false));
    put("eacRuntime", Value::Bool(is_linux));
    put("gamepadRepeatDelay", Value::from(50));
    put("gamepadInitialRepeatDelay", Value::from(300));
    put("battlEyeRuntime", Value::Bool(is_linux));
    put("framelessWindow", Value::Bool(false));
    put("hideWindowOnProtocolLaunch", Value::Bool(true));
    put("beforeLaunchScriptPath", Value::String(String::new()));
    put("afterLaunchScriptPath", Value::String(String::new()));
    put("verboseLogs", Value::Bool(true));
    put("downloadProtonToSteam", Value::Bool(false));
    put("enableSteamNativeInstall", Value::Bool(true));
    put("steamExperimentalInstallApp", Value::Bool(false));
    put("advertiseAvxForRosetta", Value::Bool(is_mac && is_toolkit));
    put("noTrayIcon", Value::Bool(false));
    put("showValveProton", Value::Bool(false));
    put("steamGridDbApiKey", Value::String(String::new()));
    put("disableGOGPresence", Value::Bool(false));
    out
}

/// `migrateTrayIconVariant`: a valid stored variant wins, then the legacy boolean `darkTrayIcon`, else `auto`.
/// `prefix` with a leading `~` written as the home folder. A `~` anywhere else is part of the path (a Windows
/// 8.3 name such as `RUNNER~1`, or a folder a user named with one), so it stays. The TypeScript replaced the
/// first one anywhere.
fn expand_home(prefix: &str, home: &Path) -> String {
    match prefix.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", home.to_string_lossy()),
        None => prefix.to_string(),
    }
}

fn migrate_tray_icon_variant(stored: &Map<String, Value>) -> Value {
    if let Some(variant) = stored.get("trayIconVariant").and_then(Value::as_str) {
        if matches!(variant, "auto" | "light" | "dark") {
            return Value::String(variant.to_string());
        }
    }
    Value::String(
        match stored.get("darkTrayIcon") {
            Some(Value::Bool(true)) => "dark",
            Some(Value::Bool(false)) => "light",
            _ => "auto",
        }
        .to_string(),
    )
}

/// `isValidFocusRowSelection`.
fn is_valid_focus_row(value: &Value) -> bool {
    let Value::Object(map) = value else {
        return false;
    };
    let (Some(kind), Some(pick)) = (
        map.get("kind").and_then(Value::as_str),
        map.get("value").and_then(Value::as_str),
    ) else {
        return false;
    };
    matches!(kind, "view" | "collection" | "store" | "runnability")
        && !pick.is_empty()
        && (kind != "view" || matches!(pick, "all" | "installed" | "recentlyPlayed" | "favourites"))
}

/// `migrateFocusRowSelection`: a present key wins whatever its value (invalid is `null`); otherwise the
/// retired `libraryTopSection` seeds it.
fn migrate_focus_row(stored: &Map<String, Value>) -> Value {
    if let Some(present) = stored.get("focusRow") {
        return if is_valid_focus_row(present) {
            present.clone()
        } else {
            Value::Null
        };
    }
    let view = |value: &str| serde_json::json!({ "kind": "view", "value": value });
    match stored.get("libraryTopSection").and_then(Value::as_str) {
        Some("recently_played" | "recently_played_installed") => view("recentlyPlayed"),
        Some("favourites") => view("favourites"),
        _ => Value::Null,
    }
}

/// Settings GameLib no longer has (quick 261227-k0y). A v2 document keeps unknown keys by design, so a saved value
/// stays on disk; it is dropped as the settings are read, or it would reach the renderer and come back in
/// `runWineCommand`, whose strict `settings_game` check refuses an undeclared key.
const RETIRED_SETTINGS: [&str; 1] = ["disableUMU"];

fn drop_retired(settings: &mut Map<String, Value>) {
    for key in RETIRED_SETTINGS {
        settings.remove(key);
    }
}

/// `GlobalConfigV0.getSettings()` over the flushed store state: the stored `defaultSettings` merged over
/// the factory defaults, with the same read-side fix-ups.
///
/// A missing `config.json` is the factory defaults. A stored document without `winePrefix` (or, on a
/// legacy one, without `defaultWinePrefix`) answers no such key: the TS spread an `undefined` over the
/// factory value, which the JSON then drops. Windows always answers `winePrefix: ''`.
///
/// Unlike the TS, this never serves an in-memory cache: it reads what the store holds, which is what a
/// new process reads (RESEARCH Pattern 4).
pub fn global_settings_merged(ctx: &EngineCtx, facts: &SettingsFacts) -> Map<String, Value> {
    let path = ctx.paths.app_folder.join("config.json");
    let Some(entries) = read_doc(ctx, "settings/global", &path) else {
        return factory_defaults(ctx, facts);
    };
    // `stored.defaultSettings ?? {}`; a value that is not an object reads as no settings.
    let mut stored = entries
        .into_iter()
        .find(|(key, _)| key == "defaultSettings")
        .map(|(_, value)| value.to_value())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    drop_retired(&mut stored);
    let mut merged = factory_defaults(ctx, facts);
    for (key, value) in &stored {
        merged.insert(key.clone(), value.clone());
    }
    // The legacy `defaultWinePrefix` backs `defaultWinePrefixDir` when that is unset (no `~` expansion).
    if !stored.get("defaultWinePrefixDir").is_some_and(js_truthy) {
        match stored.get("defaultWinePrefix") {
            Some(legacy) => merged.insert("defaultWinePrefixDir".to_string(), legacy.clone()),
            None => merged.remove("defaultWinePrefixDir"),
        };
    }
    // `winePrefix`: from the stored value only, a leading `~` expanded; `''` on Windows.
    if ctx.platform == Platform::Windows {
        merged.insert("winePrefix".to_string(), Value::String(String::new()));
    } else {
        match stored.get("winePrefix").and_then(Value::as_str) {
            Some(prefix) => {
                merged.insert(
                    "winePrefix".to_string(),
                    Value::String(expand_home(prefix, &ctx.paths.user_home)),
                );
            }
            None => {
                merged.remove("winePrefix");
            }
        }
    }
    // Both read the raw stored object, never the merge (D-11).
    merged.insert(
        "trayIconVariant".to_string(),
        migrate_tray_icon_variant(&stored),
    );
    merged.insert("focusRow".to_string(), migrate_focus_row(&stored));
    merged
}

/// The global settings a game inherits, in `readSettings`'s order of declaration.
const GAME_INHERITED: [&str; 31] = [
    "autoInstallDxvk",
    "autoInstallDxvkNvapi",
    "autoInstallVkd3d",
    "DXVKFpsCap",
    "preferSystemLibs",
    "autoSyncSaves",
    "enableEsync",
    "enableMsync",
    "enableFSR",
    "enableFsync",
    "enableWineWayland",
    "enableHDR",
    "enableWoW64",
    "enableDXVKFpsLimit",
    "maxSharpness",
    "launcherArgs",
    "nvidiaPrime",
    "offlineMode",
    "wrapperOptions",
    "savesPath",
    "showFps",
    "showMangohud",
    "targetExe",
    "useGameMode",
    "battlEyeRuntime",
    "eacRuntime",
    "beforeLaunchScriptPath",
    "afterLaunchScriptPath",
    "gamescope",
    "verboseLogs",
    "advertiseAvxForRosetta",
];

/// `GameConfigV0.readSettings()`: the game's own settings over the global defaults it inherits.
///
/// The defaults come from [`global_settings_merged`]; `language` is always `''` and
/// `enableQuickSavesMenu` `false`. Off Windows the game inherits `wineVersion` and the global
/// `winePrefix` (the shared prefix when that is empty or absent), on macOS also `wineCrossoverBottle`;
/// a leading `~` in the game's own `winePrefix` expands to the home directory. On Windows none of those
/// three is merged and no `~` is expanded. A retired setting in the game's entry is dropped.
///
/// A game document that is not an object, or an entry for the app that is not one, reads as no settings.
pub fn game_settings(ctx: &EngineCtx, facts: &SettingsFacts, app_name: &str) -> Map<String, Value> {
    let global = global_settings_merged(ctx, facts);
    let mut defaults = Map::new();
    for key in GAME_INHERITED {
        if let Some(value) = global.get(key) {
            defaults.insert(key.to_string(), value.clone());
        }
    }
    // `[...enviromentOptions]`: a copy of the array.
    defaults.insert(
        "enviromentOptions".to_string(),
        match global.get("enviromentOptions") {
            Some(Value::Array(items)) => Value::Array(items.clone()),
            _ => Value::Array(Vec::new()),
        },
    );
    defaults.insert("language".to_string(), Value::String(String::new()));
    defaults.insert("enableQuickSavesMenu".to_string(), Value::Bool(false));

    let mut own = Map::new();
    if let Some(entries) = read_game_doc(ctx, app_name) {
        if let Some(Value::Object(entry)) = entries
            .into_iter()
            .find(|(key, _)| key == app_name)
            .map(|(_, value)| value.to_value())
        {
            own = entry;
        }
    }
    drop_retired(&mut own);

    if ctx.platform != Platform::Windows {
        if let Some(wine) = global.get("wineVersion") {
            defaults.insert("wineVersion".to_string(), wine.clone());
        }
        if ctx.platform == Platform::Mac {
            if let Some(bottle) = global.get("wineCrossoverBottle") {
                defaults.insert("wineCrossoverBottle".to_string(), bottle.clone());
            }
        }
        let shared = ctx
            .paths
            .user_home
            .join("Games")
            .join("GameLib")
            .join("Prefixes")
            .join("shared");
        defaults.insert(
            "winePrefix".to_string(),
            match global.get("winePrefix").filter(|p| js_truthy(p)) {
                Some(prefix) => prefix.clone(),
                None => text(&shared),
            },
        );
        if let Some(Value::String(prefix)) = own.get("winePrefix") {
            if prefix.starts_with('~') {
                let expanded = expand_home(prefix, &ctx.paths.user_home);
                own.insert("winePrefix".to_string(), Value::String(expanded));
            }
        }
    }
    for (key, value) in own {
        defaults.insert(key, value);
    }
    defaults
}

/// The game's `GamesConfig/<app>.json` entries; `None` when the document is absent (or the name is one the
/// host refuses). The file is read, never created (59-UAT G11).
fn read_game_doc(ctx: &EngineCtx, app_name: &str) -> Option<Vec<(String, Json)>> {
    let len = utf16_len(app_name);
    if !(1..=255).contains(&len) || app_name == ".." || app_name.contains(['/', '\\', '\0']) {
        return None;
    }
    let path = ctx
        .paths
        .app_folder
        .join("GamesConfig")
        .join(format!("{app_name}.json"));
    read_doc(ctx, &format!("GamesConfig/{app_name}"), &path)
}

/// `deriveEngineFromWine` (D-05..D-07, D-15): the override a stored Wine corresponds to, or Legacy.
pub fn derive_engine_from_wine(ctx: &EngineCtx, wine: Option<&Value>) -> EffectiveEngine {
    let Some(wine) = wine.filter(|w| w.is_object() || w.is_array()) else {
        return AUTOMATIC_DERIVED();
    };
    let kind = prop(wine, "type");
    if kind.and_then(Value::as_str) == Some("crossover") {
        return AUTOMATIC_DERIVED();
    }
    // `wine.name || wine.type`
    let label = match prop(wine, "name") {
        Some(name) if js_truthy(name) => Some(name.clone()),
        _ => kind.cloned(),
    };
    let bin = prop(wine, "bin").and_then(Value::as_str);
    let (true, Some(bin)) = (kind.and_then(Value::as_str) == Some("wine"), bin) else {
        return EffectiveEngine::Legacy { label };
    };
    if let Ok(table) = pins() {
        for pin in std::iter::once(&table.current).chain(table.previous.as_ref()) {
            if bin == pinned_engine_paths(ctx, pin).wine_bin {
                return EffectiveEngine::Override {
                    id: parse_engine_override_str(&format!("pinned:{}", pin.id)),
                    source: EngineSource::Derived,
                };
            }
        }
    }
    let release = wine_manager_releases(ctx).into_iter().find(|r| {
        is_installed_macos_release(r)
            && release_bin_dir(r).is_some_and(|dir| path_join(&[&dir, "wine"]) == bin)
    });
    if let Some(release) = release {
        let version = prop(&release, "version").map_or("undefined".to_string(), js_to_string);
        let id = parse_engine_override_str(&format!("wine-manager:{version}"));
        if id != AUTOMATIC {
            return EffectiveEngine::Override {
                id,
                source: EngineSource::Derived,
            };
        }
    }
    EffectiveEngine::Legacy { label }
}

/// How `resolve_effective_engine` reads a missing key.
pub struct ResolveOptions<'a> {
    /// A second key an older build stored the override under (`steamEngineOverride`).
    pub legacy_key: Option<&'a str>,
    /// Derive from the Wine when no key is stored.
    pub derive: bool,
}

/// `resolveEffectiveEngine`: a stored string key (even one outside the grammar) wins; then the
/// legacy key; then, when `derive`, the entry's own Wine or the inherited one.
pub fn resolve_effective_engine(
    ctx: &EngineCtx,
    entry: Option<&Map<String, Value>>,
    inherited: Option<&Value>,
    opts: &ResolveOptions<'_>,
) -> EffectiveEngine {
    if let Some(stored) = entry
        .and_then(|e| e.get("engineOverride"))
        .and_then(Value::as_str)
    {
        return stored_override(parse_engine_override_str(stored));
    }
    let legacy = opts
        .legacy_key
        .filter(|key| !key.is_empty())
        .and_then(|key| entry.and_then(|e| e.get(key)))
        .and_then(Value::as_str);
    if let Some(legacy) = legacy {
        return stored_override(parse_engine_override_str(legacy));
    }
    if opts.derive {
        // `entry?.wineVersion ?? inheritedWine`
        let own = entry
            .and_then(|e| e.get("wineVersion"))
            .filter(|w| !w.is_null());
        return derive_engine_from_wine(ctx, own.or(inherited));
    }
    AUTOMATIC_DERIVED()
}

/// `readEngineForGame` (CR-05): the single source of truth for a game's engine. A global Engine pick
/// reaches games only through new installs (D-09); an existing game with no key derives from its own
/// or the inherited global `wineVersion`. A bottle-runtime store never derives.
pub fn read_engine_for_game(ctx: &EngineCtx, runner: &str, app_name: &str) -> EffectiveEngine {
    let entry = read_stored_game_config(ctx, app_name);
    if uses_bottle_runtime(runner) {
        return resolve_effective_engine(
            ctx,
            entry.as_ref(),
            None,
            &ResolveOptions {
                legacy_key: Some("steamEngineOverride"),
                derive: false,
            },
        );
    }
    let inherited = match entry
        .as_ref()
        .is_some_and(|e| e.contains_key("wineVersion"))
    {
        true => None,
        false => global_settings(ctx).get("wineVersion").cloned(),
    };
    resolve_effective_engine(
        ctx,
        entry.as_ref(),
        inherited.as_ref(),
        &ResolveOptions {
            legacy_key: None,
            derive: true,
        },
    )
}

/// `resolveGlobalEngine` (D-09): the global default derives the same way as a game.
pub fn resolve_global_engine(ctx: &EngineCtx, settings: &Map<String, Value>) -> EffectiveEngine {
    if let Some(stored) = settings.get("engineOverride").and_then(Value::as_str) {
        return stored_override(parse_engine_override(&Value::String(stored.to_string())));
    }
    derive_engine_from_wine(ctx, settings.get("wineVersion"))
}
