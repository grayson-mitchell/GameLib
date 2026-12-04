//! The route verdict: bridge, bottle or native, and the answers the install, uninstall and launch routes
//! give before their terminal (90.2-15, STM-02).
//!
//! What moved here: `gameEligibility.ts` (bottle eligibility, the forced-Windows gate, `isNative`, the
//! bridge-route input and the stale-verdict clear), `bridge/bridgeRoute.ts` (`resolveBridgeRoute`, the
//! first-match-wins row table), `bridgeRouteVerdict.ts` (`getBridgeRouteVerdict`, fail-closed on a bad
//! appId), the `.bridge` verdict shape of `bridge/bridgeVerdict.ts`, the bundled allowlist of
//! `bridge/allowlist.ts`, and the branch `installRouteShell.ts`, `uninstallRouteShell.ts` and
//! `gameLaunch.ts` `launch()` each take before their terminal.
//!
//! Nothing here emits a frame or runs a terminal: each route answers what the TS branch decided, and the
//! caller (the install, uninstall and Play ops) sends the frame and runs the terminal. The only writes are
//! the stale-verdict clear and the prescreen's `steamApi`, both through [`LaunchStore`]'s `.bridge` record,
//! exactly where the TS wrote them.
//!
//! [`LaunchStore`]: crate::ports::LaunchStore

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gamelib_steaminstall::bridge_facts::{
    bottle_steam_root, find_bridge_install_bottle, is_bridge_bottle_ready,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::direct::{KnownFixDrm, SteamBottle, DEFAULT_STEAM_BOTTLE};
use crate::enrich::Enricher;
use crate::ports::LaunchCtx;
use crate::shim_tables;

// ---------------------------------------------------------------------------------------------
// The host facts the route reads that no port carries
// ---------------------------------------------------------------------------------------------

/// The Phase 17 Steam bottle (`GameLibSteam`) as `steamBottle` answered it in the TS.
pub trait SteamBottleFacts: Send + Sync + 'static {
    /// `isBottleReady`: the bottle was created and holds the bottled `steam.exe`.
    fn is_ready(&self, ctx: &LaunchCtx) -> bool;
    /// `isCrossoverInstalled`: a CrossOver install can be located.
    fn crossover_installed(&self, ctx: &LaunchCtx) -> bool;
    /// `steamWineBinHints`: the persisted `wineVersion.bin` of the Steam bottle row, when one is set.
    fn wine_bin_hints(&self) -> Vec<String>;
    /// The Steam bottle row's raw `wineVersion` (`get_nodefault`), `None` when unset.
    fn wine_version(&self) -> Option<Value>;
}

/// The bottle process monitors (`steamLaunchRuntime.monitors.getBottleProcessMonitorPhase`): the phase of
/// a live monitor for the appId (`starting` or `running`), `None` when none is live.
pub trait BottleMonitors: Send + Sync + 'static {
    fn phase(&self, app_id: &str) -> Option<String>;
}

/// Releases an authenticated-session lease.
pub type LeaseRelease = Box<dyn FnOnce() + Send>;

/// `steamUser.acquireAuthenticated({ reason, appName })`: an authenticated Steam session lease, or the
/// refusal reason (`signed-out`, ...) when none can be had.
pub trait AuthLease: Send + Sync + 'static {
    fn acquire(&self, reason: &str, app_id: &str) -> Result<LeaseRelease, String>;
}

/// The facts the route reads beside [`LaunchCtx`]. Build one per boot.
pub struct RouteHost {
    /// The known-fix catalogue's `drm` (the CEG row).
    pub known_fix_drm: Arc<dyn KnownFixDrm>,
    /// The stored Steam bottle name.
    pub steam_bottle: Arc<dyn SteamBottle>,
    /// The Steam bottle's readiness and CrossOver.
    pub bottle: Arc<dyn SteamBottleFacts>,
    /// The bottle process monitors (the launch single-flight).
    pub monitors: Arc<dyn BottleMonitors>,
    /// The prescreen's authenticated lease.
    pub lease: Arc<dyn AuthLease>,
    /// `builtBridgeShim64Path`: the built 64-bit shim, present or not.
    pub shim64_path: PathBuf,
}

/// [`SteamBottleFacts`] over the Steam bottle config row the shell hands in (read on every call) and the
/// fake-free file checks: ready is `cxbottle.conf` plus the bottled `steam.exe` (`isBottleProvisioned &&
/// existsSync(getBottleSteamExePath)`), and CrossOver is the engine's `engine_cx_resolve_bin_dir` lookup
/// with the persisted wine binary as its hint (a failed lookup is "not installed", as the TS folded it).
/// The TS readiness check's self-heal of the stored `provisioned` flag is not done here; that flag stays
/// with the bottle TS.
pub struct ConfigSteamBottleFacts {
    read: Box<dyn Fn() -> Option<Value> + Send + Sync>,
}

impl ConfigSteamBottleFacts {
    pub fn new(read: Box<dyn Fn() -> Option<Value> + Send + Sync>) -> ConfigSteamBottleFacts {
        ConfigSteamBottleFacts { read }
    }

    fn row_str(&self, key: &str) -> Option<String> {
        (self.read)().and_then(|row| row.get(key)?.as_str().map(str::to_string))
    }
}

impl SteamBottleFacts for ConfigSteamBottleFacts {
    fn is_ready(&self, ctx: &LaunchCtx) -> bool {
        let name = self
            .row_str("wineCrossoverBottle")
            .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string());
        let home = ctx.paths.home.as_path();
        is_bridge_bottle_ready(home, &name)
            && bottle_steam_root(home, &name).join("steam.exe").exists()
    }

    fn crossover_installed(&self, ctx: &LaunchCtx) -> bool {
        let args = json!({ "hintWineBins": self.wine_bin_hints() });
        matches!(
            ctx.engine.op("engine_cx_resolve_bin_dir", args),
            Ok(Value::String(dir)) if !dir.is_empty()
        )
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        self.wine_version()
            .and_then(|v| v.get("bin")?.as_str().map(str::to_string))
            .filter(|bin| !bin.is_empty())
            .into_iter()
            .collect()
    }

    fn wine_version(&self) -> Option<Value> {
        (self.read)()
            .and_then(|row| row.get("wineVersion").cloned())
            .filter(|v| !v.is_null())
    }
}

// ---------------------------------------------------------------------------------------------
// Small reads
// ---------------------------------------------------------------------------------------------

/// `NUMERIC_APP_ID` (`/^\d+$/`): any run of ASCII digits, so an appId outside u32 passes.
pub fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

fn is_mac(ctx: &LaunchCtx) -> bool {
    ctx.platform == "darwin"
}

fn is_true(entry: &Value, key: &str) -> bool {
    entry.get(key) == Some(&Value::Bool(true))
}

/// JavaScript truthiness of one JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The `steam_metadata` entry of `app_id`.
fn metadata(ctx: &LaunchCtx, app_id: &str) -> Option<Value> {
    ctx.owner.metadata(app_id)
}

// ---------------------------------------------------------------------------------------------
// Eligibility (`gameEligibility.ts`)
// ---------------------------------------------------------------------------------------------

/// `isBottleEligibleFromPlatforms`: on macOS, a confirmed 32-bit Mac build (`mac_arch === '32'`) or
/// captured platforms with no Mac build (`platformsCaptured === true && is_mac_native === false`).
/// Strict equality: a missing or other-typed field never re-routes.
pub fn is_bottle_eligible_from_platforms(is_mac: bool, entry: Option<&Value>) -> bool {
    if !is_mac {
        return false;
    }
    let Some(entry) = entry else {
        return false;
    };
    entry.get("mac_arch").and_then(Value::as_str) == Some("32")
        || (is_true(entry, "platformsCaptured")
            && entry.get("is_mac_native") == Some(&Value::Bool(false)))
}

/// `isForcedWindowsViaBottle`: on macOS, a forced-Windows install committed this copy to the Steam bottle
/// (`forcedWindowsViaBottle === true`).
pub fn is_forced_windows_via_bottle(is_mac: bool, entry: Option<&Value>) -> bool {
    is_mac && entry.is_some_and(|e| is_true(e, "forcedWindowsViaBottle"))
}

/// `isBottleEligible`: eligible from its platforms, or forced Windows via the bottle.
pub fn is_bottle_eligible(is_mac: bool, entry: Option<&Value>) -> bool {
    is_bottle_eligible_from_platforms(is_mac, entry) || is_forced_windows_via_bottle(is_mac, entry)
}

/// `SteamGame.isNative()`: `!isBottleEligible`. Any host but macOS, and a game with no entry, is native.
/// The one copy of this rule (the shell's opt-in DLC read calls it too).
pub fn is_native(is_mac: bool, entry: Option<&Value>) -> bool {
    !is_bottle_eligible(is_mac, entry)
}

/// [`is_bottle_eligible`] over the ctx's platform and the owner's entry, read now (no capture).
pub fn bottle_eligible_now(ctx: &LaunchCtx, app_id: &str) -> bool {
    is_bottle_eligible(is_mac(ctx), metadata(ctx, app_id).as_ref())
}

/// `checkBottleEligibility`: the platforms captured first, then [`is_bottle_eligible`].
pub fn check_bottle_eligibility(ctx: &LaunchCtx, enricher: &Enricher, app_id: &str) -> bool {
    enricher.ensure_platforms_captured(ctx, app_id);
    bottle_eligible_now(ctx, app_id)
}

// ---------------------------------------------------------------------------------------------
// The `.bridge` verdict (`bridge/bridgeVerdict.ts`)
// ---------------------------------------------------------------------------------------------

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
/// set, an explicit `null` where zod takes `optional()`, a `launchTarget` string outside 1..=512 UTF-16
/// units or a Mono count that is not a non-negative integer refuses the whole record, which then reads as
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

fn utf16_len_ok(s: &str) -> bool {
    (1..=512).contains(&s.encode_utf16().count())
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
        if !utf16_len_ok(&target.executable)
            || !utf16_len_ok(&target.installdir)
            || target
                .workingdir
                .as_deref()
                .is_some_and(|w| !utf16_len_ok(w))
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

/// `readBridgeVerdict`: `None` for a non-numeric appId, no entry, a falsy `.bridge`, or a record that
/// fails the shape (logged: it reads as never scanned).
pub fn read_bridge_verdict(ctx: &LaunchCtx, app_id: &str) -> Option<BridgeVerdict> {
    if !numeric_app_id(app_id) {
        return None;
    }
    let raw = ctx.store.bridge_record(app_id).filter(truthy)?;
    let parsed = parse_bridge_verdict(&raw);
    if parsed.is_none() {
        log::warn!(
            "bridgeVerdict: appId {app_id} -- stored bridge verdict failed shape validation, treating as never-scanned"
        );
    }
    parsed
}

// ---------------------------------------------------------------------------------------------
// The allowlist (`bridge/allowlist.ts`)
// ---------------------------------------------------------------------------------------------

/// The bundled bridge allowlist, the same file the TypeScript `bridgeAllowlist` imports
/// (`src/backend/storeManagers/steam/bridge/bridge-allowlist.json`, compiled in as the
/// gamelib-steamsvc `refresh_inputs.rs` precedent does).
const ALLOWLIST_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src/backend/storeManagers/steam/bridge/bridge-allowlist.json"
));

/// A known-bad reason (`SteamBridgeKnownBadReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KnownBadReason {
    DrmWrapped,
    Win64Only,
    P2pRequired,
    DoesNotRun,
}

#[derive(Deserialize)]
struct AllowlistEntry {
    #[serde(rename = "appId")]
    app_id: String,
}

#[derive(Deserialize)]
struct KnownBadEntry {
    #[serde(rename = "appId")]
    app_id: String,
    reason: KnownBadReason,
}

#[derive(Deserialize)]
struct AllowlistFile {
    version: u64,
    seed: Vec<AllowlistEntry>,
    #[serde(rename = "knownBad")]
    known_bad: Vec<KnownBadEntry>,
}

struct Allowlist {
    seed: Vec<String>,
    known_bad: Vec<(String, KnownBadReason)>,
}

/// The parsed allowlist. The TS refuses to load a malformed file (`bridgeAllowlistSchema.parse` at module
/// load); a file that does not parse here is logged and reads as empty, so no app is a seed or known-bad.
fn allowlist() -> &'static Allowlist {
    static LIST: OnceLock<Allowlist> = OnceLock::new();
    LIST.get_or_init(
        || match serde_json::from_str::<AllowlistFile>(ALLOWLIST_JSON) {
            Ok(file) if file.version == 2 => Allowlist {
                seed: file.seed.into_iter().map(|e| e.app_id).collect(),
                known_bad: file
                    .known_bad
                    .into_iter()
                    .map(|e| (e.app_id, e.reason))
                    .collect(),
            },
            _ => {
                log::warn!(
                    "bridge allowlist: the bundled file did not parse; no seed or known-bad ids"
                );
                Allowlist {
                    seed: Vec::new(),
                    known_bad: Vec::new(),
                }
            }
        },
    )
}

/// `bridgeAllowlist.has(appId)`: a seed id.
pub fn allowlist_is_seed(app_id: &str) -> bool {
    allowlist().seed.iter().any(|id| id == app_id)
}

/// `bridgeAllowlist.knownBadReason(appId)`.
pub fn allowlist_known_bad_reason(app_id: &str) -> Option<KnownBadReason> {
    allowlist()
        .known_bad
        .iter()
        .find(|(id, _)| id == app_id)
        .map(|(_, reason)| *reason)
}

// ---------------------------------------------------------------------------------------------
// The scan-miss coverage (`bridge/shimCoverage.ts` `isScanVerdictNowCovered`)
// ---------------------------------------------------------------------------------------------

/// `isScanVerdictNowCovered`: every missing entry is in the SCANNED arch's export set or its served
/// interface versions (arch-scoped, CR-01: an x86 miss of an x64-only symbol is never covered).
pub fn is_scan_verdict_now_covered(arch: ScanArch, missing: &[String]) -> bool {
    let (exports, served) = match arch {
        ScanArch::X86 => (shim_tables::SHIM86_EXPORTS, shim_tables::SHIM86_SERVED),
        ScanArch::X64 => (shim_tables::SHIM64_EXPORTS, shim_tables::SHIM64_SERVED),
    };
    missing.iter().all(|entry| {
        exports.contains(&entry.as_str()) || served.iter().any(|(version, _, _)| version == entry)
    })
}

// ---------------------------------------------------------------------------------------------
// The route verdict (`bridge/bridgeRoute.ts`)
// ---------------------------------------------------------------------------------------------

/// Where a new install of the title goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    Bridge,
    Bottle,
    NotEligible,
}

/// Why (`SteamBridgeRouteReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RouteReason {
    FailedThisSession,
    UserForcedBottle,
    KnownBad,
    Win64NoShim,
    UserForcedBridge,
    ScanMiss,
    Seed,
    NoSteamApi,
    ScanClean,
    PendingScan,
}

impl RouteReason {
    pub fn as_str(self) -> &'static str {
        match self {
            RouteReason::FailedThisSession => "failed-this-session",
            RouteReason::UserForcedBottle => "user-forced-bottle",
            RouteReason::KnownBad => "known-bad",
            RouteReason::Win64NoShim => "win64-no-shim",
            RouteReason::UserForcedBridge => "user-forced-bridge",
            RouteReason::ScanMiss => "scan-miss",
            RouteReason::Seed => "seed",
            RouteReason::NoSteamApi => "no-steam-api",
            RouteReason::ScanClean => "scan-clean",
            RouteReason::PendingScan => "pending-scan",
        }
    }
}

/// Where this install's bits already live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstalledIn {
    Bridge,
    Bottle,
}

/// `SteamBridgeRouteVerdict`, serialised as the TS answered it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteVerdict {
    pub route: Route,
    pub reason: Option<RouteReason>,
    pub known_bad_reason: Option<KnownBadReason>,
    pub missing_symbols: Vec<String>,
    pub notice_required: bool,
    pub stubbed_interfaces: Vec<String>,
    pub identity_fallback: bool,
    pub user_route: Option<UserRoute>,
    pub installed_in: Option<InstalledIn>,
}

impl RouteVerdict {
    /// The fail-closed answer to a bad appId.
    pub fn rejected() -> RouteVerdict {
        RouteVerdict {
            route: Route::NotEligible,
            reason: None,
            known_bad_reason: None,
            missing_symbols: Vec::new(),
            notice_required: false,
            stubbed_interfaces: Vec::new(),
            identity_fallback: false,
            user_route: None,
            installed_in: None,
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// `BridgeRouteInput`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeRouteInput {
    pub platforms_bottle_eligible: bool,
    pub is_seed: bool,
    pub known_bad_reason: Option<KnownBadReason>,
    /// The known fix says `drm: 'ceg'`.
    pub known_fix_ceg: bool,
    pub verdict: Option<BridgeVerdict>,
    pub failed_this_session: bool,
    pub win64_shim_present: bool,
}

/// The reasons a user notice names (`NOTICE_REASONS`).
pub const NOTICE_REASONS: [RouteReason; 3] = [
    RouteReason::KnownBad,
    RouteReason::ScanMiss,
    RouteReason::Win64NoShim,
];

fn acknowledged(verdict: Option<&BridgeVerdict>, reason: RouteReason) -> bool {
    verdict
        .and_then(|v| v.notice_acknowledged_for.as_deref())
        .is_some_and(|ack| ack == reason.as_str())
}

/// `resolveBridgeRoute`: first match wins, in the TS row order (1 not eligible, 2 failed this session,
/// 3 user-forced bottle, 4 known-bad CEG, 5 win64 without the 64-bit shim, 6 user-forced bridge, 7 an
/// uncovered scan miss, 8 seed, 9 no steam_api, 10 a clean scan, 11 pending scan).
pub fn resolve_bridge_route(input: &BridgeRouteInput) -> RouteVerdict {
    let verdict = input.verdict.as_ref();
    let user_route = verdict.and_then(|v| v.user_route);
    let known_bad_reason =
        if verdict.and_then(|v| v.drm) == Some(VerdictDrm::Ceg) || input.known_fix_ceg {
            Some(KnownBadReason::DrmWrapped)
        } else {
            input.known_bad_reason
        };
    let shared = RouteVerdict {
        stubbed_interfaces: verdict
            .and_then(|v| v.scan.as_ref())
            .map(|s| s.stubbed_interfaces.clone())
            .unwrap_or_default(),
        identity_fallback: verdict.and_then(|v| v.identity_fallback).unwrap_or(false),
        user_route,
        ..RouteVerdict::rejected()
    };
    let to = |route: Route,
              reason: RouteReason,
              known_bad: Option<KnownBadReason>,
              missing: Vec<String>,
              notice: bool| RouteVerdict {
        route,
        reason: Some(reason),
        known_bad_reason: known_bad,
        missing_symbols: missing,
        notice_required: notice,
        ..shared.clone()
    };
    let bridge_known_bad_notice = known_bad_reason.is_some()
        && user_route != Some(UserRoute::Bridge)
        && !acknowledged(verdict, RouteReason::KnownBad);

    // 1.
    if !input.platforms_bottle_eligible {
        return shared;
    }
    // 2.
    if input.failed_this_session {
        return to(
            Route::Bottle,
            RouteReason::FailedThisSession,
            None,
            Vec::new(),
            false,
        );
    }
    // 3.
    if user_route == Some(UserRoute::Bottle) {
        return to(
            Route::Bottle,
            RouteReason::UserForcedBottle,
            None,
            Vec::new(),
            false,
        );
    }
    // 4.
    if known_bad_reason == Some(KnownBadReason::DrmWrapped) && user_route != Some(UserRoute::Bridge)
    {
        return to(
            Route::Bottle,
            RouteReason::KnownBad,
            known_bad_reason,
            Vec::new(),
            !acknowledged(verdict, RouteReason::KnownBad),
        );
    }
    let scan = verdict.and_then(|v| v.scan.as_ref());
    let scan_miss = scan.is_some_and(|s| {
        s.status == ScanStatus::Miss && !is_scan_verdict_now_covered(s.arch, &s.missing_symbols)
    });
    let missing = match scan {
        Some(s) if scan_miss => s.missing_symbols.clone(),
        _ => Vec::new(),
    };
    // 5.
    let is_x64 = verdict.and_then(|v| v.steam_api) == Some(SteamApi::X64)
        || scan.is_some_and(|s| s.arch == ScanArch::X64);
    if is_x64 && !input.win64_shim_present {
        return to(
            Route::Bottle,
            RouteReason::Win64NoShim,
            known_bad_reason,
            missing,
            !acknowledged(verdict, RouteReason::Win64NoShim),
        );
    }
    // 6.
    if user_route == Some(UserRoute::Bridge) {
        return to(
            Route::Bridge,
            RouteReason::UserForcedBridge,
            known_bad_reason,
            missing,
            bridge_known_bad_notice,
        );
    }
    // 7. A title the launch runs in steamclient-layer DRM mode (`resolveBridgeMode`: a SteamStub
    // wrapper, no CEG markers) owes no notice.
    if let Some(scan) = scan.filter(|_| scan_miss) {
        let drm_mode = scan.drm_wrapper == Some(DrmWrapper::Steamstub);
        return to(
            Route::Bridge,
            RouteReason::ScanMiss,
            known_bad_reason,
            missing,
            !drm_mode && !acknowledged(verdict, RouteReason::ScanMiss),
        );
    }
    // 8.
    if input.is_seed {
        return to(
            Route::Bridge,
            RouteReason::Seed,
            known_bad_reason,
            Vec::new(),
            bridge_known_bad_notice,
        );
    }
    // 9.
    if verdict.and_then(|v| v.steam_api) == Some(SteamApi::None) {
        return to(
            Route::Bridge,
            RouteReason::NoSteamApi,
            known_bad_reason,
            Vec::new(),
            bridge_known_bad_notice,
        );
    }
    // 10.
    if scan.is_some_and(|s| s.status == ScanStatus::Clean) {
        return to(
            Route::Bridge,
            RouteReason::ScanClean,
            known_bad_reason,
            Vec::new(),
            bridge_known_bad_notice,
        );
    }
    // 11.
    to(
        Route::Bridge,
        RouteReason::PendingScan,
        known_bad_reason,
        Vec::new(),
        bridge_known_bad_notice,
    )
}

/// `knownFixSaysCeg`: the known fix says `drm: 'ceg'`; a catalogue that cannot be read is false, logged.
fn known_fix_says_ceg(host: &RouteHost, app_id: &str) -> bool {
    match host.known_fix_drm.drm(app_id) {
        Ok(drm) => drm == Some(json!("ceg")),
        Err(reason) => {
            log::warn!(
                "Steam: could not read known fixes for appId {app_id} while checking drm: {reason}"
            );
            false
        }
    }
}

/// `assembleBridgeRouteInput`, over the state now (no capture).
pub fn assemble_route_input(
    ctx: &LaunchCtx,
    host: &RouteHost,
    app_id: &str,
    windows_build_chosen: bool,
) -> BridgeRouteInput {
    BridgeRouteInput {
        platforms_bottle_eligible: is_bottle_eligible_from_platforms(
            is_mac(ctx),
            metadata(ctx, app_id).as_ref(),
        ) || windows_build_chosen,
        is_seed: allowlist_is_seed(app_id),
        known_bad_reason: allowlist_known_bad_reason(app_id),
        known_fix_ceg: known_fix_says_ceg(host, app_id),
        verdict: read_bridge_verdict(ctx, app_id),
        failed_this_session: ctx.owner.bridge_failed(app_id),
        win64_shim_present: ctx.files.stat(&host.shim64_path).is_some(),
    }
}

/// `bridgeRoute`: the verdict over the state now (no capture).
pub fn bridge_route(
    ctx: &LaunchCtx,
    host: &RouteHost,
    app_id: &str,
    windows_build_chosen: bool,
) -> RouteVerdict {
    resolve_bridge_route(&assemble_route_input(
        ctx,
        host,
        app_id,
        windows_build_chosen,
    ))
}

/// `checkBridgeRoute`: the platforms captured first, then [`bridge_route`].
pub fn check_bridge_route(
    ctx: &LaunchCtx,
    host: &RouteHost,
    enricher: &Enricher,
    app_id: &str,
    windows_build_chosen: bool,
) -> RouteVerdict {
    enricher.ensure_platforms_captured(ctx, app_id);
    bridge_route(ctx, host, app_id, windows_build_chosen)
}

/// `getBridgeRouteVerdict(appId, windowsBuildChosen)`, the install dialog's read. `app_id` is the
/// untrusted renderer value: anything but a numeric string answers the fail-closed `not-eligible` verdict
/// and reads nothing. `windows_build_chosen` is `None` when the argument was absent; only a JSON `true`
/// counts as the explicit choice (on macOS, when the captured platforms have a Windows depot), and only
/// an absent one lets a forced-Windows copy that sits in a bridge bottle route by its location.
pub fn bridge_route_verdict(
    ctx: &LaunchCtx,
    host: &RouteHost,
    enricher: &Enricher,
    app_id: &Value,
    windows_build_chosen: Option<&Value>,
) -> RouteVerdict {
    let Some(app_id) = app_id.as_str().filter(|id| numeric_app_id(id)) else {
        log::warn!("getBridgeRouteVerdict: rejected non-string or non-numeric appId (D-51-09)");
        return RouteVerdict::rejected();
    };
    let home = ctx.paths.home.as_path();
    let mut explicit_choice = false;
    if windows_build_chosen == Some(&Value::Bool(true)) && is_mac(ctx) {
        enricher.ensure_platforms_captured(ctx, app_id);
        explicit_choice = metadata(ctx, app_id).is_some_and(|e| is_true(&e, "is_windows_native"));
    }
    let location_choice = windows_build_chosen.is_none()
        && is_forced_windows_via_bottle(is_mac(ctx), metadata(ctx, app_id).as_ref())
        && find_bridge_install_bottle(home, app_id).is_some();
    let mut verdict = check_bridge_route(
        ctx,
        host,
        enricher,
        app_id,
        explicit_choice || location_choice,
    );
    verdict.installed_in = if find_bridge_install_bottle(home, app_id).is_some() {
        Some(InstalledIn::Bridge)
    } else if ctx
        .owner
        .entry(app_id)
        .is_some_and(|e| is_true(&e, "is_installed"))
        && check_bottle_eligibility(ctx, enricher, app_id)
    {
        Some(InstalledIn::Bottle)
    } else {
        None
    };
    verdict
}
