//! The inputs a Refresh needs, assembled in Rust (Phase 90 P-04, P-05), and the `steam_metadata` apply.
//!
//! The TypeScript `buildRustRefreshInputs` (`rustRefresh.ts`) read the stores, the in-memory library, the
//! ACF install maps, the bridge allowlist and the known-fix catalogue, handed them to one `steamcm_refresh`
//! call, then applied the reply. Here the same inputs are built from what Rust can reach, plus the roots the
//! shell passes ([`RefreshRoots`]):
//!
//! - `bridgeAllowlist`: the seed ids of `gamelib-steamlaunch/data/bridge-allowlist.json`, compiled in with
//!   `include_str!` (the `gamelib-knownfix` catalogue precedent), so routing and this read one file.
//! - `knownFixMac32`: the Steam app ids whose tier-1 known fix says `macArch: "32"`, read through
//!   `gamelib_knownfix::reader::read_known_fixes` over the three fix layers. Empty off Apple silicon.
//! - `metadata`: a deep copy of the `steam_metadata` store ([`snapshot_metadata`]); `previousGames` come from
//!   the 89 owner and are passed in.
//! - `installState`: the native, bottle and bridge install maps and the incomplete set, read from the ACFs
//!   under the roots with the one `gamelib-steamfiles` reader.
//!
//! D-17: building the inputs reads the owner and the stores and writes nothing. The only writes in this
//! module are [`apply_metadata_updates`], which goes through [`Store::set_if_unchanged`], so a concurrent write
//! that landed during the (up to 150 s) Refresh keeps its entry (T-79-127, T-90-28), and
//! [`forget_removed_metadata`], which deletes under the same compare ([`Store::remove_if_unchanged`]).
//!
//! Logging: counts only. No app id, name or path is ever written to a log line (T-28-04, T-90-30).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::js_date_string;
use gamelib_info::sysinfo::format::filesize;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fixes;
use gamelib_knownfix::types::Runner;
use gamelib_steamfiles::library::{read_library_folders, scan_acfs, ScannedAcf};
use gamelib_store::host::{CasOutcome, Origin, Store};
use gamelib_store::json::{Json, Obj};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The bundled bridge allowlist, the file `gamelib-steamlaunch` routes on.
const ALLOWLIST_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../gamelib-steamlaunch/data/bridge-allowlist.json"
));

/// Steam keeps the shared system library here on Linux; `getSteamLibraries` always listed it first.
const SYSTEM_STEAM_LIBRARY: &str = "/usr/share/steam";

// ---------------------------------------------------------------------------------------------
// The roots and the host
// ---------------------------------------------------------------------------------------------

/// One ready bridge bottle: its name and the `steamapps` directory inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BridgeBottle {
    pub name: String,
    pub steamapps_dir: String,
}

/// The directories the shell resolves (it owns the profile paths and the bottle resolver) and hands to a
/// Refresh. They are read-only scan bases: ACF and VDF reads, never a write or a spawn (T-90-29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RefreshRoots {
    /// The native Steam root (`defaultSteamPath`); its `steamapps/libraryfolders.vdf` lists the libraries.
    pub steam_root: String,
    /// The Phase 17 bottle's `steamapps` directory, when that bottle is provisioned.
    #[serde(default)]
    pub bottle_steamapps_root: Option<String>,
    /// Every ready bridge bottle.
    #[serde(default)]
    pub bridge_bottles: Vec<BridgeBottle>,
    /// For each app id, the `steamapps` directory of the one bridge bottle the resolver attributes that app
    /// to (`null` when it has none). A manifest found in a bridge bottle counts for its app only when this
    /// names that bottle's directory, so a stray or stale manifest in another bottle is never counted
    /// (D-C/D-B of the TypeScript `buildBridgeInstalledMap`). `null` as a whole: no attribution at all.
    #[serde(default)]
    pub bridge_root_by_app: Option<BTreeMap<String, Option<String>>>,
}

/// What the host contributes that the roots do not: the known-fix reader, and the two platform facts.
#[derive(Clone)]
pub struct InputHost {
    /// The known-fix context. Its `paths` are the three layers (`local`, `bundled`, `fixes`) that
    /// `listKnownFixMac32AppIds` walked, in that order.
    pub known_fix: Arc<KnownFixCtx>,
    /// Confirmed Apple silicon (an Intel Mac still runs i386, so never the negation of the Intel test).
    pub apple_silicon: bool,
    /// macOS: the bottle and bridge maps are read only here.
    pub is_mac: bool,
}

/// Why the inputs could not be built. Fixed text only: nothing here carries a path or an id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputsError {
    /// The bundled allowlist did not parse (the TypeScript failed loudly at module load).
    Allowlist,
}

impl std::fmt::Display for InputsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            InputsError::Allowlist => "the bundled bridge allowlist is malformed",
        })
    }
}

impl std::error::Error for InputsError {}

// ---------------------------------------------------------------------------------------------
// The wire body
// ---------------------------------------------------------------------------------------------

/// One install the maps hold: where it is, how big (the `filesize(n, { base: 2 })` text), its build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcfInstall {
    pub install_path: String,
    /// `None` when the manifest's SizeOnDisk is unreadable: the key is left out, never `0 B` (quick
    /// 261204-qz4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_size: Option<String>,
    /// Absent when the manifest has no `buildid`; an empty one is kept as `""`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buildid: Option<String>,
}

/// `installState`: keyed by app id in ascending order, as a JavaScript object lists integer keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallState {
    pub native: BTreeMap<u64, AcfInstall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottle: Option<BTreeMap<u64, AcfInstall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge: Option<BTreeMap<u64, AcfInstall>>,
    /// Apps with a manifest that is present but not fully installed, in the order the scan met them.
    pub incomplete: Vec<u64>,
}

/// The `steamcm_refresh` arguments except `source`: exactly the TypeScript `RustRefreshInputs`, in its
/// field order, without the `bridgeAppIds` the caller keeps for the backfill.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshArgsBody {
    pub metadata: Value,
    pub previous_games: Vec<Value>,
    pub install_state: InstallState,
    pub bridge_allowlist: Vec<String>,
    pub known_fix_mac32: Vec<String>,
    pub is_mac: bool,
}

// ---------------------------------------------------------------------------------------------
// Building the inputs
// ---------------------------------------------------------------------------------------------

/// Builds every input of one Refresh, and the bridge app ids the launch-target backfill runs over (the keys
/// of the bridge map; empty when there is none).
///
/// `metadata` is [`snapshot_metadata`]'s copy, taken before the call so [`apply_metadata_updates`] can tell
/// what changed meanwhile. An install that is running needs no special case here: its manifest lacks the
/// fully-installed `StateFlags` bit, so it lands in `incomplete`.
pub fn build_refresh_inputs(
    roots: &RefreshRoots,
    metadata: Json,
    previous_games: Vec<Json>,
    host: &InputHost,
) -> Result<(RefreshArgsBody, Vec<String>), InputsError> {
    let bridge_allowlist = bridge_allowlist_seed_ids()?;
    let install = read_install_state(roots, host);
    let bridge_app_ids = install
        .bridge
        .as_ref()
        .map(|map| map.keys().map(u64::to_string).collect())
        .unwrap_or_default();
    let body = RefreshArgsBody {
        metadata: metadata.to_value(),
        previous_games: previous_games.iter().map(Json::to_value).collect(),
        install_state: install,
        bridge_allowlist,
        known_fix_mac32: known_fix_mac32_app_ids(host),
        is_mac: host.is_mac,
    };
    Ok((body, bridge_app_ids))
}

/// The seed app ids of the bundled bridge allowlist, in file order. The file is validated as the TypeScript
/// zod schema did: `version` 2, a non-empty `seed`, every `appId` numeric.
pub fn bridge_allowlist_seed_ids() -> Result<Vec<String>, InputsError> {
    static SEED: OnceLock<Result<Vec<String>, InputsError>> = OnceLock::new();
    SEED.get_or_init(|| parse_allowlist(ALLOWLIST_JSON)).clone()
}

#[derive(Deserialize)]
struct AllowlistFile {
    version: u32,
    seed: Vec<SeedEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeedEntry {
    app_id: String,
}

fn parse_allowlist(text: &str) -> Result<Vec<String>, InputsError> {
    let file: AllowlistFile = serde_json::from_str(text).map_err(|_| InputsError::Allowlist)?;
    let numeric = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    if file.version != 2 || file.seed.is_empty() || !file.seed.iter().all(|e| numeric(&e.app_id)) {
        return Err(InputsError::Allowlist);
    }
    Ok(file.seed.into_iter().map(|e| e.app_id).collect())
}

/// The Steam app ids whose tier-1 known fix says `macArch: "32"` on this host: empty off Apple silicon,
/// otherwise every `<id>-steam.json` in the local, bundled and remote layers whose resolved fix says so.
/// The TypeScript walked each directory in `readdir` order; here a directory is read in file-name order, so
/// the answer is deterministic. An unreadable layer is skipped.
pub fn known_fix_mac32_app_ids(host: &InputHost) -> Vec<String> {
    if !host.apple_silicon {
        return Vec::new();
    }
    let paths = &host.known_fix.paths;
    let mut layers: Vec<&Path> = vec![paths.local.as_path()];
    if let Some(bundled) = paths.bundled.as_deref() {
        layers.push(bundled);
    }
    layers.push(paths.fixes.as_path());

    let mut seen = BTreeSet::new();
    let mut ids: Vec<String> = Vec::new();
    for dir in layers {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut names: Vec<String> = read
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|name| steam_fix_app_id(&name))
            .collect();
        names.sort();
        for id in names {
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
    }
    let says_32 = Value::String("32".to_string());
    ids.into_iter()
        .filter(|id| {
            read_known_fixes(&host.known_fix, id, Runner::Steam)
                .and_then(|fix| fix.mac_arch)
                .as_ref()
                == Some(&says_32)
        })
        .collect()
}

/// `^(\d+)-steam\.json$`: the app id of a tier-1 Steam fix file name.
fn steam_fix_app_id(name: &str) -> Option<String> {
    let id = name.strip_suffix("-steam.json")?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
}

/// The ACF install maps, in the shape `installState` takes.
fn read_install_state(roots: &RefreshRoots, host: &InputHost) -> InstallState {
    // The native libraries. `buildInstalledMap` and `buildIncompleteInstallSet` each scanned the same
    // directories; one scan answers both.
    let native_dirs: Vec<String> = native_libraries(&roots.steam_root)
        .iter()
        .map(|lib| node_join(&[lib, "steamapps"]))
        .collect();
    let native_records = scan_acfs(&native_dirs).records;
    let native = installed_map(&native_records, |_| true);
    let incomplete = incomplete_set(&native_records);

    let bottle = match roots.bottle_steamapps_root.as_deref() {
        Some(root) if host.is_mac => {
            let records = scan_acfs(&[root.to_string()]).records;
            Some(installed_map(&records, |_| true))
        }
        _ => None,
    };

    let bridge = if host.is_mac && !roots.bridge_bottles.is_empty() {
        let dirs: Vec<String> = roots
            .bridge_bottles
            .iter()
            .map(|b| b.steamapps_dir.clone())
            .collect();
        let records = scan_acfs(&dirs).records;
        let owners = roots.bridge_root_by_app.clone().unwrap_or_default();
        Some(installed_map(&records, |rec| {
            // Only the bottle the resolver names for an app may claim its manifest.
            parse_int(rec.record.appid.as_deref().unwrap_or(""))
                .and_then(|appid| owners.get(&appid.to_string()))
                .and_then(|root| root.as_deref())
                == Some(rec.steamapps_dir.as_str())
        }))
    } else {
        None
    };

    InstallState {
        native,
        bottle,
        bridge,
        incomplete,
    }
}

/// `getSteamLibraries(deps, { strict: true })`: the system library first, then the libraries
/// `libraryfolders.vdf` lists that exist. A missing or unparsable file leaves the system library alone, and
/// that one is not existence-filtered (the TypeScript returned it as is).
fn native_libraries(steam_root: &str) -> Vec<String> {
    let root = steam_root.replace('\'', "");
    let vdf = node_join(&[&root, "steamapps", "libraryfolders.vdf"]);
    let result = read_library_folders(Path::new(&vdf));
    let mut libraries = vec![SYSTEM_STEAM_LIBRARY.to_string()];
    if !result.exists || !result.parsed {
        return libraries;
    }
    libraries.extend(result.paths);
    libraries
        .into_iter()
        .filter(|lib| Path::new(lib).exists())
        .collect()
}

/// The fully installed apps among `records` that `keep` accepts: `StateFlags` has bit 4 and the app id
/// parses. A later record for an app replaces an earlier one, as a JavaScript `Map.set` does.
fn installed_map(
    records: &[ScannedAcf],
    keep: impl Fn(&ScannedAcf) -> bool,
) -> BTreeMap<u64, AcfInstall> {
    let mut map = BTreeMap::new();
    for rec in records {
        let Some(appid) = fully_installed_app_id(rec) else {
            continue;
        };
        if keep(rec) {
            map.insert(appid, installed_entry(rec));
        }
    }
    map
}

/// The apps whose manifest has `StateFlags` without the fully-installed bit (`isFullyInstalledStateFlags`
/// negated), de-duplicated, in scan order. A manifest with no `StateFlags` is neither installed nor
/// incomplete.
fn incomplete_set(records: &[ScannedAcf]) -> Vec<u64> {
    let mut seen = BTreeSet::new();
    let mut incomplete = Vec::new();
    for rec in records {
        let (Some(appid), Some(flags)) = (
            parse_int(rec.record.appid.as_deref().unwrap_or("")),
            rec.record.state_flags,
        ) else {
            continue;
        };
        if flags & 4 == 0 && seen.insert(appid) {
            incomplete.push(appid);
        }
    }
    incomplete
}

fn fully_installed_app_id(rec: &ScannedAcf) -> Option<u64> {
    let appid = parse_int(rec.record.appid.as_deref().unwrap_or(""))?;
    (rec.record.state_flags? & 4 != 0).then_some(appid)
}

/// An install record. A missing `SizeOnDisk` key reads as `0`; an unreadable value leaves the size out
/// (quick 261204-qz4), where the TypeScript `filesize` threw and failed the whole Refresh.
fn installed_entry(rec: &ScannedAcf) -> AcfInstall {
    let install_path = node_join(&[
        &rec.steamapps_dir,
        "common",
        rec.record.installdir.as_deref().unwrap_or(""),
    ]);
    let size = rec.record.size_on_disk.as_deref().unwrap_or("0");
    AcfInstall {
        install_path,
        install_size: size_on_disk_bytes(size).map(|b| filesize(b, true)),
        buildid: rec.record.buildid.clone(),
    }
}

/// `parseInt(text, 10)` for the values an ACF holds: leading whitespace, an optional `+`, then the leading
/// digits. A sign of `-`, no digits, or a value past `u64` is not an app id.
fn parse_int(text: &str) -> Option<u64> {
    let t = text.trim_start();
    let t = t.strip_prefix('+').unwrap_or(t);
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The bytes a `SizeOnDisk` reads as: a decimal number that is finite and not negative. Anything else,
/// the empty string included, is unreadable (`None`) and its size is withheld (quick 261204-qz4).
fn size_on_disk_bytes(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if !t
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
    {
        return None;
    }
    t.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}

/// Node's `path.join` for the host's separator: the parts are joined, empty parts skipped, `.` and `..`
/// resolved lexically, and a trailing separator kept when the last part had one.
fn node_join(parts: &[&str]) -> String {
    join_with(parts, std::path::MAIN_SEPARATOR)
}

fn join_with(parts: &[&str], sep: char) -> String {
    let windows = sep == '\\';
    let joined = parts
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| {
            if windows {
                p.replace('/', "\\")
            } else {
                (*p).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(&sep.to_string());
    if joined.is_empty() {
        return ".".to_string();
    }
    let absolute = joined.starts_with(sep);
    let trailing = joined.ends_with(sep);
    let mut stack: Vec<&str> = Vec::new();
    for segment in joined.split(sep) {
        match segment {
            "" | "." => {}
            ".." => {
                let drive = windows && stack.len() == 1 && stack[0].ends_with(':');
                if stack.last().is_some_and(|last| *last != "..") && !drive {
                    stack.pop();
                } else if !absolute && !drive {
                    stack.push("..");
                }
            }
            other => stack.push(other),
        }
    }
    let mut out = String::new();
    if absolute {
        out.push(sep);
    }
    out.push_str(&stack.join(&sep.to_string()));
    if out.is_empty() {
        out.push('.');
    }
    if trailing && !out.ends_with(sep) {
        out.push(sep);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The metadata snapshot
// ---------------------------------------------------------------------------------------------

/// Whether `entry` holds something the user decided, which no later fetch would bring back:
/// `forcedWindowsViaBottle` (they took the Windows version), `bridge.userRoute` (their own bridge or bottle
/// override), `bridge.noticeAcknowledgedFor` and `bridge.limitedNoticeShown` (notices they answered or saw).
fn holds_user_choice(entry: &Json) -> bool {
    let set = |value: Option<&Json>| !matches!(value, None | Some(Json::Null | Json::Bool(false)));
    let bridge = entry.get("bridge");
    set(entry.get("forcedWindowsViaBottle"))
        || ["userRoute", "noticeAcknowledgedFor", "limitedNoticeShown"]
            .iter()
            .any(|key| set(bridge.and_then(|bridge| bridge.get(key))))
}

/// A deep copy of every `steam_metadata` entry, without the version envelope and the `__timestamp`
/// bookkeeping (`CacheStore.entries()` and the `structuredClone` loop of `buildRustRefreshInputs`). Taken
/// before the Refresh call: it is what the apply compares against afterwards.
pub fn snapshot_metadata(store: &Store) -> Json {
    let mut copy = Obj::new();
    for (key, entry) in store.snapshot() {
        if key == "__timestamp" || key.starts_with("__timestamp.") {
            continue;
        }
        copy.insert_js(key, entry);
    }
    Json::Obj(copy)
}

// ---------------------------------------------------------------------------------------------
// The stale-skip apply
// ---------------------------------------------------------------------------------------------

/// Whether `key` is a numeric appId: only such a key is a `steam_metadata` entry, never a dot path.
fn is_app_id(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit())
}

/// What [`apply_metadata_updates`] did, as counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MetadataApply {
    /// Entries written.
    pub applied: usize,
    /// Entries skipped because a concurrent writer changed (or removed) them since `sent` was taken.
    pub stale: usize,
    /// Entries the store refused: it is read-only or evicted, or the key is not a numeric app id.
    pub refused: usize,
}

/// Applies a Refresh's `metadataUpdates` to the `steam_metadata` store, skipping every entry that no longer
/// equals what was `sent`: a concurrent writer (lazy enrichment, a per-game capture) wins (T-79-127).
///
/// Per app id, in the order of `updates`, the compare and the write are one atomic store operation
/// ([`Store::set_if_unchanged`], or [`Store::set_if_still_absent`] for an entry that was not in `sent`).
/// An applied entry also gets its `__timestamp.<appId>`, as `CacheStore.set` writes it; `clock` supplies
/// the time. This replaces the TypeScript `withPlatformCaptureLock` section.
///
/// Logs the counts only.
pub fn apply_metadata_updates(
    store: &Store,
    clock: &dyn Clock,
    sent: &Json,
    updates: &Json,
) -> MetadataApply {
    let mut result = MetadataApply::default();
    if let Json::Obj(updates) = updates {
        for (app_id, update) in updates.iter() {
            if !is_app_id(app_id) {
                result.refused += 1;
                continue;
            }
            let outcome = match sent.get(app_id) {
                Some(was) => store.set_if_unchanged(app_id, was, update.clone(), Origin::Rust),
                None => store.set_if_still_absent(app_id, update.clone(), Origin::Rust),
            };
            match outcome {
                Ok(CasOutcome::Applied(_)) => {
                    let stamp = Json::Str(js_date_string(clock.now_ms() as i64));
                    match store.set(&format!("__timestamp.{app_id}"), stamp) {
                        Ok(()) => result.applied += 1,
                        Err(_) => result.refused += 1,
                    }
                }
                // Changed since it was sent, or gone: the TypeScript compare was unequal either way.
                Ok(CasOutcome::Stale | CasOutcome::Absent) => result.stale += 1,
                Err(_) => result.refused += 1,
            }
        }
    }
    log::info!(
        "Steam Refresh metadata: written={} staleSkipped={}",
        result.applied,
        result.stale
    );
    result
}

/// Drops the `steam_metadata` entry, and its `__timestamp.<appId>`, of each app in `removed`: the apps a
/// Refresh took out of the library that Steam's answer proves the account no longer holds. The number
/// dropped.
///
/// An entry is kept when its appId is in `keep` (installed, or being installed), when it was not in `sent`,
/// or when it holds a choice of the user's ([`holds_user_choice`]): the whole entry then stays, art and all.
/// Each delete is against the value in `sent` under the store's one lock, so a verdict, an enrichment or a
/// route choice written while the Refresh ran wins. A store that refuses is counted and is not an error.
pub fn forget_removed_metadata(
    store: &Store,
    sent: &Json,
    removed: &[String],
    keep: &HashSet<String>,
) -> usize {
    let (mut dropped, mut refused) = (0, 0);
    for app_id in removed {
        if !is_app_id(app_id) || keep.contains(app_id) {
            continue;
        }
        let Some(was) = sent.get(app_id).filter(|was| !holds_user_choice(was)) else {
            continue;
        };
        match store.remove_if_unchanged(app_id, was, Origin::Rust) {
            Ok(CasOutcome::Applied(_)) => {
                dropped += 1;
                if store.remove(&format!("__timestamp.{app_id}")).is_err() {
                    refused += 1;
                }
            }
            // Changed since it was sent, or already gone: the later writer wins.
            Ok(CasOutcome::Stale | CasOutcome::Absent) => {}
            Err(_) => refused += 1,
        }
    }
    log::info!("Steam Refresh metadata: dropped={dropped} refused={refused}");
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_allowlist_parses_and_holds_numeric_seed_ids() {
        let ids = bridge_allowlist_seed_ids().expect("the bundled allowlist is valid");
        assert!(!ids.is_empty());
        assert!(ids.iter().all(|id| id.bytes().all(|b| b.is_ascii_digit())));
    }

    #[test]
    fn a_malformed_allowlist_is_an_error_not_an_empty_list() {
        for bad in [
            "not json",
            r#"{"version":1,"seed":[{"appId":"1"}]}"#,
            r#"{"version":2,"seed":[]}"#,
            r#"{"version":2,"seed":[{"appId":"x1"}]}"#,
            r#"{"version":2}"#,
        ] {
            assert_eq!(parse_allowlist(bad), Err(InputsError::Allowlist), "{bad}");
        }
        assert_eq!(
            parse_allowlist(r#"{"version":2,"seed":[{"appId":"7","title":"t"}],"knownBad":[]}"#),
            Ok(vec!["7".to_string()])
        );
    }

    #[test]
    fn node_join_matches_path_join() {
        assert_eq!(
            join_with(&["/a/steamapps", "common", "G"], '/'),
            "/a/steamapps/common/G"
        );
        // An empty installdir adds nothing, and no trailing separator appears.
        assert_eq!(
            join_with(&["/a/steamapps", "common", ""], '/'),
            "/a/steamapps/common"
        );
        assert_eq!(join_with(&["/a", "common", "../x"], '/'), "/a/x");
        assert_eq!(join_with(&["/a", "b/"], '/'), "/a/b/");
        assert_eq!(join_with(&["", ""], '/'), ".");
        assert_eq!(
            join_with(&["C:\\Steam", "steamapps", "common", "G"], '\\'),
            "C:\\Steam\\steamapps\\common\\G"
        );
        assert_eq!(
            join_with(&["C:/Steam/", "common"], '\\'),
            "C:\\Steam\\common"
        );
    }

    #[test]
    fn parse_int_reads_the_leading_digits_like_parse_int() {
        assert_eq!(parse_int("730"), Some(730));
        assert_eq!(parse_int("  42abc"), Some(42));
        assert_eq!(parse_int("+7"), Some(7));
        assert_eq!(parse_int("-7"), None);
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("abc"), None);
    }

    #[test]
    fn an_unreadable_size_has_no_bytes() {
        for raw in ["", "  ", "12abc", "inf", "NaN", "-5"] {
            assert_eq!(size_on_disk_bytes(raw), None, "{raw:?}");
        }
        assert_eq!(size_on_disk_bytes("1048576"), Some(1_048_576.0));
        assert_eq!(size_on_disk_bytes(" 12 "), Some(12.0));
        assert_eq!(size_on_disk_bytes("0"), Some(0.0));
    }

    #[test]
    fn a_steam_fix_file_name_gives_its_app_id() {
        assert_eq!(
            steam_fix_app_id("57300-steam.json").as_deref(),
            Some("57300")
        );
        assert_eq!(steam_fix_app_id("57300-steam.profile.json"), None);
        assert_eq!(steam_fix_app_id("abc-steam.json"), None);
        assert_eq!(steam_fix_app_id("-steam.json"), None);
        assert_eq!(steam_fix_app_id("57300-gog.json"), None);
    }
}
