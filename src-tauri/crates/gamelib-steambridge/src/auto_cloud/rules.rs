//! Which save folders of a bridged game Mac Steam can sync, read from the app info's `ufs` section.
//!
//! A `savefiles` rule names a root, a path and a file pattern. `rootoverrides` move a rule's root (and rewrite its
//! path) on one system. Steam stores a cloud file under the rule it came from, so a file travels between a Windows PC
//! and this Mac only when ONE rule has a place on both. A game with one rule per system keeps two separate sets: Mac
//! Steam marks the Windows set as not for this platform and never fetches it (The Planet Crafter, seen 2026-12-31).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A place on the Mac that Steam's roots name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SteamRoot {
    /// `steamapps/common/<installdir>` of Mac Steam.
    Install,
    /// `~/Library/Application Support`.
    AppSupport,
    /// `~/Documents`.
    Documents,
    /// `~`.
    Home,
}

/// A place in the game's bottle that Steam's roots name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GameRoot {
    /// The bridge install folder.
    Install,
    /// `Documents`.
    Documents,
    /// `AppData/Local`.
    Local,
    /// `AppData/LocalLow`.
    LocalLow,
    /// `AppData/Roaming`.
    Roaming,
    /// `Saved Games`.
    SavedGames,
}

/// One rule with a place on both sides. Paths use `/`, hold no `.` or `..` segment, and may be empty (the root).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFolder {
    pub steam_root: SteamRoot,
    pub steam_path: String,
    pub game_root: GameRoot,
    pub game_path: String,
    pub pattern: String,
    /// Extensions of files that go with a matched one (Portal's `tga` beside each `sav`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub siblings: Vec<String>,
    #[serde(default)]
    pub recursive: bool,
}

/// What a game's `ufs` section says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveRules {
    /// The folders that can be synced.
    pub folders: Vec<SaveFolder>,
    /// Some rule for Windows has no place on a Mac: those saves do not sync.
    pub unsynced: bool,
}

#[derive(Clone, Copy)]
enum Os {
    Windows,
    Mac,
}

impl Os {
    fn is(self, word: &str) -> bool {
        match self {
            Os::Windows => word.eq_ignore_ascii_case("windows"),
            Os::Mac => word.eq_ignore_ascii_case("macos"),
        }
    }
}

/// The members of a VDF list, in the order of their numeric keys.
fn items(list: &Value) -> Vec<&Value> {
    let mut items: Vec<(u32, &Value)> = list
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.parse().unwrap_or(u32::MAX), value))
        .collect();
    items.sort_by_key(|(key, _)| *key);
    items.into_iter().map(|(_, value)| value).collect()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// A rule with no `platforms` applies everywhere.
fn applies(rule: &Value, os: Os) -> bool {
    match rule["platforms"].as_object() {
        Some(platforms) if !platforms.is_empty() => platforms
            .values()
            .filter_map(Value::as_str)
            .any(|word| word.eq_ignore_ascii_case("all") || os.is(word)),
        _ => true,
    }
}

/// `path` with `/` separators and without empty and `.` segments. `None` for one that could leave its root.
fn clean(path: &str) -> Option<String> {
    let mut segments = Vec::new();
    for segment in path.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => return None,
            s if s.contains(':') || s.chars().any(char::is_control) => return None,
            s => segments.push(s),
        }
    }
    Some(segments.join("/"))
}

/// The rule's root and path on `os`, after that system's override.
fn located(ufs: &Value, rule: &Value, os: Os) -> Option<(String, String)> {
    let mut root = text(rule, "root").to_string();
    let mut path = clean(text(rule, "path"))?;
    let over = items(&ufs["rootoverrides"]).into_iter().find(|over| {
        os.is(text(over, "os"))
            && matches!(text(over, "oscompare"), "" | "=")
            && text(over, "root").eq_ignore_ascii_case(&root)
    });
    if let Some(over) = over {
        for change in items(&over["pathtransforms"]) {
            let find = clean(text(change, "find"))?;
            let replace = clean(text(change, "replace"))?;
            if find.is_empty() {
                path = format!("{replace}/{path}");
            } else {
                path = path.replace(&find, &replace);
            }
        }
        path = clean(&format!("{}/{path}", text(over, "addpath")))?;
        root = text(over, "useinstead").to_string();
    }
    Some((root, path))
}

fn steam_root(root: &str) -> Option<SteamRoot> {
    match root.to_ascii_lowercase().as_str() {
        "gameinstall" => Some(SteamRoot::Install),
        "macappsupport" => Some(SteamRoot::AppSupport),
        "macdocuments" => Some(SteamRoot::Documents),
        "machome" => Some(SteamRoot::Home),
        _ => None,
    }
}

fn game_root(root: &str) -> Option<GameRoot> {
    match root.to_ascii_lowercase().as_str() {
        "gameinstall" => Some(GameRoot::Install),
        "winmydocuments" => Some(GameRoot::Documents),
        "winappdatalocal" => Some(GameRoot::Local),
        "winappdatalocallow" => Some(GameRoot::LocalLow),
        "winappdataroaming" => Some(GameRoot::Roaming),
        "winsavedgames" => Some(GameRoot::SavedGames),
        _ => None,
    }
}

/// The folder of one rule for Windows, or `None` when Mac Steam has no place for it.
fn folder(ufs: &Value, rule: &Value) -> Option<SaveFolder> {
    if !applies(rule, Os::Mac) {
        return None;
    }
    let (mac, steam_path) = located(ufs, rule, Os::Mac)?;
    let (windows, game_path) = located(ufs, rule, Os::Windows)?;
    let steam_root = steam_root(&mac)?;
    // A whole home, Documents or Application Support folder is never a game's save folder.
    if steam_root != SteamRoot::Install && steam_path.is_empty() {
        return None;
    }
    let pattern = text(rule, "pattern");
    if pattern.contains(['/', '\\']) {
        return None;
    }
    Some(SaveFolder {
        steam_root,
        steam_path,
        game_root: game_root(&windows)?,
        game_path,
        pattern: if pattern.is_empty() { "*" } else { pattern }.to_string(),
        siblings: text(rule, "siblings")
            .split([',', ';', ' '])
            .map(|ext| ext.trim_start_matches(['*', '.']).to_ascii_lowercase())
            .filter(|ext| !ext.is_empty() && !ext.contains(['/', '\\']))
            .collect(),
        recursive: matches!(&rule["recursive"], Value::String(s) if s == "1")
            || rule["recursive"] == 1,
    })
}

/// The save rules of an app info that a Windows build follows.
pub fn save_rules(appinfo: &Value) -> SaveRules {
    let ufs = &appinfo["ufs"];
    let mut rules = SaveRules::default();
    for rule in items(&ufs["savefiles"]) {
        if !rule.is_object() || !applies(rule, Os::Windows) {
            continue;
        }
        match folder(ufs, rule) {
            Some(folder) if rules.folders.contains(&folder) => {}
            Some(folder) => rules.folders.push(folder),
            None => rules.unsynced = true,
        }
    }
    rules
}

/// Whether `name` fits a Steam file pattern: `*` and `?`, any case. `*.*` takes every name, as Windows does.
pub fn matches_pattern(pattern: &str, name: &str) -> bool {
    if pattern == "*.*" {
        return true;
    }
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let (mut p, mut n, mut star) = (0, 0, None);
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            p = at + 1;
            n = from + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules(ufs: Value) -> SaveRules {
        save_rules(&json!({ "ufs": ufs }))
    }

    /// The app info of real games, read 2026-12-31.
    #[test]
    fn a_rule_in_the_install_folder_is_the_same_path_on_both_sides() {
        let portal = rules(json!({ "savefiles": {
            "1": { "root": "gameinstall", "path": "portal/save", "pattern": "*.sav", "siblings": "tga",
                   "platforms": { "1": "all" } },
            "2": { "root": "gameinstall", "path": "portal/save", "pattern": "bonus_maps_data.bmd",
                   "platforms": { "1": "all" } }
        } }));
        assert!(!portal.unsynced);
        assert_eq!(portal.folders.len(), 2);
        assert_eq!(
            portal.folders[0],
            SaveFolder {
                steam_root: SteamRoot::Install,
                steam_path: "portal/save".into(),
                game_root: GameRoot::Install,
                game_path: "portal/save".into(),
                pattern: "*.sav".into(),
                siblings: vec!["tga".into()],
                recursive: false,
            }
        );
        let isaac = rules(json!({ "savefiles": {
            "1": { "root": "gameinstall", "path": "./", "pattern": "serial.txt" } } }));
        assert_eq!(isaac.folders[0].steam_path, "");
    }

    #[test]
    fn a_mac_override_moves_the_folder_and_rewrites_its_path() {
        let fall = rules(json!({
            "rootoverrides": {
                "1": { "os": "Linux", "oscompare": "=", "root": "WinAppDataLocalLow", "useinstead": "LinuxHome" },
                "0": { "os": "MacOS", "oscompare": "=", "root": "WinAppDataLocalLow", "useinstead": "MacAppSupport",
                       "pathtransforms": { "0": { "find": "All Parts Connected/All Will Fall",
                                                  "replace": "unity.AllPartsConnected.AllWillFall" } } }
            },
            "savefiles": { "3": { "root": "WinAppDataLocalLow", "path": "All Parts Connected/All Will Fall/SavedGames",
                                  "pattern": "*", "recursive": "1" } }
        }));
        assert!(!fall.unsynced);
        let folder = &fall.folders[0];
        assert_eq!(folder.steam_root, SteamRoot::AppSupport);
        assert_eq!(
            folder.steam_path,
            "unity.AllPartsConnected.AllWillFall/SavedGames"
        );
        assert_eq!(folder.game_root, GameRoot::LocalLow);
        assert_eq!(
            folder.game_path,
            "All Parts Connected/All Will Fall/SavedGames"
        );
        assert!(folder.recursive);
    }

    /// Cat Quest names the same folder from both ends.
    #[test]
    fn two_rules_that_meet_in_one_folder_are_one_folder() {
        let cat = rules(json!({
            "rootoverrides": {
                "1": { "os": "MacOS", "oscompare": "=", "root": "WinAppDataLocalLow", "useinstead": "MacAppSupport",
                       "pathtransforms": { "0": { "find": "The Gentlebros/Cat Quest", "replace": "com.cat" } } },
                "3": { "os": "Windows", "oscompare": "=", "root": "MacAppSupport", "useinstead": "WinAppDataLocalLow",
                       "pathtransforms": { "0": { "find": "com.cat", "replace": "The Gentlebros/Cat Quest" } } }
            },
            "savefiles": {
                "1": { "root": "WinAppDataLocalLow", "path": "The Gentlebros/Cat Quest", "pattern": "*.dat" },
                "2": { "root": "MacAppSupport", "path": "com.cat", "pattern": "*.dat" }
            }
        }));
        assert_eq!((cat.folders.len(), cat.unsynced), (1, false));
    }

    #[test]
    fn a_rule_without_a_place_on_the_mac_does_not_sync() {
        // The Planet Crafter: one rule per system, so two sets of cloud files.
        let crafter = rules(json!({ "savefiles": {
            "0": { "root": "WinAppDataLocalLow", "path": "M/P", "pattern": "*.json", "platforms": { "1": "Windows" } },
            "1": { "root": "MacAppSupport", "path": "M/P", "pattern": "*.json", "platforms": { "1": "MacOS" } }
        } }));
        assert_eq!((crafter.folders.len(), crafter.unsynced), (0, true));
        let ranch = rules(
            json!({ "savefiles": { "0": { "root": "WinAppDataLocal", "path": "R", "pattern": "*.sav" } } }),
        );
        assert_eq!((ranch.folders.len(), ranch.unsynced), (0, true));
        // Gothic 1 Remake: one of each.
        let gothic = rules(json!({ "savefiles": {
            "0": { "root": "WinAppDataLocal", "path": "G1R/Saved", "pattern": "*.*", "recursive": "1" },
            "1": { "root": "gameinstall", "path": "G1R/Saved", "pattern": "*.*", "recursive": "1" }
        } }));
        assert_eq!((gothic.folders.len(), gothic.unsynced), (1, true));
        // No rule for Windows, and no rules at all.
        let linux = json!({ "root": "LinuxHome", "path": "x", "platforms": { "1": "Linux" } });
        assert_eq!(
            rules(json!({ "savefiles": { "0": linux } })),
            SaveRules::default()
        );
        assert_eq!(rules(json!({ "quota": "1" })), SaveRules::default());
    }

    #[test]
    fn a_path_that_could_leave_its_root_is_refused() {
        for path in ["../x", "a/../../b", "C:\\x", "a\u{0}b"] {
            let found = rules(
                json!({ "savefiles": { "0": { "root": "gameinstall", "path": path, "pattern": "*" } } }),
            );
            assert_eq!((found.folders.len(), found.unsynced), (0, true), "{path:?}");
        }
        // A bare Application Support folder is not a save folder.
        let bare = rules(json!({
            "rootoverrides": { "0": { "os": "MacOS", "root": "WinAppDataLocal", "useinstead": "MacAppSupport" } },
            "savefiles": { "0": { "root": "WinAppDataLocal", "path": "", "pattern": "*" } }
        }));
        assert_eq!((bare.folders.len(), bare.unsynced), (0, true));
    }

    #[test]
    fn patterns_match_as_steam_writes_them() {
        for (pattern, name, fits) in [
            ("*.sav", "a.SAV", true),
            ("*.sav", "a.sav.bak", false),
            ("*", "anything", true),
            ("*.*", "noext", true),
            ("PlayerSave*.json*", "PlayerSave0.json.bak", true),
            ("PlayerSave*.json*", "Player.json", false),
            ("save?.dat", "save1.dat", true),
            ("save?.dat", "save10.dat", false),
            ("serial.txt", "serial.txt", true),
        ] {
            assert_eq!(matches_pattern(pattern, name), fits, "{pattern} {name}");
        }
    }
}
