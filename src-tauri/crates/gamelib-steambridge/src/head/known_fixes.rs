//! The bridge's per-game known-fix applier (97-07, SC2), ported from `bridgeKnownFixes.ts`, `bottleDllOverrides.ts`,
//! `gameMakerRunner.ts` and `withUserGameEnv` (`gameBridgeWineLaunch.ts`).
//!
//! The fix data is read through `gamelib_knownfix::reader` (the one owner of the layers: local over bundled over remote
//! for tier 1, bundled and local only for tier 2); the registry step, the overlay env, the winetricks install and every
//! wine command go through a [`KnownFixPorts`] fill, so the decisions here are plain functions a golden replay holds to
//! the recordings. Built dark (D-13): `head::run` (97-10) is the caller, and nothing calls it live until the 97.3 cutover.
//!
//! **What [`apply`] does, in the TypeScript's order.** No fix and no profile: only the GameMaker default. Otherwise: the
//! tier-2 registry and dllOverrides first (one port call, Rust reads the profile itself); the tier-1 winetricks verbs
//! (status `winetricks`, an invalid verb skipped); the tier-1 `runInPrefix` entries (an install root is required, an entry
//! must resolve inside it, a non-zero exit is logged); the tier-1 env appended after the user's own entries; the GStreamer
//! overlay env resolved against the merged env; the GameMaker default when `CX_GRAPHICS_BACKEND` is set by nobody.
//!
//! **Precedence.** User env beats tier 1 (it comes first and a later same-named entry wins, as `setupEnvVars` applies the
//! list), tier 1 beats the GameMaker default (the default is only considered when the merged env does not name the
//! backend, so a pinned title is never scanned). A fix env naming `CX_BOTTLE` is appended, not filtered: the bottle comes
//! from the settings and the wine env builder applies `CX_BOTTLE` last, so a fix can never redirect it (T-97-15).
//!
//! **It never fails** (`applySteamBridgeKnownFixes` never rejected): each step that errs logs one fixed-wording line and
//! the launch keeps the settings it had. Tier-2 data (registry, dllOverrides, overlays, shimFeatures) is only ever read
//! through `read_known_fix_profile`, which never reads the remote layer (T-97-16).
//!
//! **Deltas from the TypeScript** (named, none a behaviour change a player can see):
//! - tier-1 `envVariables` and `shimFeatures` entries are walked in key-sorted order, not the file's order: the
//!   reader hands the fix on as a `serde_json::Value`, whose objects iterate sorted (the same order
//!   `gamelib-launch`'s `known_fix_env` has always had). Distinct keys are independent in the wine environment;
//! - a `runInPrefix` or `winetricks` value that is not a list runs nothing (the TypeScript threw and dropped every
//!   other fix step of the launch), and a `runInPrefix` entry that is not a string is skipped with a warning;
//! - a `runInPrefix` entry that exists is also contained by its real path (T-97-14), so a link inside the install root
//!   cannot lead out of it; an entry that does not exist is contained lexically, as before;
//! - the log lines name no path (T-28-04): the GameMaker detector's three lines and the PE scan's failure line omit the
//!   exe path the TypeScript printed;
//! - the DLL-override warning logs the exit code and no stderr (WR-04, 97.1-13): wine prints bottle and prefix paths there,
//!   where the TypeScript printed the first 200 units of it.
//!
//! Secret hygiene (T-28-04): a line names an app id, a fix key or a fixed word and never a path.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use gamelib_engine::bottles::paths::{bottle_dir, is_inside};
use gamelib_engine::jsutil::{js_to_string, js_truthy, path_join, utf16_len};
use gamelib_knownfix::catalogue::catalogue;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::godot::{self, NVAPI_DLL};
use gamelib_knownfix::launch::read_launch_overrides;
use gamelib_knownfix::overlay::env::log_known_fix_env;
use gamelib_knownfix::overlay::env::EnvLine;
use gamelib_knownfix::reader::{read_known_fix_profile, read_known_fixes};
use gamelib_knownfix::types::Runner;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::ports::KnownFixPorts;
use super::prod::HEAD_BLOCKING_REGISTRANT;

/// `GAMEMAKER_MSAA_PROBE`: the string the GameMaker D3D11 runner's MSAA probe leaves in its exe.
pub const GAMEMAKER_MSAA_PROBE: &str = "GR_D3D_Device->CheckMultisampleQualityLevels";

/// `MAX_EXE_SCAN_BYTES`: an exe over this is not scanned (`GameMakerSignals` answers `data.win` only).
pub const MAX_EXE_SCAN_BYTES: u64 = 512 * 1024 * 1024;

/// Where the byte probe reads the exe from: one chunk at a time, so a large exe is never held whole in memory.
const PROBE_CHUNK: usize = 1024 * 1024;

/// The source the GameMaker default names in the applied-env line.
const GAMEMAKER_SOURCE: &str = "GameMaker D3D11 runner default: data.win + d3d11.dll import + CheckMultisampleQualityLevels probe";

/// The env var the GameMaker default sets, and the value it sets it to.
const GRAPHICS_BACKEND_KEY: &str = "CX_GRAPHICS_BACKEND";
const GRAPHICS_BACKEND_DXVK: &str = "dxvk";

/// The only shim feature the catalogue holds (spike 034), at most [`MAX_WGL_PATTERNS`] patterns of 1 to 62 name
/// characters and an optional trailing `*`.
const WGL_FEATURE: &str = "wgl.hideExtensions";
const MAX_WGL_PATTERNS: usize = 16;

// ---------------------------------------------------------------------------------------------
// Logging and small JS twins
// ---------------------------------------------------------------------------------------------

fn log_warn(fix: &KnownFixCtx, line: &str) {
    if let Some(log) = fix.engine.log.as_ref() {
        log.warn(line);
    }
}

/// `String(error)` of a port's fixed word, as the TypeScript printed a caught `Error`.
fn js_error(word: &str) -> String {
    format!("Error: {word}")
}

/// The first `units` UTF-16 units of `text` (`text.slice(0, units)`); a character that straddles the cut is dropped.
fn utf16_prefix(text: &str, units: usize) -> String {
    let mut used = 0usize;
    let mut out = String::new();
    for c in text.chars() {
        used += c.len_utf16();
        if used > units {
            break;
        }
        out.push(c);
    }
    out
}

/// The JSON kind of a value as a warning phrases it, never the value itself.
fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Array(_) => "a list",
        Value::String(_) => "a string",
        Value::Number(_) => "a number",
        Value::Bool(_) => "a boolean",
        Value::Object(_) => "an object",
    }
}

/// A key as a warning shows it: JSON-escaped so a control character cannot break the log line, cut at 64 UTF-16 units.
fn shown_key(key: &str) -> String {
    let json = serde_json::to_string(key).unwrap_or_default();
    let escaped = json
        .strip_prefix('"')
        .and_then(|j| j.strip_suffix('"'))
        .unwrap_or(&json);
    if utf16_len(escaped) > 64 {
        format!("{}...", utf16_prefix(escaped, 64))
    } else {
        escaped.to_string()
    }
}

/// `lastEnvOption`: the last entry named `key` wins, as `setupEnvVars` applies the list.
fn last_env<'a>(options: &'a [EnvEntry], key: &str) -> Option<&'a str> {
    options
        .iter()
        .rev()
        .find(|o| o.key == key)
        .map(|o| o.value.as_str())
}

/// The wine flavour as the settings spell it (`crossover`, `wine`, ...).
fn wine_type_word(settings: &GameSettingsView) -> String {
    match serde_json::to_value(settings.wine_version.kind) {
        Ok(Value::String(word)) => word,
        _ => String::new(),
    }
}

/// The settings as the TypeScript object the ports are handed: the three members every bridge bottle settings holds
/// (`wineVersion`, `wineCrossoverBottle`, `enviromentOptions`), `winePrefix` when the caller set one, and every other
/// member the view carries only when it is not its default, so the object decodes back to the same view.
pub fn settings_value(settings: &GameSettingsView) -> Value {
    let mut map = Map::new();
    map.insert(
        "wineVersion".to_string(),
        serde_json::to_value(&settings.wine_version).unwrap_or(Value::Null),
    );
    map.insert(
        "wineCrossoverBottle".to_string(),
        json!(settings.wine_crossover_bottle),
    );
    map.insert(
        "enviromentOptions".to_string(),
        Value::Array(
            settings
                .environment_options
                .iter()
                .map(|e| json!({ "key": e.key, "value": e.value }))
                .collect(),
        ),
    );
    if !settings.wine_prefix.is_empty() {
        map.insert("winePrefix".to_string(), json!(settings.wine_prefix));
    }
    let flags = [
        ("nvidiaPrime", settings.nvidia_prime),
        ("showFps", settings.show_fps),
        ("enableDXVKFpsLimit", settings.enable_dxvk_fps_limit),
        ("enableFSR", settings.enable_fsr),
        ("enableEsync", settings.enable_esync),
        ("enableMsync", settings.enable_msync),
        ("enableFsync", settings.enable_fsync),
        ("enableWineWayland", settings.enable_wine_wayland),
        ("enableHDR", settings.enable_hdr),
        ("enableWoW64", settings.enable_wow64),
        ("autoInstallDxvkNvapi", settings.auto_install_dxvk_nvapi),
        ("eacRuntime", settings.eac_runtime),
        ("battlEyeRuntime", settings.battleye_runtime),
        ("verboseLogs", settings.verbose_logs),
        ("preferSystemLibs", settings.prefer_system_libs),
        ("advertiseAvxForRosetta", settings.advertise_avx_for_rosetta),
    ];
    for (name, on) in flags {
        if on {
            map.insert(name.to_string(), Value::Bool(true));
        }
    }
    if !settings.dxvk_fps_cap.is_empty() {
        map.insert("DXVKFpsCap".to_string(), json!(settings.dxvk_fps_cap));
    }
    if let Some(sharpness) = &settings.max_sharpness {
        map.insert("maxSharpness".to_string(), Value::Number(sharpness.clone()));
    }
    Value::Object(map)
}

/// `getBottleDir` of the bridge bottle `settings` name, `None` when it names none.
fn bottle_dir_of(fix: &KnownFixCtx, settings: &GameSettingsView) -> Option<String> {
    (!settings.wine_crossover_bottle.is_empty())
        .then(|| bottle_dir(&fix.engine.paths.user_home, &settings.wine_crossover_bottle))
}

// ---------------------------------------------------------------------------------------------
// The shim's feature lines
// ---------------------------------------------------------------------------------------------

/// `^[A-Za-z0-9_]{1,62}\*?$`.
fn is_wgl_pattern(pattern: &str) -> bool {
    let name = pattern.strip_suffix('*').unwrap_or(pattern);
    (1..=62).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `fix.<feature>=<value>` lines for `gamelib_bridge.cfg` from the tier-2 profile's `shimFeatures`
/// (`steamShimFeatureCfgLines`). An unknown feature or an invalid parameter is dropped with a warning, never passed to the
/// shim. The profile is read bundled and local only.
pub fn shim_feature_cfg_lines(fix: &KnownFixCtx, app_id: &str) -> Vec<String> {
    let Some(features) =
        read_known_fix_profile(fix, app_id, Runner::Steam).and_then(|p| p.shim_features)
    else {
        return Vec::new();
    };
    // `Object.entries` of a list is its index keys, so a list is walked as an object whose keys are `0`, `1`, ...
    let entries: Vec<(String, Value)> = match &features {
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v.clone()))
            .collect(),
        _ => {
            log_warn(
                fix,
                &format!("Steam {app_id}: shimFeatures is not an object, ignoring it"),
            );
            return Vec::new();
        }
    };
    let mut lines = Vec::new();
    for (name, value) in entries {
        if name != WGL_FEATURE {
            log_warn(
                fix,
                &format!("Steam {app_id}: unknown shim feature '{name}', ignoring it"),
            );
            continue;
        }
        let patterns: Option<Vec<&str>> = value.as_array().and_then(|items| {
            items
                .iter()
                .map(|p| p.as_str().filter(|p| is_wgl_pattern(p)))
                .collect()
        });
        match patterns {
            Some(patterns) if !patterns.is_empty() && patterns.len() <= MAX_WGL_PATTERNS => {
                lines.push(format!("fix.{name}={}", patterns.join(",")));
            }
            _ => log_warn(
                fix,
                &format!(
                    "Steam {app_id}: invalid {name} patterns {}, ignoring the feature",
                    serde_json::to_string(&value).unwrap_or_default()
                ),
            ),
        }
    }
    lines
}

// ---------------------------------------------------------------------------------------------
// The launch command parts
// ---------------------------------------------------------------------------------------------

/// The non-DRM bridge wine command parts (`steamBridgeLaunchCommandParts`): the known fix's `exeOverride`, contained to
/// `install_root`, replaces `exe`, and its `launchArgs` follow. `steam_args` (what Steam starts `exe` with) come before
/// them, and are left out when the fix names another exe: they were written for the one it replaces. An override that is missing, escapes the install root or
/// cannot be checked (no install root) is logged by the reader and ignored, so the default exe stays. Never fails.
pub fn launch_command_parts(
    fix: &KnownFixCtx,
    app_id: &str,
    exe: &Path,
    install_root: Option<&Path>,
    steam_args: &[String],
) -> Vec<String> {
    let overrides = read_launch_overrides(
        fix,
        app_id,
        Runner::Steam,
        install_root.map(|p| p.to_string_lossy()).as_deref(),
    );
    let mut parts = match overrides.exe_override {
        Some(other) => vec![other],
        None => {
            let mut parts = vec![exe.to_string_lossy().into_owned()];
            parts.extend(steam_args.iter().cloned());
            parts
        }
    };
    parts.extend(overrides.launch_args);
    parts
}

// ---------------------------------------------------------------------------------------------
// The per-game env
// ---------------------------------------------------------------------------------------------

/// `withUserGameEnv`: the bridge bottle settings are the global settings plus the bottle fields, so the game's own
/// per-game env never reached a bridge launch. A per-game key replaces a same-named base entry (case-insensitive);
/// every other base entry stays. No per-game env gives the base back unchanged.
pub fn with_user_game_env(base: GameSettingsView, user_env: &[EnvEntry]) -> GameSettingsView {
    if user_env.is_empty() {
        return base;
    }
    let user_keys: BTreeSet<String> = user_env.iter().map(|e| e.key.to_uppercase()).collect();
    let mut out = base;
    out.environment_options
        .retain(|e| !user_keys.contains(&e.key.to_uppercase()));
    out.environment_options.extend(user_env.iter().cloned());
    out
}

// ---------------------------------------------------------------------------------------------
// The DLL override table
// ---------------------------------------------------------------------------------------------

/// One measured per-title DLL override: the DLLs set to the disabled value, scoped to the game's exe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeDllOverride {
    pub dlls: &'static [&'static str],
    pub exe: Option<&'static str>,
}

/// `BRIDGE_BOTTLE_DLL_OVERRIDES` (53-19). Overlooting 3410180 (Godot 4.4) loads `nvapi64.dll` and calls through its
/// results without a NULL check; CrossOver's builtin nvapi64 cannot load its backend, so the game faults before the shim
/// is entered. Disabling it makes `LoadLibraryA` fail, so Godot skips the whole NvAPI block (measured, D-53-06: one
/// title, one measured entry, scoped to the game's exe; there is deliberately no bottle-wide default).
pub const BRIDGE_BOTTLE_DLL_OVERRIDES: &[(&str, BridgeDllOverride)] = &[(
    "3410180",
    BridgeDllOverride {
        dlls: &["nvapi64"],
        exe: Some("Overlooting.exe"),
    },
)];

/// `buildOverrideCommandParts`: `reg add <key> /v <dll> /t REG_SZ /d "" /f`. An empty value is the disabled override.
fn override_command_parts(dll: &str, exe: Option<&str>) -> Vec<String> {
    let key = match exe {
        Some(exe) => format!("HKEY_CURRENT_USER\\Software\\Wine\\AppDefaults\\{exe}\\DllOverrides"),
        None => "HKEY_CURRENT_USER\\Software\\Wine\\DllOverrides".to_string(),
    };
    [
        "reg", "add", &key, "/v", dll, "/t", "REG_SZ", "/d", "", "/f",
    ]
    .iter()
    .map(|part| part.to_string())
    .collect()
}

/// `applyBridgeBottleDllOverrides`: the table's entry for `app_id`, written into the bridge bottle through one `reg add
/// ... /f` wine command per DLL. Idempotent (`/f`), so it runs on every launch with no ledger. Only an app id of digits
/// is looked up. Never fails: a write that does not exit with code 0 logs a warning and the launch continues. The
/// settings come back as they went in.
pub async fn apply_dll_overrides(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: GameSettingsView,
) -> GameSettingsView {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return settings;
    }
    let Some((_, entry)) = BRIDGE_BOTTLE_DLL_OVERRIDES
        .iter()
        .find(|(id, _)| *id == app_id)
    else {
        return settings;
    };
    write_dll_overrides(ports, fix, app_id, &settings, entry.dlls, entry.exe).await;
    settings
}

/// The Godot default (`gamelib_knownfix::godot`): nvapi64 disabled for `exe` when it is a Godot game, the bridge is the
/// CrossOver path and neither the bottle nor the app's profile says anything about the DLL. Never fails.
pub async fn apply_godot_default(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: &GameSettingsView,
    exe: &Path,
) {
    if wine_type_word(settings) != "crossover" {
        return;
    }
    let Some(bottle) = bottle_dir_of(fix, settings) else {
        return;
    };
    let profile = read_known_fix_profile(fix, app_id, Runner::Steam);
    let label = format!("Steam {app_id}");
    if let Some(name) =
        godot::exe_to_override(fix, &label, exe, Path::new(&bottle), profile.as_ref()).await
    {
        write_dll_overrides(ports, fix, app_id, settings, &[NVAPI_DLL], Some(&name)).await;
    }
}

/// One `reg add ... /f` per DLL into the bridge bottle. A write that does not exit with code 0 logs a warning.
async fn write_dll_overrides(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: &GameSettingsView,
    dlls: &[&str],
    exe: Option<&str>,
) {
    let value = settings_value(settings);
    for dll in dlls {
        let parts = override_command_parts(dll, exe);
        match ports.run_wine(value.clone(), parts, true).await {
            Ok(run) if run.code == Some(0) => {}
            Ok(run) => {
                // Wine prints bottle and prefix paths on its stderr, so the warning carries the exit code and no stderr
                // (T-28-04, WR-04).
                let code = run
                    .code
                    .map_or_else(|| "null".to_string(), |c| c.to_string());
                log_warn(
                    fix,
                    &format!(
                        "Steam {app_id}: DLL override {dll} did not confirm success (code={code})"
                    ),
                );
            }
            Err(error) => log_warn(
                fix,
                &format!(
                    "Steam {app_id}: DLL override {dll} threw: {}",
                    js_error(&error)
                ),
            ),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The GameMaker D3D11 runner default
// ---------------------------------------------------------------------------------------------

/// What the GameMaker detector found. `matched` is the three signals together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameMakerSignals {
    pub matched: bool,
    pub data_win: bool,
    pub d3d11_import: bool,
    pub msaa_probe: bool,
}

impl GameMakerSignals {
    fn of(data_win: bool, d3d11_import: bool, msaa_probe: bool) -> GameMakerSignals {
        GameMakerSignals {
            matched: data_win && d3d11_import && msaa_probe,
            data_win,
            d3d11_import,
            msaa_probe,
        }
    }
}

/// What a scan of the exe for the probe answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Probe {
    Found,
    Absent,
    /// The scan was told to stop before it reached an answer.
    Stopped,
}

/// Whether `path` holds [`GAMEMAKER_MSAA_PROBE`] (`buffer.includes(probe, 0, 'latin1')`), read one chunk at a time with
/// the last bytes of each chunk carried over, so a probe that straddles two reads is still found. `stop` is read before
/// each chunk.
fn file_contains_probe(path: &Path, stop: &CancellationToken) -> std::io::Result<Probe> {
    let needle = GAMEMAKER_MSAA_PROBE.as_bytes();
    let mut file = File::open(path)?;
    let mut window: Vec<u8> = Vec::with_capacity(PROBE_CHUNK + needle.len());
    let mut chunk = vec![0u8; PROBE_CHUNK];
    loop {
        if stop.is_cancelled() {
            return Ok(Probe::Stopped);
        }
        let read = file.read(&mut chunk)?;
        if read == 0 {
            return Ok(Probe::Absent);
        }
        window.extend_from_slice(&chunk[..read]);
        if window.windows(needle.len()).any(|w| w == needle) {
            return Ok(Probe::Found);
        }
        let keep = needle.len() - 1;
        if window.len() > keep {
            window.drain(..window.len() - keep);
        }
    }
}

/// [`file_contains_probe`] on the blocking pool (WR-07: the exe may be [`MAX_EXE_SCAN_BYTES`] long), holding a shutdown
/// registrant while it reads. A quit stops it, and so does a dropped caller.
async fn scan_for_probe(fix: &KnownFixCtx, exe: &Path) -> std::io::Result<Probe> {
    let stop = fix.engine.shutdown.token().child_token();
    let _stops_the_scan = stop.clone().drop_guard();
    let held = fix.engine.shutdown.register(HEAD_BLOCKING_REGISTRANT);
    let exe = exe.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let _held = held;
        file_contains_probe(&exe, &stop)
    })
    .await
    .unwrap_or_else(|_| Err(std::io::Error::other("the scan task was lost")))
}

/// A missing path: not there, or a parent that is no directory.
fn is_absent(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    )
}

/// `detectGameMakerD3d11Runner` (quick 261028-k7l): the GameMaker D3D11 runner probes MSAA with
/// `GR_D3D_Device->CheckMultisampleQualityLevels`, which fails under CrossOver's D3DMetal; DXVK answers it. ALL THREE
/// signals must hold: a `data.win` file beside the exe, `d3d11.dll` in the exe's PE import table (case-insensitive, read
/// through the port), and the MSAA probe string in the exe's bytes (bounded by [`MAX_EXE_SCAN_BYTES`]). Never fails: a
/// failure logs a warning and reports no match. A quit during the scan of the bytes answers `data.win` only, so no match,
/// logs nothing and asks for no import scan: the head run is dropped by the same token, so nothing uses the answer.
pub async fn detect_gamemaker_d3d11_runner(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    exe: &Path,
) -> GameMakerSignals {
    let data_win = exe.parent().unwrap_or(Path::new("")).join("data.win");
    match std::fs::metadata(&data_win) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return GameMakerSignals::of(false, false, false),
        Err(error) => {
            if !is_absent(&error) {
                log_warn(
                    fix,
                    &format!(
                        "GameMaker runner detection could not stat data.win: {}",
                        error.kind()
                    ),
                );
            }
            return GameMakerSignals::of(false, false, false);
        }
    }
    match std::fs::metadata(exe) {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_EXE_SCAN_BYTES => {}
        Ok(_) => {
            log_warn(
                fix,
                &format!(
                    "GameMaker runner detection skipped the exe: not a regular file or larger than {MAX_EXE_SCAN_BYTES} bytes"
                ),
            );
            return GameMakerSignals::of(true, false, false);
        }
        Err(error) => {
            log_warn(
                fix,
                &format!(
                    "GameMaker runner detection failed for the exe: {}",
                    error.kind()
                ),
            );
            return GameMakerSignals::of(true, false, false);
        }
    }
    // The exe's bytes are read first and the import scan second, as the TypeScript did; a read that fails keeps the
    // scan from being asked.
    let msaa_probe = match scan_for_probe(fix, exe).await {
        Ok(Probe::Found) => true,
        Ok(Probe::Absent) => false,
        Ok(Probe::Stopped) => return GameMakerSignals::of(true, false, false),
        Err(error) => {
            log_warn(
                fix,
                &format!(
                    "GameMaker runner detection failed for the exe: {}",
                    error.kind()
                ),
            );
            return GameMakerSignals::of(true, false, false);
        }
    };
    let d3d11_import = match ports.pe_imported_dlls(exe.to_path_buf()).await {
        Ok(reply) => reply
            .get("names")
            .and_then(Value::as_array)
            .is_some_and(|names| {
                names
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|n| n.eq_ignore_ascii_case("d3d11.dll"))
            }),
        Err(error) => {
            log_warn(
                fix,
                &format!(
                    "readPeImportedDllNames: rust scan failed: {}",
                    js_error(&error)
                ),
            );
            false
        }
    };
    GameMakerSignals::of(true, d3d11_import, msaa_probe)
}

/// `gameMakerGraphicsDefault`: the default env entry, or `None` unless the bridge is the CrossOver path,
/// `CX_GRAPHICS_BACKEND` is unset in `env_so_far` (checked BEFORE scanning, so a pinned title is never scanned) and the
/// detector matches.
async fn gamemaker_graphics_default(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    settings: &GameSettingsView,
    env_so_far: &[EnvEntry],
    exe: Option<&Path>,
) -> Option<EnvLine> {
    let exe = exe?;
    if wine_type_word(settings) != "crossover" {
        return None;
    }
    if last_env(env_so_far, GRAPHICS_BACKEND_KEY).is_some() {
        return None;
    }
    if !detect_gamemaker_d3d11_runner(ports, fix, exe).await.matched {
        return None;
    }
    Some(EnvLine {
        key: GRAPHICS_BACKEND_KEY.to_string(),
        value: GRAPHICS_BACKEND_DXVK.to_string(),
        source: GAMEMAKER_SOURCE.to_string(),
    })
}

// ---------------------------------------------------------------------------------------------
// The tier-1 env
// ---------------------------------------------------------------------------------------------

/// The tier-1 `envVariables` of a fix as env entries, under the shape rule of `known_fix_env` (quick 261129-cn8). The
/// reader hands the file's value on unchecked: a value that is not an object gives no entries and one warning; inside an
/// object a string is kept, a number or boolean is kept as its `String()` text, and a null, list or object value is
/// dropped with one warning for its key. A warning names the key and the JSON kind and never a value.
fn tier1_env_entries(fix: &KnownFixCtx, app_id: &str, raw: Option<&Value>) -> Vec<EnvEntry> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Value::Object(map) = raw else {
        log_warn(
            fix,
            &format!(
                "Steam {app_id}: 'envVariables' must be an object of string values, ignoring {}.",
                json_kind(raw)
            ),
        );
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (key, value) in map {
        match value {
            Value::String(text) => entries.push(EnvEntry {
                key: key.clone(),
                value: text.clone(),
            }),
            Value::Number(_) | Value::Bool(_) => entries.push(EnvEntry {
                key: key.clone(),
                value: js_to_string(value),
            }),
            other => log_warn(
                fix,
                &format!(
                    "Steam {app_id}: 'envVariables' value '{}' must be a string, ignoring {}.",
                    shown_key(key),
                    json_kind(other)
                ),
            ),
        }
    }
    entries
}

/// The env keys the overlay resolver takes base values for (`KNOWN_FIX_OVERLAY_BASE_ENV_KEYS`): each target's env var,
/// then `GST_PLUGIN_PATH_1_0`, which shadows `GST_PLUGIN_PATH`.
fn overlay_base_env_keys() -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = catalogue()
        .map(|c| c.target_env.values().cloned().collect())
        .unwrap_or_default();
    keys.insert("GST_PLUGIN_PATH_1_0".to_string());
    keys
}

/// The GStreamer overlay env of the app's tier-2 profile (`settleKnownFixOverlayEnv` over `resolveKnownFixOverlayEnv`):
/// the reply's entries, or none, with a warning, when the call failed or the reply was not a map of strings.
async fn overlay_env_entries(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    label: &str,
    settings: &GameSettingsView,
    merged: &[EnvEntry],
) -> Vec<EnvEntry> {
    let mut base_values = BTreeMap::new();
    for key in overlay_base_env_keys() {
        let value = last_env(merged, &key)
            .map(str::to_string)
            .or_else(|| ports.process_env(&key));
        if let Some(value) = value {
            base_values.insert(key, value);
        }
    }
    let reply = ports
        .resolve_overlay_env(
            app_id.to_string(),
            label.to_string(),
            Some(wine_type_word(settings)),
            base_values,
        )
        .await;
    match reply {
        Ok(Value::Object(map)) if map.values().all(Value::is_string) => map
            .iter()
            .filter_map(|(key, value)| {
                Some(EnvEntry {
                    key: key.clone(),
                    value: value.as_str()?.to_string(),
                })
            })
            .collect(),
        Ok(_) => {
            log_warn(
                fix,
                &format!(
                    "{label}: overlay env came back in an unexpected shape; launching without it"
                ),
            );
            Vec::new()
        }
        Err(error) => {
            log_warn(
                fix,
                &format!(
                    "{label}: overlay env failed: {}; launching without it",
                    js_error(&error)
                ),
            );
            Vec::new()
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The tier-1 winetricks verbs and runInPrefix entries
// ---------------------------------------------------------------------------------------------

/// The `gameStatusUpdate` frame a fix step sends (`sendGameStatusUpdate`).
fn send_status(ports: &dyn KnownFixPorts, app_id: &str, status: &str, context: Option<&str>) {
    let mut payload = json!({ "appName": app_id, "runner": "steam", "status": status });
    if let Some(context) = context {
        payload["context"] = json!(context);
    }
    ports.send_status(payload);
}

/// The elements of a fix's list value; anything that is not a list holds none.
fn list_of(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The tier-1 winetricks verbs, installed in the bridge bottle's own prefix (the settings carry the global one).
async fn run_winetricks(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: &GameSettingsView,
    winetricks: &Value,
) {
    send_status(ports, app_id, "winetricks", None);
    let mut in_bottle = settings.clone();
    if let Some(dir) = bottle_dir_of(fix, settings) {
        in_bottle.wine_prefix = dir;
    }
    let mut verbs: Vec<String> = Vec::new();
    for verb in list_of(winetricks) {
        match verb.as_str() {
            Some(text) if !text.is_empty() && !text.starts_with('-') => {
                verbs.push(text.to_string())
            }
            _ => log_warn(
                fix,
                &format!(
                    "Steam {app_id}: skipping invalid winetricks verb {}",
                    serde_json::to_string(verb).unwrap_or_default()
                ),
            ),
        }
    }
    if verbs.is_empty() {
        return;
    }
    match ports
        .winetricks_install(
            settings_value(&in_bottle),
            app_id.to_string(),
            verbs.clone(),
        )
        .await
    {
        Ok(outcomes) => {
            for (index, verb) in verbs.iter().enumerate() {
                let outcome = outcomes.get(index).map_or("undefined", String::as_str);
                if outcome != "installed" {
                    log_warn(
                        fix,
                        &format!("Steam {app_id}: winetricks {verb} did not install ({outcome})"),
                    );
                }
            }
        }
        Err(error) => log_warn(
            fix,
            &format!(
                "Steam {app_id}: winetricks {} threw: {}",
                verbs.join(", "),
                js_error(&error)
            ),
        ),
    }
}

/// Whether `full` is a path strictly inside `root` (T-97-14): lexically, and, when the target exists, by its real path
/// too, so a link inside the install root cannot lead out of it. An entry that does not exist is contained lexically
/// (a missing file cannot be linked out of the root, and wine will not run it).
fn contained_in_install_root(root: &str, full: &str) -> bool {
    if !is_inside(root, full) {
        return false;
    }
    match (std::fs::canonicalize(full), std::fs::canonicalize(root)) {
        (Ok(real_full), Ok(real_root)) => {
            real_full != real_root && real_full.starts_with(&real_root)
        }
        _ => true,
    }
}

/// The tier-1 `runInPrefix` entries: each program run through one wine command in the bridge bottle, `wait`, the `run`
/// verb. An install root is required, and an entry must resolve inside it.
async fn run_in_prefix(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: &GameSettingsView,
    entries: &Value,
    install_root: Option<&Path>,
) {
    let Some(install_root) = install_root else {
        log_warn(
            fix,
            &format!("Steam {app_id}: skipping runInPrefix fixes, install root unknown"),
        );
        return;
    };
    send_status(ports, app_id, "redist", Some("FIXES"));
    let root = install_root.to_string_lossy().into_owned();
    let value = settings_value(settings);
    for entry in list_of(entries) {
        let Some(entry) = entry.as_str() else {
            log_warn(
                fix,
                &format!("Steam {app_id}: skipping a runInPrefix entry that is not a string"),
            );
            continue;
        };
        let full = if Path::new(entry).is_absolute() {
            path_join(&[entry])
        } else {
            path_join(&[&root, entry])
        };
        if !contained_in_install_root(&root, &full) {
            log_warn(
                fix,
                &format!(
                    "Steam {app_id}: skipping runInPrefix entry {entry}, outside the install root"
                ),
            );
            continue;
        }
        match ports.run_wine(value.clone(), vec![full], true).await {
            Ok(run) => {
                if let Some(code) = run.code.filter(|c| *c != 0) {
                    log_warn(
                        fix,
                        &format!("Steam {app_id}: runInPrefix {entry} exited with code {code}"),
                    );
                }
            }
            Err(error) => log_warn(
                fix,
                &format!(
                    "Steam {app_id}: runInPrefix {entry} threw: {}",
                    js_error(&error)
                ),
            ),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The applier
// ---------------------------------------------------------------------------------------------

/// `applySteamBridgeKnownFixes`: applies the app's known fixes to the bridge bottle `settings` and answers the settings
/// the launch runs with. `install_root` is the game's folder inside the bottle (`None` when unknown) and `exe` the launch
/// exe the GameMaker default scans (`None` skips the scan). Never fails (see the module doc).
pub async fn apply(
    ports: &dyn KnownFixPorts,
    fix: &KnownFixCtx,
    app_id: &str,
    settings: GameSettingsView,
    install_root: Option<&Path>,
    exe: Option<&Path>,
) -> GameSettingsView {
    let label = format!("Steam {app_id}");
    let fixes = read_known_fixes(fix, app_id, Runner::Steam);
    let profile = read_known_fix_profile(fix, app_id, Runner::Steam);

    if fixes.is_none() && profile.is_none() {
        let Some(entry) =
            gamemaker_graphics_default(ports, fix, &settings, &settings.environment_options, exe)
                .await
        else {
            return settings;
        };
        log_known_fix_env(fix, &label, std::slice::from_ref(&entry));
        let mut out = settings;
        out.environment_options.push(EnvEntry {
            key: entry.key,
            value: entry.value,
        });
        return out;
    }

    // First (registry then dllOverrides), so later fix steps see the marker. Rust reads the Steam tier-2 profile itself
    // and applies it into the bottle; a profile with neither key is nothing to apply, so no call is made for it.
    if profile
        .as_ref()
        .is_some_and(|p| p.registry.is_some() || p.dll_overrides.is_some())
    {
        let bottle = bottle_dir_of(fix, &settings).map(PathBuf::from);
        if let Err(error) = ports
            .apply_registry(
                app_id.to_string(),
                label.clone(),
                settings_value(&settings),
                bottle,
            )
            .await
        {
            log_warn(
                fix,
                &format!(
                    "{label}: known-fix registry step failed: {}; launching without it",
                    js_error(&error)
                ),
            );
        }
    }

    if let Some(winetricks) = fixes
        .as_ref()
        .and_then(|f| f.winetricks.as_ref())
        .filter(|v| js_truthy(v))
    {
        run_winetricks(ports, fix, app_id, &settings, winetricks).await;
    }

    if let Some(entries) = fixes
        .as_ref()
        .and_then(|f| f.run_in_prefix.as_ref())
        .filter(|v| js_truthy(v))
    {
        run_in_prefix(ports, fix, app_id, &settings, entries, install_root).await;
    }

    // `enviromentOptions` is the channel the wine command already applies. Appending puts the fix's vars after the
    // user's own, matching GOG's fixes-win precedence; the wine env builder sets `CX_BOTTLE` last, so a fix can never
    // redirect the bottle.
    let tier1 = tier1_env_entries(
        fix,
        app_id,
        fixes.as_ref().and_then(|f| f.env_variables.as_ref()),
    );
    let mut merged = settings.environment_options.clone();
    merged.extend(tier1.iter().cloned());

    let overlay = match profile.as_ref().filter(|p| p.overlays.is_some()) {
        Some(_) => overlay_env_entries(ports, fix, app_id, &label, &settings, &merged).await,
        None => Vec::new(),
    };
    let default = gamemaker_graphics_default(ports, fix, &settings, &merged, exe).await;
    if tier1.is_empty() && overlay.is_empty() && default.is_none() {
        return settings;
    }

    let line_of = |entries: &[EnvEntry], source: &str| -> Vec<EnvLine> {
        entries
            .iter()
            .map(|e| EnvLine {
                key: e.key.clone(),
                value: e.value.clone(),
                source: source.to_string(),
            })
            .collect()
    };
    let mut lines = line_of(&tier1, "tier-1");
    lines.extend(line_of(&overlay, "overlay"));
    lines.extend(default.iter().cloned());
    log_known_fix_env(fix, &label, &lines);

    let mut out = settings;
    out.environment_options = merged;
    out.environment_options.extend(overlay);
    if let Some(entry) = default {
        out.environment_options.push(EnvEntry {
            key: entry.key,
            value: entry.value,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{Seek, SeekFrom, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_engine::sinks::EngineLog;
    use gamelib_store::host::StoreHost;

    use super::*;
    use crate::head::ports::WineRun;

    #[test]
    fn a_wgl_pattern_is_one_to_sixty_two_name_characters_and_an_optional_star() {
        assert!(is_wgl_pattern("WGL_ARB_create_context*"));
        assert!(is_wgl_pattern("a"));
        assert!(is_wgl_pattern(&format!("{}*", "a".repeat(62))));
        assert!(!is_wgl_pattern(&"a".repeat(63)));
        assert!(!is_wgl_pattern("*"));
        assert!(!is_wgl_pattern(""));
        assert!(!is_wgl_pattern("bad pattern!"));
        assert!(!is_wgl_pattern("a**"));
    }

    #[test]
    fn a_key_is_shown_json_escaped_and_cut_at_sixty_four_units() {
        assert_eq!(shown_key("line\nbreak"), "line\\nbreak");
        let long = "K".repeat(70);
        assert_eq!(shown_key(&long), format!("{}...", "K".repeat(64)));
        assert_eq!(shown_key(&"K".repeat(64)), "K".repeat(64));
    }

    #[test]
    fn the_override_command_is_a_reg_add_of_an_empty_value_scoped_to_the_exe() {
        let parts = override_command_parts("nvapi64", Some("Overlooting.exe"));
        assert_eq!(
            parts[0..3],
            [
                "reg",
                "add",
                "HKEY_CURRENT_USER\\Software\\Wine\\AppDefaults\\Overlooting.exe\\DllOverrides"
            ]
        );
        assert_eq!(
            parts[3..],
            ["/v", "nvapi64", "/t", "REG_SZ", "/d", "", "/f"]
        );
        assert_eq!(
            override_command_parts("d3d9", None)[2],
            "HKEY_CURRENT_USER\\Software\\Wine\\DllOverrides"
        );
    }

    #[test]
    fn the_probe_is_found_across_a_chunk_boundary_and_not_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![b'x'; PROBE_CHUNK - 10];
        bytes.extend_from_slice(GAMEMAKER_MSAA_PROBE.as_bytes());
        bytes.extend_from_slice(b"tail");
        let found = dir.path().join("found.exe");
        std::fs::write(&found, &bytes).unwrap();
        let live = CancellationToken::new();
        assert_eq!(file_contains_probe(&found, &live).unwrap(), Probe::Found);
        let missing = dir.path().join("missing.exe");
        std::fs::write(&missing, vec![b'x'; PROBE_CHUNK * 2]).unwrap();
        assert_eq!(file_contains_probe(&missing, &live).unwrap(), Probe::Absent);
    }

    #[test]
    fn a_scan_asked_after_the_quit_reads_nothing_and_says_it_was_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("game.exe");
        std::fs::write(&exe, GAMEMAKER_MSAA_PROBE).unwrap();
        let stop = CancellationToken::new();
        stop.cancel();
        assert_eq!(file_contains_probe(&exe, &stop).unwrap(), Probe::Stopped);
    }

    /// Answers a `d3d11.dll` import and counts the scans asked; nothing else is reached by the detector.
    #[derive(Default)]
    struct Imports(AtomicUsize);

    impl KnownFixPorts for Imports {
        fn run_wine(
            &self,
            _: Value,
            _: Vec<String>,
            _: bool,
        ) -> BoxFuture<Result<WineRun, String>> {
            Box::pin(async { Err(String::new()) })
        }
        fn reg_add(&self, _: Value, _: Vec<String>) -> BoxFuture<Result<WineRun, String>> {
            Box::pin(async { Err(String::new()) })
        }
        fn winetricks_install(
            &self,
            _: Value,
            _: String,
            _: Vec<String>,
        ) -> BoxFuture<Result<Vec<String>, String>> {
            Box::pin(async { Err(String::new()) })
        }
        fn apply_registry(
            &self,
            _: String,
            _: String,
            _: Value,
            _: Option<PathBuf>,
        ) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Err(String::new()) })
        }
        fn resolve_overlay_env(
            &self,
            _: String,
            _: String,
            _: Option<String>,
            _: BTreeMap<String, String>,
        ) -> BoxFuture<Result<Value, String>> {
            Box::pin(async { Err(String::new()) })
        }
        fn pe_imported_dlls(&self, _: PathBuf) -> BoxFuture<Result<Value, String>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(json!({ "names": ["d3d11.dll"] })) })
        }
        fn send_status(&self, _: Value) {}
        fn process_env(&self, _: &str) -> Option<String> {
            None
        }
    }

    /// Keeps every line.
    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl EngineLog for Lines {
        fn info(&self, line: &str) {
            self.0.lock().unwrap().push(line.to_string());
        }
        fn warn(&self, line: &str) {
            self.info(line);
        }
        fn error(&self, line: &str) {
            self.info(line);
        }
    }

    /// WR-07: the scan runs off the async worker, so a quit is heard while it reads, and it stops.
    #[test]
    fn a_quit_during_the_exe_scan_stops_it_with_no_match_no_line_and_no_import_scan() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("data.win"), b"data").unwrap();
        let exe = dir.path().join("game.exe");
        let len = 64 * 1024 * 1024_u64;
        let mut file = File::create(&exe).unwrap();
        file.set_len(len).unwrap();
        file.seek(SeekFrom::Start(len - GAMEMAKER_MSAA_PROBE.len() as u64))
            .unwrap();
        file.write_all(GAMEMAKER_MSAA_PROBE.as_bytes()).unwrap();
        drop(file);
        let lines = Arc::new(Lines::default());
        let root = dir.path().to_path_buf();
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("app"),
                app_folder: root.join("app"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_log(lines.clone());
        let fix = KnownFixCtx::new(Arc::new(engine), None, "https://relay.test", "0.0.0");
        let ports = Imports::default();
        let token = fix.engine.shutdown.token();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();

        let (signals, ()) = runtime.block_on(async {
            tokio::join!(detect_gamemaker_d3d11_runner(&ports, &fix, &exe), async {
                token.cancel();
            })
        });

        assert_eq!(signals, GameMakerSignals::of(true, false, false));
        assert_eq!(ports.0.load(Ordering::SeqCst), 0, "no import scan asked");
        assert!(lines.0.lock().unwrap().is_empty());
        assert!(fix
            .engine
            .shutdown
            .drain(std::time::Duration::from_secs(5))
            .is_empty());
    }

    #[test]
    fn an_install_root_contains_its_children_and_nothing_else() {
        let root = "/g/Game";
        assert!(contained_in_install_root(root, "/g/Game/redist/a.exe"));
        assert!(!contained_in_install_root(root, "/g/Game"));
        assert!(!contained_in_install_root(root, "/g/Other/a.exe"));
        assert!(!contained_in_install_root(root, "/etc/other.exe"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_install_root_cannot_lead_out_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("Game");
        let outside = std::fs::canonicalize(dir.path()).unwrap().join("Outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("evil.exe"), b"MZ").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        std::fs::write(root.join("ok.exe"), b"MZ").unwrap();
        let root = root.to_string_lossy().into_owned();
        assert!(contained_in_install_root(&root, &format!("{root}/ok.exe")));
        assert!(!contained_in_install_root(
            &root,
            &format!("{root}/link/evil.exe")
        ));
    }

    #[test]
    fn a_per_game_key_replaces_a_same_named_entry_case_insensitively() {
        let base: GameSettingsView = serde_json::from_value(json!({
            "wineVersion": { "bin": "/w", "name": "w", "type": "crossover" },
            "wineCrossoverBottle": "B",
            "enviromentOptions": [
                { "key": "CX_ENV", "value": "global" },
                { "key": "keep", "value": "base" },
            ],
        }))
        .unwrap();
        let user = [EnvEntry {
            key: "cx_env".into(),
            value: "per-game".into(),
        }];
        let out = with_user_game_env(base.clone(), &user);
        let keys: Vec<(&str, &str)> = out
            .environment_options
            .iter()
            .map(|e| (e.key.as_str(), e.value.as_str()))
            .collect();
        assert_eq!(keys, [("keep", "base"), ("cx_env", "per-game")]);
    }

    /// D-981-01: a game that never set an env stores no `enviromentOptions`, so the launch gets the
    /// base settings' own env, unchanged.
    #[test]
    fn with_user_game_env_gives_the_base_back_when_the_game_has_no_env() {
        let base: GameSettingsView = serde_json::from_value(json!({
            "wineVersion": { "bin": "/w", "name": "w", "type": "crossover" },
            "wineCrossoverBottle": "B",
            "enviromentOptions": [{ "key": "keep", "value": "base" }],
        }))
        .unwrap();
        let out = with_user_game_env(base.clone(), &[]);
        assert_eq!(
            serde_json::to_value(out).unwrap(),
            serde_json::to_value(base).unwrap()
        );
    }

    #[test]
    fn the_settings_value_decodes_back_to_the_same_view() {
        let view: GameSettingsView = serde_json::from_value(json!({
            "wineVersion": { "bin": "/w", "name": "w", "type": "crossover", "wineserver": "/ws" },
            "wineCrossoverBottle": "B",
            "winePrefix": "/p",
            "enableEsync": true,
            "DXVKFpsCap": "60",
            "enviromentOptions": [{ "key": "A", "value": "1" }],
        }))
        .unwrap();
        let value = settings_value(&view);
        assert_eq!(value["enableEsync"], json!(true));
        assert!(value.get("nvidiaPrime").is_none());
        let back: GameSettingsView = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(settings_value(&back), value);
    }
}
