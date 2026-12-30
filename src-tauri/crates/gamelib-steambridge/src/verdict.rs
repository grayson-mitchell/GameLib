//! The `.bridge` verdict record (`steam_metadata.<appId>.bridge`): its shape, and the zod rules serde does
//! not apply (`bridge/bridgeVerdict.ts`, `bridgeVerdictSchema`).
//!
//! Moved here byte for byte from `gamelib-steamlaunch`'s `route.rs` in 95-01 (research assumption A1: the
//! schema has no dependency on the launch crate, so it can sit below it). `gamelib-steamlaunch` imports
//! these names from this module; there is no re-export, so every user names the new path.
//!
//! One record, one schema. Nothing in Phase 95 adds a second bridge record or verdict source.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::auto_cloud::rules::{SaveFolder, SaveRules};
use crate::ports::BridgeStore;

/// Serialises every read-modify-write of a `.bridge` record in this process. The writers read the record,
/// edit a copy and replace the whole sub-record, so two overlapping writers on one app would lose the
/// earlier write; the install flow, the launch route and the update follow-ups run on different worker
/// threads. One process-wide lock (not per app: a record write is a few microseconds and the writers are
/// rare) is taken from the read to the replace and never held across a send, a spawn or another writer.
static BRIDGE_WRITE: Mutex<()> = Mutex::new(());

/// Takes the `.bridge` write lock (see [`BRIDGE_WRITE`]); poison-tolerant, since a panicking writer leaves
/// the stored record whole (the replace is the last step). Hold it only around a read-then-replace pair.
pub fn lock_bridge_writes() -> MutexGuard<'static, ()> {
    BRIDGE_WRITE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The scanned arch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanArch {
    X86,
    X64,
}

/// `scan.status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Clean,
    Miss,
}

/// `scan.managedScan`: a Mono scan's counts, or an il2cpp title the scan did not read.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ManagedScan {
    Mono {
        assemblies: f64,
        #[serde(rename = "unservedFamilyImports")]
        unserved_family_imports: f64,
    },
    Il2cpp {
        reason: String,
    },
}

/// One original file's fingerprint.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Fingerprint {
    pub size: f64,
    pub sha1: String,
}

/// `bridge.scan`: the post-install import scan.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanVerdict {
    pub status: ScanStatus,
    pub arch: ScanArch,
    pub missing_symbols: Vec<String>,
    pub interface_versions: Map<String, Value>,
    pub stubbed_interfaces: Vec<String>,
    pub shim_export_set_version: String,
    pub scanned_at: String,
    #[serde(default)]
    pub drm_wrapper: Option<DrmWrapper>,
    #[serde(default)]
    pub managed_scan: Option<ManagedScan>,
    #[serde(default)]
    pub original_fingerprints: Option<std::collections::BTreeMap<String, Fingerprint>>,
    /// The entries of `missing_symbols` that a PE of the game really imports (quick 261230-r7h): a likely crash, where a
    /// name found only as a string or a lazy P/Invoke is not. Absent when there is none.
    #[serde(default)]
    pub missing_imports: Option<Vec<String>>,
    /// The missing-imports notice was shown for this scan. It lives in the scan, so a new scan warns again.
    #[serde(default)]
    pub missing_imports_notice_shown: Option<bool>,
}

/// `scan.drmWrapper`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DrmWrapper {
    Steamstub,
}

/// `bridge.steamApi`: the prescreen's (or the scan's) steam_api bitness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SteamApi {
    None,
    X86,
    X64,
    Both,
    Unknown,
}

impl SteamApi {
    /// `parsePrescreenReply`: the four answers it knows, else `unknown`.
    pub fn from_prescreen(reply: &Value) -> SteamApi {
        match reply.as_str() {
            Some("none") => SteamApi::None,
            Some("x86") => SteamApi::X86,
            Some("x64") => SteamApi::X64,
            Some("both") => SteamApi::Both,
            _ => SteamApi::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SteamApi::None => "none",
            SteamApi::X86 => "x86",
            SteamApi::X64 => "x64",
            SteamApi::Both => "both",
            SteamApi::Unknown => "unknown",
        }
    }
}

/// `bridge.userRoute`, and a route verdict's `userRoute`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UserRoute {
    Bottle,
    Bridge,
}

/// `bridge.drm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VerdictDrm {
    Ceg,
}

/// `bridge.mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BridgeMode {
    SteamclientLayer,
    Tcp,
}

/// `bridge.launchTarget`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct LaunchTarget {
    pub executable: String,
    pub installdir: String,
    #[serde(default)]
    pub workingdir: Option<String>,
    /// PICS `config.launch.<n>.arguments`, raw (split at launch). Absent for an entry without any,
    /// never `null`, which the read refuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
}

/// The serde twin of the `.bridge` zod schema (`bridgeVerdictSchema`). As zod's non-strict objects do, an
/// unknown member is dropped, not refused; a known member of the wrong type, an enum value outside its
/// set, an explicit `null` where zod takes `optional()`, a `launchTarget` string outside 1..=512 code points
/// or a Mono count that is not a non-negative integer refuses the whole record, which then reads as
/// never scanned. Build it through [`parse_bridge_verdict`], which applies the rules serde does not.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeVerdict {
    #[serde(default)]
    pub scan: Option<ScanVerdict>,
    #[serde(default)]
    pub steam_api: Option<SteamApi>,
    #[serde(default)]
    pub user_route: Option<UserRoute>,
    #[serde(default)]
    pub notice_acknowledged_for: Option<String>,
    #[serde(default)]
    pub limited_notice_shown: Option<bool>,
    #[serde(default)]
    pub identity_fallback: Option<bool>,
    /// Steam's app info lists save folders (Auto-Cloud) that Mac Steam has no place for, so a bridged game's saves
    /// there do not sync. Absent until a full PICS answer was read.
    #[serde(default)]
    pub auto_cloud: Option<bool>,
    /// The Auto-Cloud save folders GameLib copies between Mac Steam and the bottle. Absent as `auto_cloud` is.
    #[serde(default)]
    pub save_folders: Option<Vec<SaveFolder>>,
    #[serde(default)]
    pub launch_target: Option<LaunchTarget>,
    #[serde(default)]
    pub drm: Option<VerdictDrm>,
    #[serde(default)]
    pub mode: Option<BridgeMode>,
    #[serde(default)]
    pub interface_versions: Option<Map<String, Value>>,
    #[serde(default)]
    pub original_fingerprints: Option<std::collections::BTreeMap<String, Fingerprint>>,
}

const VERDICT_OPTIONALS: [&str; 13] = [
    "scan",
    "steamApi",
    "userRoute",
    "noticeAcknowledgedFor",
    "limitedNoticeShown",
    "identityFallback",
    "autoCloud",
    "saveFolders",
    "launchTarget",
    "drm",
    "mode",
    "interfaceVersions",
    "originalFingerprints",
];

const SCAN_OPTIONALS: [&str; 5] = [
    "drmWrapper",
    "managedScan",
    "originalFingerprints",
    "missingImports",
    "missingImportsNoticeShown",
];

/// A present member that is `null` (zod's `optional()` takes `undefined`, never `null`).
fn has_null(object: &Map<String, Value>, keys: &[&str]) -> bool {
    keys.iter().any(|k| object.get(*k) == Some(&Value::Null))
}

/// `z.record(z.string(), z.string())`: an object whose every value is a string.
fn string_record(value: Option<&Value>) -> bool {
    value.is_none_or(|v| {
        v.as_object()
            .is_some_and(|m| m.values().all(Value::is_string))
    })
}

/// `z.string().min(1).max(512)`. Zod 4 counts code points, not UTF-16 units (the recorded `verdict` goldens
/// hold 256 and 512 astral characters accepted, 513 refused), so a string of 257 astral characters is 514
/// UTF-16 units and still valid.
pub(crate) fn zod_len_ok(s: &str) -> bool {
    (1..=512).contains(&s.chars().count())
}

fn non_negative_int(n: f64) -> bool {
    n >= 0.0 && n.fract() == 0.0
}

/// The zod rules serde does not apply (see [`BridgeVerdict`]).
fn zod_rules_hold(verdict: &BridgeVerdict, raw: &Map<String, Value>) -> bool {
    if has_null(raw, &VERDICT_OPTIONALS) || !string_record(raw.get("interfaceVersions")) {
        return false;
    }
    if let Some(scan) = raw.get("scan").and_then(Value::as_object) {
        if has_null(scan, &SCAN_OPTIONALS) || !string_record(scan.get("interfaceVersions")) {
            return false;
        }
    }
    if let Some(target) = raw.get("launchTarget").and_then(Value::as_object) {
        if target.get("workingdir") == Some(&Value::Null)
            || target.get("arguments") == Some(&Value::Null)
        {
            return false;
        }
    }
    if let Some(target) = &verdict.launch_target {
        if !zod_len_ok(&target.executable)
            || !zod_len_ok(&target.installdir)
            || target.workingdir.as_deref().is_some_and(|w| !zod_len_ok(w))
            || target.arguments.as_deref().is_some_and(|a| !zod_len_ok(a))
        {
            return false;
        }
    }
    match verdict.scan.as_ref().and_then(|s| s.managed_scan.as_ref()) {
        Some(ManagedScan::Mono {
            assemblies,
            unserved_family_imports,
        }) => non_negative_int(*assemblies) && non_negative_int(*unserved_family_imports),
        Some(ManagedScan::Il2cpp { reason }) => reason == "il2cpp: not scanned",
        None => true,
    }
}

/// `bridgeVerdictSchema.safeParse(raw)`: the verdict, or `None` when the record fails the shape (logged).
pub fn parse_bridge_verdict(raw: &Value) -> Option<BridgeVerdict> {
    let object = raw.as_object()?;
    let verdict: BridgeVerdict = serde_json::from_value(raw.clone()).ok()?;
    zod_rules_hold(&verdict, object).then_some(verdict)
}

/// `readBridgeVerdict`: the stored `.bridge` record of `app_id` as a verdict, `None` for a non-numeric app
/// id, no record, a falsy record (`null`, `false`, `0`, `""`: the TypeScript's `!existing?.bridge`) or a
/// record that fails the shape (logged by app id only, T-28-04). `None` is "never scanned", the safe default
/// direction: a reader never crashes the routing decision that depends on it.
pub fn read_bridge_verdict(store: &dyn BridgeStore, app_id: &str) -> Option<BridgeVerdict> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let raw = store.bridge_record(app_id)?;
    if !js_truthy(&raw) {
        return None;
    }
    let parsed = parse_bridge_verdict(&raw);
    if parsed.is_none() {
        log::warn!(
            "bridgeVerdict: appId {app_id} -- stored bridge verdict failed shape validation, treating as never-scanned"
        );
    }
    parsed
}

/// `readBridgeModeVerdict`: the persisted bridge mode, `None` when never recorded or the record is refused.
pub fn read_bridge_mode_verdict(store: &dyn BridgeStore, app_id: &str) -> Option<BridgeMode> {
    read_bridge_verdict(store, app_id)?.mode
}

/// `setBridgeLaunchTarget`: records the Windows launch entry PICS resolved in `.bridge.launchTarget`, so a
/// later Play for a license-gated app (anonymous PICS answers `public_only`) with no open Steam session can
/// still resolve its exe.
///
/// The write is the `.bridge` sub-record only (Pitfall 5): the record is read, `launchTarget` is the one
/// member changed, and the whole record goes back through [`BridgeStore::replace_bridge_record`], which
/// writes `steam_metadata.<appId>.bridge` and nothing else in the entry. No other key of the entry is read
/// or written, so a `mac_arch` verdict the library owner wrote a moment before survives.
///
/// Answers `Ok(true)` when the store holds the target afterwards (written, or already identical, which
/// writes nothing), `Ok(false)` when nothing was written: a non-numeric app id, an empty or oversized
/// member, or an app with no `steam_metadata` entry. Two differences from the TypeScript, both recorded in
/// `verdict/deltas.json`: it fabricated a minimal entry for an app with none (the Rust never creates an
/// entry; the library owner does), and it counted UTF-16 units against the 512 bound where the reader
/// counts code points (the writer now uses the reader's own rule, so it can never refuse what the reader
/// accepts). Logs the app id only (T-28-04).
pub fn set_launch_target(
    store: &dyn BridgeStore,
    app_id: &str,
    target: &LaunchTarget,
) -> Result<bool, String> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        log::warn!("bridgeVerdict: setBridgeLaunchTarget rejected a non-numeric appId");
        return Ok(false);
    }
    if !zod_len_ok(&target.executable)
        || !zod_len_ok(&target.installdir)
        || target.workingdir.as_deref().is_some_and(|w| !zod_len_ok(w))
        || target.arguments.as_deref().is_some_and(|a| !zod_len_ok(a))
    {
        log::warn!(
            "bridgeVerdict: setBridgeLaunchTarget rejected an empty or oversized launch target for appId {app_id}"
        );
        return Ok(false);
    }

    let _write = lock_bridge_writes();
    let mut record = match store.bridge_record(app_id) {
        Some(Value::Object(record)) => record,
        _ => Map::new(),
    };
    let identical = record
        .get("launchTarget")
        .and_then(Value::as_object)
        .is_some_and(|current| {
            current.get("executable").and_then(Value::as_str) == Some(target.executable.as_str())
                && current.get("installdir").and_then(Value::as_str)
                    == Some(target.installdir.as_str())
                && current.get("workingdir").and_then(Value::as_str) == target.workingdir.as_deref()
                && current.get("workingdir").is_some() == target.workingdir.is_some()
                && current.get("arguments").and_then(Value::as_str) == target.arguments.as_deref()
                && current.get("arguments").is_some() == target.arguments.is_some()
        });
    if identical {
        return Ok(true);
    }

    let mut launch_target = Map::new();
    launch_target.insert(
        "executable".to_string(),
        Value::String(target.executable.clone()),
    );
    launch_target.insert(
        "installdir".to_string(),
        Value::String(target.installdir.clone()),
    );
    if let Some(workingdir) = &target.workingdir {
        launch_target.insert("workingdir".to_string(), Value::String(workingdir.clone()));
    }
    if let Some(arguments) = &target.arguments {
        launch_target.insert("arguments".to_string(), Value::String(arguments.clone()));
    }
    record.insert("launchTarget".to_string(), Value::Object(launch_target));
    store.replace_bridge_record(app_id, Some(Value::Object(record)))
}

/// A numeric app id (`NUMERIC_APP_ID`): digits only, never empty.
fn is_numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The one write path of the `.bridge` writers below (Pitfall 5). The app id is checked before any read
/// (T-95.2-04); the stored record is read, `change` edits the member it owns on a copy (it answers `Err`
/// with a fixed reason word to refuse the write), and only a record that differs goes back through
/// [`BridgeStore::replace_bridge_record`], which writes `steam_metadata.<appId>.bridge` and nothing else in
/// the entry (T-95.2-03). Never creates an entry: an app with none answers `Ok(false)`.
///
/// Answers `Ok(true)` when the store holds the requested record afterwards (written, or already identical,
/// which writes nothing, as [`set_launch_target`] does), `Ok(false)` when nothing was written: a refusal, an
/// app with no entry, or a removal from a record that does not exist. Logs the writer name, the app id and a
/// reason word only (T-28-04).
fn write_bridge_record(
    store: &dyn BridgeStore,
    writer: &str,
    app_id: &str,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), &'static str>,
) -> Result<bool, String> {
    if !is_numeric_app_id(app_id) {
        log::warn!("bridgeVerdict: {writer} rejected a non-numeric appId");
        return Ok(false);
    }
    let _write = lock_bridge_writes();
    let current = match store.bridge_record(app_id) {
        Some(Value::Object(record)) => Some(record),
        _ => None,
    };
    let mut record = current.clone().unwrap_or_default();
    if let Err(reason) = change(&mut record) {
        log::warn!("bridgeVerdict: {writer} refused for appId {app_id}: {reason}");
        return Ok(false);
    }
    if current.as_ref() == Some(&record) {
        return Ok(true);
    }
    if current.is_none() && record.is_empty() {
        return Ok(false);
    }
    store.replace_bridge_record(app_id, Some(Value::Object(record)))
}

/// `writeBridgeScanVerdict`: persists the result of a completed import scan. `scan` REPLACES the `scan`
/// member and every other member of the record is kept (the TypeScript's `{ ...existing.bridge, scan }`).
///
/// The merged record must parse through [`parse_bridge_verdict`]: a scan the reader would refuse is refused
/// here (`Ok(false)`, reason word `merged-record-fails-the-shape`), never written, because a stored record
/// the reader refuses reads as never scanned and the install's verdict would be lost silently. A record
/// that does not change makes no write. The Rust never creates a `steam_metadata` entry (the TypeScript
/// fabricated a minimal one): an app with none answers `Ok(false)`.
pub fn write_scan_verdict(
    store: &dyn BridgeStore,
    app_id: &str,
    scan: &Value,
) -> Result<bool, String> {
    write_bridge_record(store, "writeBridgeScanVerdict", app_id, |record| {
        record.insert("scan".to_string(), scan.clone());
        parse_bridge_verdict(&Value::Object(record.clone()))
            .map(|_| ())
            .ok_or("merged-record-fails-the-shape")
    })
}

/// A closed-set member as the JSON string the TypeScript wrote.
fn member<T: Serialize>(value: T) -> Result<Value, &'static str> {
    serde_json::to_value(value).map_err(|_| "member-does-not-serialise")
}

/// `setBridgeSteamApiPrescreen` (D-51-06): persists the pre-install depot-manifest prescreen signal as
/// `.bridge.steamApi`, independent of any post-install `scan`. A record that does not change makes no
/// write; an app with no entry answers `Ok(false)` (see [`write_scan_verdict`]).
pub fn set_steam_api_prescreen(
    store: &dyn BridgeStore,
    app_id: &str,
    steam_api: SteamApi,
) -> Result<bool, String> {
    write_bridge_record(store, "setBridgeSteamApiPrescreen", app_id, |record| {
        record.insert("steamApi".to_string(), member(steam_api)?);
        Ok(())
    })
}

/// `setBridgeUserRoute` (D-51-10/11): persists the user's own bridge/bottle override as `.bridge.userRoute`;
/// `None` REMOVES the member (the key goes, never a stored `null`). Removing a member that is not there
/// makes no write. A same-value set makes no write either, where the TypeScript rewrote the entry (the
/// stored record is identical, so only the write count differs).
pub fn set_user_route(
    store: &dyn BridgeStore,
    app_id: &str,
    user_route: Option<UserRoute>,
) -> Result<bool, String> {
    write_bridge_record(store, "setBridgeUserRoute", app_id, |record| {
        match user_route {
            Some(route) => record.insert("userRoute".to_string(), member(route)?),
            None => record.remove("userRoute"),
        };
        Ok(())
    })
}

/// `writeBridgeDrmVerdict` (quick 261024-br4): persists (or, for `None`, removes) the post-install Steam DRM
/// finding as `.bridge.drm`. Removing a finding that is not stored makes no write.
pub fn write_drm_verdict(
    store: &dyn BridgeStore,
    app_id: &str,
    drm: Option<VerdictDrm>,
) -> Result<bool, String> {
    write_bridge_record(store, "writeBridgeDrmVerdict", app_id, |record| {
        match drm {
            Some(drm) => record.insert("drm".to_string(), member(drm)?),
            None => record.remove("drm"),
        };
        Ok(())
    })
}

/// `writeBridgeModeVerdict` (59-REVIEW WR-04): persists the bridge mode the launch or the install prefetch
/// resolved as `.bridge.mode`, so engine state can exclude DRM-mode titles without an exe scan. No write
/// when the value is unchanged.
pub fn write_mode_verdict(
    store: &dyn BridgeStore,
    app_id: &str,
    mode: BridgeMode,
) -> Result<bool, String> {
    write_bridge_record(store, "writeBridgeModeVerdict", app_id, |record| {
        record.insert("mode".to_string(), member(mode)?);
        Ok(())
    })
}

/// JavaScript truthiness of a stored member, as `readBridgeVerdict` and `clearBridgeScanVerdict` test it.
fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `clearBridgeScanVerdict`: removes the `scan` member of the record (the user's own `userRoute` override
/// and every other member survive untouched) and retains two members of the cleared scan at the TOP level of
/// the record, as the recorded steps show:
///
/// - a non-empty `interfaceVersions` pool (51-REVIEW WR-01): for an already-shimmed target it is the only
///   version source left, and losing it would leave the title a permanent `@unknown-version` miss;
/// - a non-empty `originalFingerprints` map (quick 261026-u1a): the lif guard reads an absent fingerprint as
///   changed, which cost one rescan and shim re-place per auto-clear.
///
/// An empty or absent pool or map leaves any previously retained one in place. A record with no `scan` is
/// left alone: no write, and an app with no entry answers `Ok(false)` (the TypeScript never fabricated one
/// here either). The retained members are read from the stored scan, never typed.
pub fn clear_scan_verdict(store: &dyn BridgeStore, app_id: &str) -> Result<bool, String> {
    write_bridge_record(store, "clearBridgeScanVerdict", app_id, |record| {
        if !record.get("scan").is_some_and(js_truthy) {
            return Ok(());
        }
        let scan = record.remove("scan").unwrap_or(Value::Null);
        for key in ["interfaceVersions", "originalFingerprints"] {
            if let Some(retained) = scan
                .get(key)
                .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
            {
                record.insert(key.to_string(), retained.clone());
            }
        }
        Ok(())
    })
}

/// `setBridgeNoticeAcknowledged` (D-51-08): records which `SteamBridgeRouteReason` the user acknowledged when
/// they last dismissed or accepted a route-related dialog, as `.bridge.noticeAcknowledgedFor`. The same
/// reason again makes no write; an app with no entry answers `Ok(false)` (see [`write_scan_verdict`]).
pub fn set_notice_acknowledged(
    store: &dyn BridgeStore,
    app_id: &str,
    reason: &str,
) -> Result<bool, String> {
    write_bridge_record(store, "setBridgeNoticeAcknowledged", app_id, |record| {
        record.insert(
            "noticeAcknowledgedFor".to_string(),
            Value::String(reason.to_string()),
        );
        Ok(())
    })
}

/// `markBridgeLimitedNoticeShown` (D-51-02): marks the one-time "limited functionality" notice as shown for
/// this game, as `.bridge.limitedNoticeShown = true`. Idempotent: once already true it makes no write. The
/// TypeScript fabricated a minimal entry for an app with none (`getOrCreateEntryForWrite`); no recorded step
/// writes for such an app, and the Rust never creates an entry (the library owner does), so it answers
/// `Ok(false)` there as every `.bridge` writer here does.
pub fn mark_limited_notice_shown(store: &dyn BridgeStore, app_id: &str) -> Result<bool, String> {
    write_bridge_record(store, "markBridgeLimitedNoticeShown", app_id, |record| {
        record.insert("limitedNoticeShown".to_string(), Value::Bool(true));
        Ok(())
    })
}

/// Marks the missing-imports notice as shown for the stored scan, as `.bridge.scan.missingImportsNoticeShown = true`
/// (quick 261230-r7h). A record with no scan is left alone.
pub fn mark_missing_imports_notice_shown(
    store: &dyn BridgeStore,
    app_id: &str,
) -> Result<bool, String> {
    write_bridge_record(store, "markMissingImportsNoticeShown", app_id, |record| {
        let Some(Value::Object(scan)) = record.get_mut("scan") else {
            return Err("no-stored-scan");
        };
        scan.insert("missingImportsNoticeShown".to_string(), Value::Bool(true));
        Ok(())
    })
}

/// `setBridgeIdentityFallback` (D-51-04): records whether the bridge helper fell back to AppID 480
/// identity-only for this game, as `.bridge.identityFallback` (a boolean, `false` is stored as `false`).
///
/// The write is the `.bridge` sub-record only (Pitfall 5). A value already stored makes no write, where the
/// TypeScript rewrote the entry (the stored record is identical, so only the write count differs; no
/// recorded step sets a value already held). An app with no entry answers `Ok(false)` and a non-numeric
/// app id writes nothing (see [`write_scan_verdict`]).
pub fn set_identity_fallback(
    store: &dyn BridgeStore,
    app_id: &str,
    identity_fallback: bool,
) -> Result<bool, String> {
    write_bridge_record(store, "setBridgeIdentityFallback", app_id, |record| {
        record.insert(
            "identityFallback".to_string(),
            Value::Bool(identity_fallback),
        );
        Ok(())
    })
}

/// Records a game's Auto-Cloud rules: `.bridge.saveFolders`, the folders GameLib copies, and `.bridge.autoCloud`,
/// whether some saves do not sync. Same write rules as [`set_identity_fallback`]: the `.bridge` sub-record only, and no
/// write for values already stored.
pub fn set_save_rules(
    store: &dyn BridgeStore,
    app_id: &str,
    rules: &SaveRules,
) -> Result<bool, String> {
    let folders = serde_json::to_value(&rules.folders).map_err(|e| e.to_string())?;
    write_bridge_record(store, "setBridgeSaveRules", app_id, |record| {
        record.insert("autoCloud".to_string(), Value::Bool(rules.unsynced));
        record.insert("saveFolders".to_string(), folders);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Moved from `gamelib-steamlaunch`'s `route_verdict_twin_mirrors_zod` (95-01): the schema's own test.
    #[test]
    fn verdict_twin_mirrors_zod() {
        let base = json!({ "steamApi": "x86", "somethingNew": 1 });
        assert_eq!(
            parse_bridge_verdict(&base).and_then(|v| v.steam_api),
            Some(SteamApi::X86),
            "an unknown member is dropped, not refused"
        );
        assert!(parse_bridge_verdict(&json!({ "steamApi": "arm" })).is_none());
        assert!(parse_bridge_verdict(&json!({ "userRoute": null })).is_none());
        assert!(parse_bridge_verdict(&json!({ "identityFallback": "true" })).is_none());
        assert!(parse_bridge_verdict(&json!({
            "launchTarget": { "executable": "", "installdir": "x" }
        }))
        .is_none());
        assert!(parse_bridge_verdict(&json!([])).is_none());
    }

    /// Every declared key survives a parse and a re-serialise (Pitfall 2: a key the twin drops is a key
    /// the next write loses).
    #[test]
    fn every_declared_key_round_trips() {
        let record = json!({
            "scan": {
                "status": "miss",
                "arch": "x64",
                "missingSymbols": ["A"],
                "interfaceVersions": { "SteamUser": "SteamUser023" },
                "stubbedInterfaces": ["B"],
                "shimExportSetVersion": "v1",
                "scannedAt": "2026-01-01T00:00:00.000Z",
                "drmWrapper": "steamstub",
                "managedScan": { "kind": "mono", "assemblies": 3.0, "unservedFamilyImports": 0.0 },
                "originalFingerprints": { "a.dll": { "size": 1.0, "sha1": "ab" } },
                "missingImports": ["A"],
                "missingImportsNoticeShown": true
            },
            "steamApi": "both",
            "userRoute": "bridge",
            "noticeAcknowledgedFor": "x",
            "limitedNoticeShown": true,
            "identityFallback": false,
            "autoCloud": true,
            "saveFolders": [{
                "steamRoot": "appSupport", "steamPath": "com.g", "gameRoot": "localLow", "gamePath": "S/G",
                "pattern": "*.sav", "siblings": ["tga"], "recursive": true
            }],
            "launchTarget": { "executable": "a\\b.exe", "installdir": "G", "workingdir": "w", "arguments": "-x" },
            "drm": "ceg",
            "mode": "steamclient-layer",
            "interfaceVersions": { "SteamUser": "SteamUser023" },
            "originalFingerprints": { "a.dll": { "size": 2.0, "sha1": "cd" } }
        });
        let parsed = parse_bridge_verdict(&record).expect("a full record parses");
        let again = serde_json::to_value(&parsed).expect("serialises");
        assert_eq!(again, record);
    }

    /// The zod rules serde does not apply each refuse the whole record.
    #[test]
    fn the_zod_only_rules_refuse() {
        // A launchTarget string past 512 code points.
        let long = "x".repeat(513);
        assert!(parse_bridge_verdict(&json!({
            "launchTarget": { "executable": long, "installdir": "G" }
        }))
        .is_none());
        // Zod 4 counts code points: 512 astral characters (1024 UTF-16 units) hold, 513 do not.
        let astral = "\u{1F600}";
        assert!(parse_bridge_verdict(&json!({
            "launchTarget": { "executable": astral.repeat(512), "installdir": "G" }
        }))
        .is_some());
        assert!(parse_bridge_verdict(&json!({
            "launchTarget": { "executable": astral.repeat(513), "installdir": "G" }
        }))
        .is_none());
        // A null workingdir.
        assert!(parse_bridge_verdict(&json!({
            "launchTarget": { "executable": "a.exe", "installdir": "G", "workingdir": null }
        }))
        .is_none());
        // A non-integer Mono count.
        assert!(parse_bridge_verdict(&json!({
            "scan": {
                "status": "clean", "arch": "x86", "missingSymbols": [], "interfaceVersions": {},
                "stubbedInterfaces": [], "shimExportSetVersion": "v", "scannedAt": "t",
                "managedScan": { "kind": "mono", "assemblies": 1.5, "unservedFamilyImports": 0 }
            }
        }))
        .is_none());
        // An il2cpp reason other than the one zod literal.
        assert!(parse_bridge_verdict(&json!({
            "scan": {
                "status": "clean", "arch": "x86", "missingSymbols": [], "interfaceVersions": {},
                "stubbedInterfaces": [], "shimExportSetVersion": "v", "scannedAt": "t",
                "managedScan": { "kind": "il2cpp", "reason": "other" }
            }
        }))
        .is_none());
        // A non-string interfaceVersions value.
        assert!(parse_bridge_verdict(&json!({ "interfaceVersions": { "A": 1 } })).is_none());
    }

    /// An in-memory entry per app whose `bridge` member is the only thing a write replaces.
    struct Entries {
        all: std::sync::Mutex<std::collections::BTreeMap<String, Value>>,
        writes: std::sync::atomic::AtomicUsize,
    }

    impl Entries {
        fn with(app: &str, entry: Value) -> Entries {
            Entries {
                all: std::sync::Mutex::new([(app.to_string(), entry)].into_iter().collect()),
                writes: std::sync::atomic::AtomicUsize::new(0),
            }
        }
        fn entry(&self, app: &str) -> Option<Value> {
            self.all.lock().unwrap().get(app).cloned()
        }
        fn writes(&self) -> usize {
            self.writes.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl BridgeStore for Entries {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.entry(app_id)?.get("bridge").cloned()
        }
        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            let mut all = self.all.lock().unwrap();
            let Some(Value::Object(entry)) = all.get_mut(app_id) else {
                return Ok(false);
            };
            match record {
                Some(record) => entry.insert("bridge".to_string(), record),
                None => entry.remove("bridge"),
            };
            self.writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(true)
        }
    }

    fn target(workingdir: Option<&str>) -> LaunchTarget {
        LaunchTarget {
            executable: "a\\b.exe".to_string(),
            installdir: "G".to_string(),
            workingdir: workingdir.map(str::to_string),
            arguments: None,
        }
    }

    #[test]
    fn set_launch_target_changes_the_launch_target_and_nothing_else() {
        let store = Entries::with(
            "70",
            json!({
                "mac_arch": "64",
                "bridge": { "steamApi": "x64", "launchTarget": { "executable": "old.exe", "installdir": "O" } }
            }),
        );
        assert_eq!(
            set_launch_target(&store, "70", &target(Some("w"))),
            Ok(true)
        );
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": {
                    "steamApi": "x64",
                    "launchTarget": { "executable": "a\\b.exe", "installdir": "G", "workingdir": "w" }
                }
            }))
        );
    }

    #[test]
    fn a_changed_argument_string_is_written_and_read_back() {
        let store = Entries::with("70", json!({}));
        let mut portal = target(None);
        for arguments in [Some("-game portal"), Some("-game hl2"), None] {
            portal.arguments = arguments.map(str::to_string);
            assert_eq!(set_launch_target(&store, "70", &portal), Ok(true));
            let read = read_bridge_verdict(&store, "70").expect("a record");
            assert_eq!(read.launch_target.as_ref(), Some(&portal));
        }
        assert_eq!(store.writes(), 3);
        assert_eq!(set_launch_target(&store, "70", &portal), Ok(true));
        assert_eq!(store.writes(), 3);
    }

    #[test]
    fn set_launch_target_on_an_entry_without_a_bridge_record_creates_only_the_target() {
        let store = Entries::with("70", json!({ "mac_arch": "64" }));
        assert_eq!(set_launch_target(&store, "70", &target(None)), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": { "launchTarget": { "executable": "a\\b.exe", "installdir": "G" } }
            }))
        );
    }

    #[test]
    fn set_launch_target_for_an_app_with_no_entry_writes_nothing_and_answers_false() {
        let store = Entries::with("70", json!({}));
        assert_eq!(set_launch_target(&store, "71", &target(None)), Ok(false));
        assert_eq!(store.entry("71"), None);
    }

    #[test]
    fn set_launch_target_refuses_a_non_numeric_id_and_an_empty_or_oversized_member() {
        let store = Entries::with("70", json!({}));
        assert_eq!(set_launch_target(&store, "7x", &target(None)), Ok(false));
        let mut bad = target(None);
        bad.executable = String::new();
        assert_eq!(set_launch_target(&store, "70", &bad), Ok(false));
        let mut long = target(None);
        long.installdir = "x".repeat(513);
        assert_eq!(set_launch_target(&store, "70", &long), Ok(false));
        assert_eq!(store.entry("70"), Some(json!({})));
    }

    fn clean_scan() -> Value {
        json!({
            "status": "clean", "arch": "x86", "missingSymbols": [], "interfaceVersions": {},
            "stubbedInterfaces": [], "shimExportSetVersion": "3", "scannedAt": "2026-11-29T12:00:00.000Z"
        })
    }

    #[test]
    fn write_scan_verdict_replaces_the_scan_and_keeps_every_other_key() {
        let store = Entries::with(
            "70",
            json!({ "mac_arch": "64", "bridge": { "steamApi": "x86", "userRoute": "bottle" } }),
        );
        assert_eq!(write_scan_verdict(&store, "70", &clean_scan()), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": { "steamApi": "x86", "userRoute": "bottle", "scan": clean_scan() }
            }))
        );
        assert_eq!(store.writes(), 1);
        // The same scan again changes nothing: no write.
        assert_eq!(write_scan_verdict(&store, "70", &clean_scan()), Ok(true));
        assert_eq!(store.writes(), 1);
    }

    #[test]
    fn write_scan_verdict_refuses_a_non_numeric_id_and_answers_false_for_no_entry() {
        let store = Entries::with("70", json!({}));
        assert_eq!(write_scan_verdict(&store, "7x", &clean_scan()), Ok(false));
        assert_eq!(write_scan_verdict(&store, "", &clean_scan()), Ok(false));
        assert_eq!(write_scan_verdict(&store, "71", &clean_scan()), Ok(false));
        assert_eq!(store.entry("71"), None);
        assert_eq!(store.entry("70"), Some(json!({})));
        assert_eq!(store.writes(), 0);
    }

    /// A store that pauses between a writer's read and its replace, so an unserialised read-modify-write
    /// would lose one of two overlapping writes (IN-01).
    struct SlowRead(Entries);

    impl BridgeStore for SlowRead {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            let record = self.0.bridge_record(app_id);
            std::thread::sleep(std::time::Duration::from_millis(40));
            record
        }
        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            self.0.replace_bridge_record(app_id, record)
        }
    }

    #[test]
    fn overlapping_bridge_writers_on_one_app_keep_both_members() {
        let store = SlowRead(Entries::with("70", json!({ "bridge": {} })));
        std::thread::scope(|scope| {
            scope.spawn(|| set_steam_api_prescreen(&store, "70", SteamApi::X64).unwrap());
            scope.spawn(|| set_user_route(&store, "70", Some(UserRoute::Bridge)).unwrap());
            scope.spawn(|| set_launch_target(&store, "70", &target(None)).unwrap());
        });
        let bridge = store.0.bridge_record("70").unwrap();
        assert_eq!(bridge["steamApi"], json!("x64"), "{bridge}");
        assert_eq!(bridge["userRoute"], json!("bridge"), "{bridge}");
        assert_eq!(
            bridge["launchTarget"]["executable"],
            json!("a\\b.exe"),
            "{bridge}"
        );
    }

    /// Every typed writer, through one signature, so a refusal is held to all four at once.
    type TypedWriter = fn(&Entries, &str) -> Result<bool, String>;

    fn typed_writers() -> Vec<(&'static str, TypedWriter)> {
        vec![
            ("prescreen", |s, id| {
                set_steam_api_prescreen(s, id, SteamApi::X64)
            }),
            ("user route", |s, id| {
                set_user_route(s, id, Some(UserRoute::Bridge))
            }),
            ("drm", |s, id| {
                write_drm_verdict(s, id, Some(VerdictDrm::Ceg))
            }),
            ("mode", |s, id| write_mode_verdict(s, id, BridgeMode::Tcp)),
        ]
    }

    #[test]
    fn the_typed_writers_refuse_a_non_numeric_id_and_never_create_an_entry() {
        for (name, write) in typed_writers() {
            let store = Entries::with("70", json!({ "mac_arch": "64" }));
            assert_eq!(write(&store, "7x"), Ok(false), "{name}");
            assert_eq!(write(&store, ""), Ok(false), "{name}");
            assert_eq!(write(&store, "71"), Ok(false), "{name}: no entry");
            assert_eq!(store.entry("71"), None, "{name}");
            assert_eq!(
                store.entry("70"),
                Some(json!({ "mac_arch": "64" })),
                "{name}"
            );
            assert_eq!(store.writes(), 0, "{name}");
        }
    }

    #[test]
    fn the_typed_writers_write_their_member_and_keep_every_other_key() {
        for (name, write) in typed_writers() {
            let store = Entries::with(
                "70",
                json!({ "mac_arch": "64", "bridge": { "steamApi": "x86", "userRoute": "bottle" } }),
            );
            assert_eq!(write(&store, "70"), Ok(true), "{name}");
            let entry = store.entry("70").expect("the entry stays");
            assert_eq!(entry["mac_arch"], json!("64"), "{name}");
            assert_eq!(store.writes(), 1, "{name}");
            // The same write again changes nothing: no write.
            assert_eq!(write(&store, "70"), Ok(true), "{name}");
            assert_eq!(store.writes(), 1, "{name}");
        }
        let store = Entries::with("70", json!({ "bridge": { "steamApi": "x86" } }));
        assert_eq!(
            write_mode_verdict(&store, "70", BridgeMode::SteamclientLayer),
            Ok(true)
        );
        assert_eq!(
            store.entry("70"),
            Some(json!({ "bridge": { "steamApi": "x86", "mode": "steamclient-layer" } }))
        );
    }

    #[test]
    fn set_user_route_and_write_drm_verdict_remove_the_member_and_removal_of_nothing_writes_nothing(
    ) {
        let store = Entries::with(
            "70",
            json!({ "bridge": { "steamApi": "x64", "userRoute": "bridge", "drm": "ceg" } }),
        );
        assert_eq!(set_user_route(&store, "70", None), Ok(true));
        assert_eq!(write_drm_verdict(&store, "70", None), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({ "bridge": { "steamApi": "x64" } }))
        );
        assert_eq!(store.writes(), 2);
        // Nothing left to remove: no write, the record stays.
        assert_eq!(set_user_route(&store, "70", None), Ok(true));
        assert_eq!(write_drm_verdict(&store, "70", None), Ok(true));
        assert_eq!(store.writes(), 2);
        // No bridge record at all: nothing to remove, nothing written.
        let bare = Entries::with("70", json!({ "mac_arch": "64" }));
        assert_eq!(write_drm_verdict(&bare, "70", None), Ok(false));
        assert_eq!(set_user_route(&bare, "70", None), Ok(false));
        assert_eq!(bare.entry("70"), Some(json!({ "mac_arch": "64" })));
        assert_eq!(bare.writes(), 0);
    }

    #[test]
    fn set_save_rules_writes_both_members_once_and_only_in_the_bridge_record() {
        let store = Entries::with(
            "400",
            json!({ "mac_arch": "64", "bridge": { "steamApi": "x86" } }),
        );
        let rules = SaveRules {
            folders: Vec::new(),
            unsynced: true,
        };
        assert_eq!(set_save_rules(&store, "400", &rules), Ok(true));
        assert_eq!(set_save_rules(&store, "400", &rules), Ok(true));
        assert_eq!(store.writes(), 1);
        assert_eq!(
            store.entry("400"),
            Some(json!({
                "mac_arch": "64",
                "bridge": { "steamApi": "x86", "autoCloud": true, "saveFolders": [] }
            }))
        );
        let read = read_bridge_verdict(&store, "400").expect("a record");
        assert_eq!(
            (read.auto_cloud, read.save_folders),
            (Some(true), Some(vec![]))
        );
        assert_eq!(set_save_rules(&store, "401", &rules), Ok(false));
    }

    #[test]
    fn set_identity_fallback_writes_the_flag_once_and_only_in_the_bridge_record() {
        let store = Entries::with(
            "70",
            json!({ "mac_arch": "64", "bridge": { "steamApi": "x86" } }),
        );
        assert_eq!(set_identity_fallback(&store, "70", true), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": { "steamApi": "x86", "identityFallback": true }
            }))
        );
        assert_eq!(store.writes(), 1);
        // The same value again changes nothing: no write.
        assert_eq!(set_identity_fallback(&store, "70", true), Ok(true));
        assert_eq!(store.writes(), 1);
        // `false` is a stored value, not a removal.
        assert_eq!(set_identity_fallback(&store, "70", false), Ok(true));
        assert_eq!(
            store
                .entry("70")
                .map(|e| e["bridge"]["identityFallback"].clone()),
            Some(json!(false))
        );
        assert_eq!(store.writes(), 2);
        // A non-numeric id and an app with no entry write nothing.
        assert_eq!(set_identity_fallback(&store, "7x", true), Ok(false));
        assert_eq!(set_identity_fallback(&store, "71", true), Ok(false));
        assert_eq!(store.entry("71"), None);
        assert_eq!(store.writes(), 2);
    }

    #[test]
    fn set_notice_acknowledged_and_mark_limited_notice_shown_write_once_and_refuse_nothing_else() {
        let store = Entries::with(
            "70",
            json!({ "mac_arch": "64", "bridge": { "userRoute": "bridge" } }),
        );
        assert_eq!(
            set_notice_acknowledged(&store, "70", "coverage-miss"),
            Ok(true)
        );
        assert_eq!(mark_limited_notice_shown(&store, "70"), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": {
                    "userRoute": "bridge",
                    "noticeAcknowledgedFor": "coverage-miss",
                    "limitedNoticeShown": true
                }
            }))
        );
        assert_eq!(store.writes(), 2);
        // The same value again changes nothing: no write.
        assert_eq!(
            set_notice_acknowledged(&store, "70", "coverage-miss"),
            Ok(true)
        );
        assert_eq!(mark_limited_notice_shown(&store, "70"), Ok(true));
        assert_eq!(store.writes(), 2);
        // A different reason is a write.
        assert_eq!(set_notice_acknowledged(&store, "70", "drm"), Ok(true));
        assert_eq!(store.writes(), 3);
        // A non-numeric id and an app with no entry write nothing.
        assert_eq!(set_notice_acknowledged(&store, "7x", "drm"), Ok(false));
        assert_eq!(mark_limited_notice_shown(&store, "7x"), Ok(false));
        assert_eq!(set_notice_acknowledged(&store, "71", "drm"), Ok(false));
        assert_eq!(mark_limited_notice_shown(&store, "71"), Ok(false));
        assert_eq!(store.entry("71"), None);
        assert_eq!(store.writes(), 3);
    }

    #[test]
    fn clear_scan_verdict_drops_the_scan_and_retains_the_pool_and_fingerprints_at_the_top() {
        let scan = |pool: Value, prints: Value| {
            let mut scan = clean_scan();
            scan["interfaceVersions"] = pool;
            scan["originalFingerprints"] = prints;
            scan
        };
        let prints = json!({ "a/steam_api64.dll": { "size": 1, "sha1": "aa" } });
        let store = Entries::with(
            "70",
            json!({
                "mac_arch": "64",
                "bridge": {
                    "userRoute": "bridge",
                    "scan": scan(json!({ "SteamUser": "SteamUser023" }), prints.clone())
                }
            }),
        );
        assert_eq!(clear_scan_verdict(&store, "70"), Ok(true));
        assert_eq!(
            store.entry("70"),
            Some(json!({
                "mac_arch": "64",
                "bridge": {
                    "userRoute": "bridge",
                    "interfaceVersions": { "SteamUser": "SteamUser023" },
                    "originalFingerprints": prints
                }
            }))
        );
        assert_eq!(store.writes(), 1);
        // Nothing left to clear: no write.
        assert_eq!(clear_scan_verdict(&store, "70"), Ok(true));
        assert_eq!(store.writes(), 1);

        // An empty pool and an absent map leave the previously retained members in place.
        let again = Entries::with(
            "70",
            json!({ "bridge": {
                "interfaceVersions": { "SteamUser": "SteamUser023" },
                "originalFingerprints": prints,
                "scan": scan(json!({}), json!({}))
            } }),
        );
        assert_eq!(clear_scan_verdict(&again, "70"), Ok(true));
        assert_eq!(
            again.entry("70"),
            Some(json!({ "bridge": {
                "interfaceVersions": { "SteamUser": "SteamUser023" },
                "originalFingerprints": prints
            } }))
        );

        // A scan with neither member just goes.
        let bare = Entries::with(
            "70",
            json!({ "bridge": { "steamApi": "x64", "scan": clean_scan() } }),
        );
        assert_eq!(clear_scan_verdict(&bare, "70"), Ok(true));
        assert_eq!(
            bare.entry("70"),
            Some(json!({ "bridge": { "steamApi": "x64" } }))
        );
    }

    #[test]
    fn clear_scan_verdict_writes_nothing_for_a_bad_id_no_entry_or_no_bridge_record() {
        let store = Entries::with("70", json!({ "mac_arch": "64" }));
        assert_eq!(clear_scan_verdict(&store, "7x"), Ok(false));
        assert_eq!(clear_scan_verdict(&store, "71"), Ok(false));
        assert_eq!(clear_scan_verdict(&store, "70"), Ok(false));
        assert_eq!(store.entry("70"), Some(json!({ "mac_arch": "64" })));
        assert_eq!(store.entry("71"), None);
        assert_eq!(store.writes(), 0);
    }

    #[test]
    fn write_scan_verdict_refuses_a_scan_the_reader_would_refuse() {
        let store = Entries::with("70", json!({ "bridge": { "steamApi": "x86" } }));
        let mut bad = clean_scan();
        bad["status"] = json!("maybe");
        assert_eq!(write_scan_verdict(&store, "70", &bad), Ok(false));
        assert_eq!(write_scan_verdict(&store, "70", &json!("scan")), Ok(false));
        assert_eq!(
            store.entry("70"),
            Some(json!({ "bridge": { "steamApi": "x86" } }))
        );
        assert_eq!(store.writes(), 0);
    }
}
