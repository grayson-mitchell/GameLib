//! The `.bridge` verdict record (`steam_metadata.<appId>.bridge`): its shape, and the zod rules serde does
//! not apply (`bridge/bridgeVerdict.ts`, `bridgeVerdictSchema`).
//!
//! Moved here byte for byte from `gamelib-steamlaunch`'s `route.rs` in 95-01 (research assumption A1: the
//! schema has no dependency on the launch crate, so it can sit below it). `gamelib-steamlaunch` imports
//! these names from this module; there is no re-export, so every user names the new path.
//!
//! One record, one schema. Nothing in Phase 95 adds a second bridge record or verdict source.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ports::BridgeStore;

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

const VERDICT_OPTIONALS: [&str; 11] = [
    "scan",
    "steamApi",
    "userRoute",
    "noticeAcknowledgedFor",
    "limitedNoticeShown",
    "identityFallback",
    "launchTarget",
    "drm",
    "mode",
    "interfaceVersions",
    "originalFingerprints",
];

const SCAN_OPTIONALS: [&str; 3] = ["drmWrapper", "managedScan", "originalFingerprints"];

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
fn zod_len_ok(s: &str) -> bool {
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
        if target.get("workingdir") == Some(&Value::Null) {
            return false;
        }
    }
    if let Some(target) = &verdict.launch_target {
        if !zod_len_ok(&target.executable)
            || !zod_len_ok(&target.installdir)
            || target.workingdir.as_deref().is_some_and(|w| !zod_len_ok(w))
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
    {
        log::warn!(
            "bridgeVerdict: setBridgeLaunchTarget rejected an empty or oversized launch target for appId {app_id}"
        );
        return Ok(false);
    }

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
    record.insert("launchTarget".to_string(), Value::Object(launch_target));
    store.replace_bridge_record(app_id, Some(Value::Object(record)))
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
                "originalFingerprints": { "a.dll": { "size": 1.0, "sha1": "ab" } }
            },
            "steamApi": "both",
            "userRoute": "bridge",
            "noticeAcknowledgedFor": "x",
            "limitedNoticeShown": true,
            "identityFallback": false,
            "launchTarget": { "executable": "a\\b.exe", "installdir": "G", "workingdir": "w" },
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
}
