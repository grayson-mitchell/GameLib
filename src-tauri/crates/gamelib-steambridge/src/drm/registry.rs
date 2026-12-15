//! The DRM mode's registry half of the `bottle-stage` step (`drmRegistry.ts`, Phase 97.1-03): the Windows-side path
//! constants, the four `HKCU` `reg add` argument lists, the `user.reg` staging check and the Phase 52 forwarder marker.
//!
//! **Current-user hive only (D-21).** The four argument lists write the game's own bottle under `HKCU`; nothing here names
//! a machine-wide key. A `HKLM\Software\Valve\Steam` entry would make the Steam client's CEG (the SteamStub's heavier
//! sibling) run `steam.exe -applaunch` itself, so the four `HKCU` lists are the whole registry surface.
//!
//! What is not ported here: `runRegArgv` (it runs `reg add` through wine: [`super::stage`]'s, over [`super::ports`]) and
//! `forcedFirstTimeoutMs` (a dev-only fault injection read from the environment, ignored in a packaged build). The second is
//! not ported at all (97.1-08, assumption A4): no UAT item reads it, and the retry it forced is pinned by recorded
//! scripted-timeout cases instead.
//!
//! Held to the `drm_pure` goldens recorded from the TypeScript, the staging check's parser included.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use super::trace::js_len;

/// The Steam directory under the bottle's `drive_c`, as path segments.
pub const DRM_STEAM_DIR_SEGMENTS: [&str; 2] = ["Program Files (x86)", "Steam"];
/// The Steam directory as Windows sees it.
pub const DRM_STEAM_DIR_WIN: &str = "C:\\Program Files (x86)\\Steam";
/// The genuine Valve client the active-process key names.
pub const DRM_STEAMCLIENT64_WIN: &str = "C:\\Program Files (x86)\\Steam\\steamclient64.dll";
/// The helper `steam.exe` the wine command runs first.
pub const DRM_HELPER_WIN: &str = "C:\\Program Files (x86)\\Steam\\steam.exe";
/// Genuine Valve client files (D-06), from the Valve client cache.
pub const DRM_VALVE_FILES: [&str; 3] = ["steamclient64.dll", "tier0_s64.dll", "vstdlib_s64.dll"];
/// Files from the steamclient-layer component.
pub const DRM_COMPONENT_FILES: [&str; 2] = ["lsteamclient.dll", "steam.exe"];
/// The most one `reg add` may take before it counts as wedged.
pub const DRM_REG_ADD_TIMEOUT_MS: u64 = 15_000;
/// Extra attempts after a timed-out `reg add`: a fresh bottle's first wine session can wedge in `winedevice` (winebus HID
/// spin), and the next fresh session passes.
pub const DRM_REG_ADD_RETRIES: u32 = 1;
/// The most a bottle's `user.reg` may be (UTF-16 units) for the staging check to read it.
pub const MAX_USER_REG_BYTES: usize = 64 * 1024 * 1024;

const ACTIVE_PROCESS_KEY: &str = "HKCU\\Software\\Valve\\Steam\\ActiveProcess";
const STEAM_KEY: &str = "HKCU\\Software\\Valve\\Steam";

/// The word every unreadable `user.reg` answers.
const UNPARSEABLE: &str = "user.reg:unparseable";

/// `buildDrmRegistryCommands`: the four `reg add` argument lists (no shell), in order: `ActiveProcess` `SteamClientDll64`,
/// `ActiveProcess` `Universe` = `Public`, `ActiveProcess` `SteamPath`, then `Steam` `SteamPath`. Each is `reg add <key> /v
/// <name> /t REG_SZ /d <data> /f`. The data is a constant drive path or `Public`, so it cannot hold a quote or a line
/// break, which the TypeScript guarded against and this cannot reach.
pub fn build_drm_registry_commands() -> [Vec<String>; 4] {
    let add = |key: &str, name: &str, data: &str| -> Vec<String> {
        [
            "reg", "add", key, "/v", name, "/t", "REG_SZ", "/d", data, "/f",
        ]
        .map(str::to_string)
        .to_vec()
    };
    [
        add(
            ACTIVE_PROCESS_KEY,
            "SteamClientDll64",
            DRM_STEAMCLIENT64_WIN,
        ),
        add(ACTIVE_PROCESS_KEY, "Universe", "Public"),
        add(ACTIVE_PROCESS_KEY, "SteamPath", DRM_STEAM_DIR_WIN),
        add(STEAM_KEY, "SteamPath", DRM_STEAM_DIR_WIN),
    ]
}

/// A wine `user.reg` writes a backslash twice.
fn reg_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
}

/// `sameSteamPath`: the Steam directory, with or without trailing escaped backslashes. The helper `steam.exe` and
/// `lsteamclient` rewrite `SteamPath` with a trailing backslash after staging; that is the same directory, and counting it
/// as "not staged" would start a needless fresh wine session whose `wineboot --init` can hang on a crashing winebus. The
/// TypeScript stripped `(\\\\)+$`: whole pairs of backslashes from the end, so an odd one stays.
fn same_steam_path(value: Option<&String>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let trailing = value.bytes().rev().take_while(|b| *b == b'\\').count();
    let stripped = &value[..value.len() - (trailing - trailing % 2)];
    stripped.to_lowercase() == reg_escape(DRM_STEAM_DIR_WIN).to_lowercase()
}

/// JavaScript's `\s`, spelled out for the lean `regex` build.
const JS_SPACE: &str = "[\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}]";
/// JavaScript's `.`: anything but a line terminator.
const JS_DOT: &str = "[^\\n\\r\\x{2028}\\x{2029}]";

/// The two line shapes of a wine `user.reg`: a `[section] <timestamp>` header and a `"name"="value"` line.
fn line_shapes() -> &'static (Regex, Regex) {
    static SHAPES: OnceLock<(Regex, Regex)> = OnceLock::new();
    SHAPES.get_or_init(|| {
        let compile = |pattern: String| {
            Regex::new(&pattern).unwrap_or_else(|e| panic!("user.reg pattern {pattern}: {e}"))
        };
        (
            compile(format!(
                "^\\[({JS_DOT}+?)\\](?:{JS_SPACE}+[0-9]+)?{JS_SPACE}*$"
            )),
            compile(format!("^\"([^\"]+)\"=\"({JS_DOT}*)\"{JS_SPACE}*$")),
        )
    })
}

type Sections = HashMap<String, HashMap<String, String>>;

/// The sections of a wine `user.reg` body, as `name -> value name -> value text`. Later lines win; a value before the
/// first header belongs to no section.
fn read_sections(text: &str) -> Sections {
    let (header, value) = line_shapes();
    let mut sections: Sections = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.split('\n') {
        if let Some(name) = header.captures(line).and_then(|c| c.get(1)) {
            let name = name.as_str().to_string();
            sections.entry(name.clone()).or_default();
            current = Some(name);
            continue;
        }
        if let (Some(caps), Some(section)) = (value.captures(line), current.as_ref()) {
            if let (Some(key), Some(body)) = (caps.get(1), caps.get(2)) {
                sections
                    .entry(section.clone())
                    .or_default()
                    .insert(key.as_str().to_string(), body.as_str().to_string());
            }
        }
    }
    sections
}

/// `drmRegistryMismatches`: the names (`<section>:<value>`) of the four values [`build_drm_registry_commands`] writes that
/// are missing or different in a wine `user.reg` body, `[]` when fully staged. The section names are wine's own spelling,
/// with every backslash doubled. A body over [`MAX_USER_REG_BYTES`] UTF-16 units answers `user.reg:unparseable`.
pub fn drm_registry_mismatches(text: &str) -> Vec<String> {
    // UTF-16 units never outnumber bytes, so only a body past the cap in bytes needs counting.
    if text.len() > MAX_USER_REG_BYTES && js_len(text) > MAX_USER_REG_BYTES {
        return vec![UNPARSEABLE.to_string()];
    }
    let sections = read_sections(text);
    let active_name = "Software\\\\Valve\\\\Steam\\\\ActiveProcess";
    let steam_name = "Software\\\\Valve\\\\Steam";
    let active = sections.get(active_name);
    let steam = sections.get(steam_name);
    let value_of = |section: Option<&HashMap<String, String>>, name: &str| -> Option<String> {
        section.and_then(|s| s.get(name)).cloned()
    };
    let mut out = Vec::new();
    if value_of(active, "SteamClientDll64").as_deref() != Some(&reg_escape(DRM_STEAMCLIENT64_WIN)) {
        out.push(format!("{active_name}:SteamClientDll64"));
    }
    if value_of(active, "Universe").as_deref() != Some("Public") {
        out.push(format!("{active_name}:Universe"));
    }
    if !same_steam_path(value_of(active, "SteamPath").as_ref()) {
        out.push(format!("{active_name}:SteamPath"));
    }
    if !same_steam_path(value_of(steam, "SteamPath").as_ref()) {
        out.push(format!("{steam_name}:SteamPath"));
    }
    out
}

/// `drmRegistryStagedInUserReg`: true when a wine `user.reg` body already holds all four values.
pub fn drm_registry_staged_in_user_reg(text: &str) -> bool {
    drm_registry_mismatches(text).is_empty()
}

/// `isPhase52ForwarderBytes`: true when the bytes carry the Phase 52 forwarder's version-resource `FileDescription`
/// (`GameLib steamclient forwarder`, UTF-16LE). A `steamclient64.dll` without it is not GameLib's and is never deleted.
pub fn is_phase52_forwarder_bytes(bytes: &[u8]) -> bool {
    let marker: Vec<u8> = "GameLib steamclient forwarder"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.windows(marker.len()).any(|window| window == marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_surface_is_the_four_hkcu_lists_and_nothing_else() {
        let commands = build_drm_registry_commands();
        assert_eq!(commands.len(), 4);
        for command in &commands {
            assert_eq!(command[..2], ["reg", "add"]);
            assert!(
                command[2].starts_with("HKCU\\Software\\Valve\\Steam"),
                "{command:?}"
            );
            assert_eq!(command[command.len() - 1], "/f");
        }
    }

    #[test]
    fn an_odd_trailing_backslash_is_not_the_same_directory() {
        let staged = "[Software\\\\Valve\\\\Steam\\\\ActiveProcess] 1\n\"SteamClientDll64\"=\"C:\\\\Program Files (x86)\\\\Steam\\\\steamclient64.dll\"\n\"Universe\"=\"Public\"\n\"SteamPath\"=\"C:\\\\Program Files (x86)\\\\Steam\"\n[Software\\\\Valve\\\\Steam] 2\n\"SteamPath\"=\"C:\\\\Program Files (x86)\\\\Steam\"\n";
        assert!(drm_registry_staged_in_user_reg(staged));
        let doubled = staged.replace("Steam\"\n[", "Steam\\\\\"\n[");
        assert!(drm_registry_staged_in_user_reg(&doubled));
        let odd = staged.replace("Steam\"\n[", "Steam\\\"\n[");
        assert_eq!(
            drm_registry_mismatches(&odd),
            ["Software\\\\Valve\\\\Steam\\\\ActiveProcess:SteamPath"]
        );
    }

    #[test]
    fn the_forwarder_marker_is_utf16() {
        let marker: Vec<u8> = "GameLib steamclient forwarder"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut dll = b"MZ".to_vec();
        dll.extend_from_slice(&marker);
        assert!(is_phase52_forwarder_bytes(&dll));
        assert!(!is_phase52_forwarder_bytes(
            b"GameLib steamclient forwarder"
        ));
        assert!(!is_phase52_forwarder_bytes(b""));
    }
}
