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

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gamelib_steambridge::coverage::{is_scan_verdict_now_covered, uncovered};
use gamelib_steambridge::verdict::{
    parse_bridge_verdict, BridgeMode, BridgeVerdict, DrmWrapper, ScanArch, ScanStatus, SteamApi,
    UserRoute, VerdictDrm,
};
use gamelib_steaminstall::bridge_facts::{
    bottle_steam_root, bottle_steamapps_dir, bridge_bottle_name_for, find_bridge_install_bottle,
    is_bridge_bottle_ready, sanitize_bottle_name,
};
use gamelib_steaminstall::location::{normalize_lexical, steam_libraries};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::direct::{KnownFixDrm, SteamBottle, DEFAULT_STEAM_BOTTLE};
use crate::enrich::{depot_signal_captured, Enricher};
use crate::ports::LaunchCtx;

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
/// Readiness is read from disk here; nothing reads or writes a stored `provisioned` flag (the bottle TS this
/// sentence once named was deleted in 98.5-09).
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
/// Anything that must fit Steam's appId type uses [`u32_app_id`].
pub fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The longest appId: ten digits (a u32).
const APP_ID_MAX_DIGITS: usize = 10;

/// The crate's one u32 appId predicate (T-90.2-38, T-90.2-44): ASCII digits only, no sign, no space, at
/// most ten digits, and a value that fits a u32.
pub fn u32_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && app_id.len() <= APP_ID_MAX_DIGITS
        && app_id.bytes().all(|b| b.is_ascii_digit())
        && app_id.parse::<u32>().is_ok()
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

/// A setting read with `??`: an absent or `null` member is `None`.
fn setting(ctx: &LaunchCtx, key: &str) -> Option<Value> {
    ctx.store
        .global_settings()
        .and_then(|s| s.get(key).cloned())
        .filter(|v| !v.is_null())
}

/// `isSteamNativeInstallEnabled`: `enableSteamNativeInstall ?? true`. Public for the install form's Steam
/// target reads (90.2-22).
pub fn native_install_enabled(ctx: &LaunchCtx) -> bool {
    setting(ctx, "enableSteamNativeInstall").is_none_or(|v| truthy(&v))
}

/// `isSteamNativeDeleteEnabled`: `enableSteamNativeDelete ?? isSteamNativeInstallEnabled`. Public for the
/// renderer's delete-route read (90.2-22).
pub fn native_delete_enabled(ctx: &LaunchCtx) -> bool {
    setting(ctx, "enableSteamNativeDelete")
        .map_or_else(|| native_install_enabled(ctx), |v| truthy(&v))
}

/// `isSteamExperimentalInstallAppEnabled`: macOS and the setting exactly `true`. Public for the update
/// route's hand-off to Steam (90.2-18).
pub fn experimental_install_app(ctx: &LaunchCtx) -> bool {
    is_mac(ctx) && setting(ctx, "steamExperimentalInstallApp") == Some(Value::Bool(true))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `path.resolve(p)`: absolute and normalised, a relative path taken from the working directory.
fn resolve_path(path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        normalize_lexical(path)
    } else {
        let cwd = std::env::current_dir().unwrap_or_default();
        normalize_lexical(&cwd.join(path))
    }
}

/// `isPathContainedIn(root, candidate)`: `relative(root, candidate)` is not empty, its first segment is
/// not `..` (quick 261204-9n7, merged in 90.2-28: a `..x` folder is inside) and it is not absolute. Both
/// are already resolved.
fn is_path_contained_in(root: &Path, candidate: &Path) -> bool {
    match candidate.strip_prefix(root) {
        Ok(rest) => match rest.components().next() {
            None => false,
            Some(Component::Normal(_)) => true,
            Some(_) => false,
        },
        Err(_) => false,
    }
}

/// The Steam bottle's name: the stored one when it is plain, else [`DEFAULT_STEAM_BOTTLE`].
fn steam_bottle_name(host: &RouteHost) -> String {
    host.steam_bottle
        .stored_name()
        .filter(|name| sanitize_bottle_name(name) == Some(name.as_str()))
        .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string())
}

/// `getBottleSteamappsRoot`: the Steam bottle's own `steamapps`.
fn steam_bottle_steamapps(ctx: &LaunchCtx, host: &RouteHost) -> PathBuf {
    bottle_steamapps_dir(&ctx.paths.home, &steam_bottle_name(host))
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

/// The bundled bridge allowlist, `data/bridge-allowlist.json` in this crate. `gamelib-steamsvc`'s
/// `refresh_inputs.rs` compiles in the same file.
const ALLOWLIST_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/bridge-allowlist.json"
));

/// A known-bad reason (`SteamBridgeKnownBadReason`). Derived only from a detected CEG verdict or a known
/// fix's `drm: "ceg"` (quick 261205-ugd retired the bundled list and its other reasons).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KnownBadReason {
    DrmWrapped,
}

#[derive(Deserialize)]
struct AllowlistEntry {
    #[serde(rename = "appId")]
    app_id: String,
}

#[derive(Deserialize)]
struct AllowlistFile {
    version: u64,
    seed: Vec<AllowlistEntry>,
}

struct Allowlist {
    seed: Vec<String>,
}

/// The parsed allowlist. The TS refuses to load a malformed file (`bridgeAllowlistSchema.parse` at module
/// load); a file that does not parse here is logged and reads as empty, so no app is a seed.
fn allowlist() -> &'static Allowlist {
    static LIST: OnceLock<Allowlist> = OnceLock::new();
    LIST.get_or_init(
        || match serde_json::from_str::<AllowlistFile>(ALLOWLIST_JSON) {
            Ok(file) if file.version == 2 => Allowlist {
                seed: file.seed.into_iter().map(|e| e.app_id).collect(),
            },
            _ => {
                log::warn!("bridge allowlist: the bundled file did not parse; no seed ids");
                Allowlist { seed: Vec::new() }
            }
        },
    )
}

/// `bridgeAllowlist.has(appId)`: a seed id.
pub fn allowlist_is_seed(app_id: &str) -> bool {
    allowlist().seed.iter().any(|id| id == app_id)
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
    /// Steam syncs this game's save folder itself (Auto-Cloud), which a bridged install misses.
    pub auto_cloud: bool,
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
            auto_cloud: false,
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

/// `resolveBridgeRoute`: first match wins. The rows keep their TS numbers (the golden ids name them): 1 not
/// eligible, 2 failed this session, 3 user-forced bottle, 4 known-bad CEG, 5 win64 without the 64-bit shim,
/// 6 user-forced bridge, 7 an uncovered scan miss, 8 seed, 9 no steam_api, 10 a clean scan, 11 pending scan.
/// D-12 (97-04) changed two things: row 2 answers the bridge (retried, with its own failure notice) and is
/// checked after rows 3 and 4, so the player's bottle choice and CEG still answer first; row 5 answers the
/// bridge too. The bottle answers left are 3 (the player's choice) and 4 (CEG). D-16: a user-forced bridge
/// carries no `known_bad_reason` on any row.
pub fn resolve_bridge_route(input: &BridgeRouteInput) -> RouteVerdict {
    let verdict = input.verdict.as_ref();
    let user_route = verdict.and_then(|v| v.user_route);
    // D-16 (97-04): a user-forced bridge carries no known-bad reason on any row it reaches. The player chose
    // explicitly (`notice_required` is already false there) and the launch log still records the forced bridge
    // (`persistBridgeDrmSignal`), so the stale `drm-wrapped` reason is dropped. Row 4 fires only when the bridge
    // was not forced, so it keeps `drm-wrapped`.
    let known_bad_reason = if user_route != Some(UserRoute::Bridge)
        && (verdict.and_then(|v| v.drm) == Some(VerdictDrm::Ceg) || input.known_fix_ceg)
    {
        Some(KnownBadReason::DrmWrapped)
    } else {
        None
    };
    let shared = RouteVerdict {
        stubbed_interfaces: verdict
            .and_then(|v| v.scan.as_ref())
            .map(|s| s.stubbed_interfaces.clone())
            .unwrap_or_default(),
        identity_fallback: verdict.and_then(|v| v.identity_fallback).unwrap_or(false),
        // In DRM mode there is no helper to hold Steam's exit sync back, so GameLib copies no save folders there.
        auto_cloud: verdict.is_some_and(|v| {
            v.auto_cloud == Some(true)
                || (v.mode == Some(BridgeMode::SteamclientLayer)
                    && v.save_folders.as_ref().is_some_and(|f| !f.is_empty()))
        }),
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

    // 1.
    if !input.platforms_bottle_eligible {
        return shared;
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
    if known_bad_reason == Some(KnownBadReason::DrmWrapped) {
        return to(
            Route::Bottle,
            RouteReason::KnownBad,
            known_bad_reason,
            Vec::new(),
            !acknowledged(verdict, RouteReason::KnownBad),
        );
    }
    // 2, checked here (D-12, 97-04): a title that failed this session goes back to the bridge, which is retried
    // and shows its own failure notice. It no longer pre-empts rows 3 and 4, so the player's bottle choice and
    // CEG still answer first, and nothing else reaches bottled Steam.
    if input.failed_this_session {
        return to(
            Route::Bridge,
            RouteReason::FailedThisSession,
            None,
            Vec::new(),
            false,
        );
    }
    let scan = verdict.and_then(|v| v.scan.as_ref());
    let scan_miss = scan.is_some_and(|s| {
        s.status == ScanStatus::Miss && !is_scan_verdict_now_covered(s.arch, &s.missing_symbols)
    });
    // 90.5-09 (todo 2026-12-05 steam-route-scan-miss-notice-lists-covered-symbols): rows 5, 6 and 7 name only
    // the symbols the shim still lacks, in scan order. The TypeScript passed the whole stored miss list through,
    // covered symbols included; the rows 6 and 7 goldens are documented deltas (`route/deltas.json`).
    let missing = match scan {
        Some(s) if scan_miss => uncovered(s.arch, &s.missing_symbols),
        _ => Vec::new(),
    };
    // 5.
    let is_x64 = verdict.and_then(|v| v.steam_api) == Some(SteamApi::X64)
        || scan.is_some_and(|s| s.arch == ScanArch::X64);
    if is_x64 && !input.win64_shim_present {
        // 95-07 (todo 2026-12-05): the answer names only what the shim still lacks. The TypeScript passed the
        // whole stored miss list through, covered symbols included; `route--row5-x64-scan-miss-carries-symbols`
        // is a documented delta (`route/deltas.json`).
        // D-12 (97-04): the answer is the bridge, not the bottle. The install shows the one-time notice naming
        // the missing symbols and the launch fails at placement with the head's `win64-no-shim` frame
        // (`fallbackAvailable: true`), so the player may still choose the bottle; nothing reroutes silently.
        return to(
            Route::Bridge,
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
            false,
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
            false,
        );
    }
    // 9.
    if verdict.and_then(|v| v.steam_api) == Some(SteamApi::None) {
        return to(
            Route::Bridge,
            RouteReason::NoSteamApi,
            known_bad_reason,
            Vec::new(),
            false,
        );
    }
    // 10.
    if scan.is_some_and(|s| s.status == ScanStatus::Clean) {
        return to(
            Route::Bridge,
            RouteReason::ScanClean,
            known_bad_reason,
            Vec::new(),
            false,
        );
    }
    // 11.
    to(
        Route::Bridge,
        RouteReason::PendingScan,
        known_bad_reason,
        Vec::new(),
        false,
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
/// untrusted renderer value: anything but a u32 written in at most ten decimal digits answers the
/// fail-closed `not-eligible` verdict and reads nothing (quick 261206-boy). `windows_build_chosen` is `None` when the argument was absent; only a JSON `true`
/// counts as the explicit choice (on macOS, when the captured platforms have a Windows depot), and only
/// an absent one lets a forced-Windows copy that sits in a bridge bottle route by its location.
pub fn bridge_route_verdict(
    ctx: &LaunchCtx,
    host: &RouteHost,
    enricher: &Enricher,
    app_id: &Value,
    windows_build_chosen: Option<&Value>,
) -> RouteVerdict {
    let Some(app_id) = app_id.as_str().filter(|id| u32_app_id(id)) else {
        log::warn!(
            "getBridgeRouteVerdict: rejected non-string, non-numeric or past-u32 appId (D-51-09, T-90.2-38)"
        );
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

// ---------------------------------------------------------------------------------------------
// The stale-verdict clear (`clearStaleBridgeVerdict`)
// ---------------------------------------------------------------------------------------------

/// `clearStaleBridgeVerdict` (D-51-07): a persisted scan miss the current shim now covers is cleared
/// before any routing reads it, in one write (`clearBridgeScanVerdict`): the stored `.bridge` record loses
/// `scan`, keeping every other member and lifting the scan's non-empty `interfaceVersions` and
/// `originalFingerprints` to the top level. `true` when the miss was covered and the clear was made.
pub fn clear_stale_bridge_verdict(ctx: &LaunchCtx, app_id: &str) -> bool {
    let Some(scan) = read_bridge_verdict(ctx, app_id).and_then(|v| v.scan) else {
        return false;
    };
    if scan.status != ScanStatus::Miss
        || !is_scan_verdict_now_covered(scan.arch, &scan.missing_symbols)
    {
        return false;
    }
    let _write = gamelib_steambridge::verdict::lock_bridge_writes();
    let Some(Value::Object(mut record)) = ctx.store.bridge_record(app_id) else {
        return false;
    };
    let raw_scan = record.remove("scan");
    for key in ["interfaceVersions", "originalFingerprints"] {
        if let Some(Value::Object(kept)) = raw_scan.as_ref().and_then(|s| s.get(key)) {
            if !kept.is_empty() {
                record.insert(key.to_string(), Value::Object(kept.clone()));
            }
        }
    }
    match ctx
        .store
        .replace_bridge_record(app_id, Some(Value::Object(record)))
    {
        Ok(_) => log::info!(
            "SteamGame: appId {app_id} — bridge verdict auto-cleared (D-51-07), the current shim now covers: {}",
            scan.missing_symbols.join(", ")
        ),
        Err(reason) => {
            log::warn!("SteamGame: appId {app_id} — clearing the covered bridge verdict failed: {reason}")
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------
// The install form's eligibility read (`installFormIpc.ts` `getSteamBottleEligibilityVerdict`)
// ---------------------------------------------------------------------------------------------

/// `getSteamBottleEligibilityVerdict(appName)`: `{ eligible, hasWindowsDepot, hasMacDepot,
/// platformsCaptured, wineVersion?, bottleName, bridgeRoute? }`. `app_name` is the untrusted renderer
/// value: anything but a numeric string answers `eligible: false` with no depot facts and reads nothing.
/// The bridge route is carried only when eligible.
pub fn bottle_eligibility_verdict(
    ctx: &LaunchCtx,
    host: &RouteHost,
    enricher: &Enricher,
    app_name: &Value,
) -> Value {
    let Some(app_id) = app_name.as_str().filter(|id| numeric_app_id(id)) else {
        log::warn!(
            "getSteamBottleEligibilityVerdict: rejected non-string or non-numeric appName (T-34.13-07-01)"
        );
        return json!({
            "eligible": false,
            "hasWindowsDepot": false,
            "hasMacDepot": false,
            "platformsCaptured": false,
        });
    };
    let eligible = check_bottle_eligibility(ctx, enricher, app_id);
    let cached = metadata(ctx, app_id);
    let mut out = Map::new();
    out.insert("eligible".into(), json!(eligible));
    out.insert(
        "hasWindowsDepot".into(),
        json!(cached
            .as_ref()
            .is_some_and(|e| is_true(e, "is_windows_native"))),
    );
    out.insert(
        "hasMacDepot".into(),
        json!(cached.as_ref().is_some_and(|e| is_true(e, "is_mac_native"))),
    );
    out.insert(
        "platformsCaptured".into(),
        json!(depot_signal_captured(cached.as_ref())),
    );
    if let Some(wine_version) = host.bottle.wine_version() {
        out.insert("wineVersion".into(), wine_version);
    }
    out.insert(
        "bottleName".into(),
        json!(host
            .steam_bottle
            .stored_name()
            .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string())),
    );
    if eligible {
        // D-10(c) (97-04): an eligible answer must not nest a not-eligible verdict. A copy forced to Windows
        // through the bottle is eligible by that choice, so the nested verdict is read with the same choice.
        let forced = json!(true);
        let windows_build_chosen =
            is_forced_windows_via_bottle(is_mac(ctx), cached.as_ref()).then_some(&forced);
        let verdict =
            bridge_route_verdict(ctx, host, enricher, &json!(app_id), windows_build_chosen);
        out.insert("bridgeRoute".into(), verdict.to_json());
    }
    Value::Object(out)
}

// ---------------------------------------------------------------------------------------------
// The install route (`installRouteShell.ts` `install()`, before its terminal)
// ---------------------------------------------------------------------------------------------

/// The error a refused prescreen lease answers (`installResultForRefusal`), an i18n key.
pub const ERROR_NOT_SIGNED_IN: &str = "gamelib:steam.download.error.notSignedIn";
/// The error a bottled install without CrossOver answers (`crossoverRequiredError`), an i18n key.
pub const ERROR_CROSSOVER_REQUIRED: &str = "gamelib:steam.install.crossoverRequired";

/// The refusal an uninstall answers when the library entry records no install folder (90.5-09), an i18n key.
pub const NO_INSTALL_PATH_KEY: &str = "gamelib:steam.uninstall.noInstallPath";
/// The English default of [`NO_INSTALL_PATH_KEY`]; equals the `en` catalog value.
pub const NO_INSTALL_PATH_DEFAULT: &str =
    "Refused to uninstall: no install folder is recorded for appId {{appId}}.";

/// The frame a user notice is sent on.
pub const NOTICE_CHANNEL: &str = "steamBridgeRouteNotice";
/// The frame guided bottle setup is requested on.
pub const SETUP_CHANNEL: &str = "steamBottleSetupRequired";

const ACF_READ_STATE: &str = "steampoll_acf_read_state";

/// Where an install goes, as `install()` decided before its terminal. The caller sends the frame and
/// runs the terminal each variant names.
#[derive(Clone, Debug, PartialEq)]
pub enum InstallRoute {
    /// The prescreen's authenticated lease was refused: `{ status: 'error', error: ERROR_NOT_SIGNED_IN }`.
    SessionRefused { reason: String },
    /// CrossOver is missing and the route is not the bridge: `{ status: 'error', error:
    /// ERROR_CROSSOVER_REQUIRED }`.
    CrossoverRequired,
    /// A user notice is owed first: send [`NOTICE_CHANNEL`] with `notice`, answer `{ status: 'done',
    /// deferredToSetup: true }`.
    Notice { notice: Value },
    /// `installBridgeGame`; a done, not-deferred result of a forced-Windows install marks the copy
    /// `forcedWindowsViaBottle`.
    Bridge,
    /// The Steam bottle is not provisioned: send [`SETUP_CHANNEL`] with `{ appName, resumeInstall }` (the
    /// install to replay once the bottle is ready, quick 261223-ujg), answer `{ status: 'done',
    /// deferredToSetup: true }`.
    SetupRequired,
    /// The bottled depot install (`installBottleNative`): `os: 'windows'` into the Steam bottle's
    /// steamapps, poller source `bottle`; a done, not-deferred forced-Windows result marks the copy.
    Bottle { target_steamapps_dir: PathBuf },
    /// The native depot install (`installNative`) for the host's depot OS.
    Native { os: &'static str },
    /// The `steam://install` hand-off (`steaminstall_handoff`) with the experimental InstallApp setting.
    Handoff { experimental_install_app: bool },
}

/// [`install_route`]'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct InstallRouteAnswer {
    pub route: InstallRoute,
    /// The Windows-via-bottle override was requested and accepted (macOS, a Windows depot captured).
    pub force_windows_via_bottle: bool,
    /// The bridge verdict that routed a bottle-path install (`None` on the native and hand-off paths).
    pub verdict: Option<RouteVerdict>,
    /// `removeDemotedNativeOrphan`: on Apple silicon, a `mac_arch: '32'` title whose native copy is still
    /// installed. The caller removes that copy (`removeSteamInstallCopy(appId, 'native')`, with its
    /// safety pre-checks) and goes on; the route does not depend on it.
    pub native_orphan: bool,
}

/// `hostSteamDepotOs`: the depot OS for the ctx's platform.
pub fn host_steam_depot_os(ctx: &LaunchCtx) -> &'static str {
    match ctx.platform {
        "darwin" => "macos",
        "linux" => "linux",
        _ => "windows",
    }
}

/// The bridge bottle's name for `app_id` (`getBridgeBottleSettings`): the bottle that holds its install,
/// else its per-game name.
fn bridge_bottle_for(ctx: &LaunchCtx, app_id: &str) -> Option<String> {
    find_bridge_install_bottle(&ctx.paths.home, app_id).or_else(|| bridge_bottle_name_for(app_id))
}

/// `pollRootsFor(appId, 'native')`: the native Steam root (quotes stripped) and the bottle roots, best
/// effort. `None` when `defaultSteamPath` is unset. Public for the install route's delegated poll start
/// (90.2-18), which reads the same roots.
pub fn poll_roots(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> Option<Value> {
    let steam_root = setting(ctx, "defaultSteamPath")?
        .as_str()?
        .replace('\'', "");
    let bridge = bridge_bottle_for(ctx, app_id)
        .map(|name| path_text(&bottle_steamapps_dir(&ctx.paths.home, &name)));
    Some(json!({
        "steamRoot": steam_root,
        "bottleSteamappsRoot": path_text(&steam_bottle_steamapps(ctx, host)),
        "bridgeSteamappsRoot": bridge,
    }))
}

/// The three gates of `removeDemotedNativeOrphan`, all of them: Apple silicon by positive probe, `mac_arch`
/// `'32'`, and a native ACF that reads installed. `read_native` is `steampoll_acf_read_state`'s reply for the
/// native copy, `None` when it could not be read; it is asked only once the first two hold.
pub fn demoted_native_orphan_gates(
    apple_silicon: bool,
    mac_arch: Option<&Value>,
    read_native: impl FnOnce() -> Option<Value>,
) -> bool {
    apple_silicon
        && mac_arch == Some(&json!("32"))
        && read_native().is_some_and(|reply| reply.get("state") == Some(&json!("installed")))
}

/// [`demoted_native_orphan_gates`] over the launch path. Every failure is logged and reads as no orphan.
fn demoted_native_orphan(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> bool {
    let apple_silicon = is_mac(ctx) && ctx.arch == "arm64";
    let mac_arch = apple_silicon
        .then(|| metadata(ctx, app_id).and_then(|e| e.get("mac_arch").cloned()))
        .flatten();
    demoted_native_orphan_gates(apple_silicon, mac_arch.as_ref(), || {
        let roots = poll_roots(ctx, host, app_id)?;
        let args = json!({ "roots": roots, "appId": app_id, "source": "native" });
        ctx.poll
            .op(ACF_READ_STATE, args)
            .map_err(|reason| {
                log::warn!(
                    "SteamGame: removeDemotedNativeOrphan for appId {app_id} could not read the native ACF: {reason}"
                );
            })
            .ok()
    })
}

/// [`demoted_native_orphan`] for the download manager, whose pre-step it is: an app with a demoted native copy
/// is run in router mode. The shell's download runner (`downloads_steam.rs`) removes the copy only after the
/// route answered an install that goes ahead; a refused or deferred answer keeps it (96.3 review WR-05).
pub fn demoted_native_orphan_probe(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> bool {
    demoted_native_orphan(ctx, host, app_id)
}

/// `hasBottledSteamCopy`: the library entry's resume breadcrumb names the Steam bottle's steamapps.
fn has_bottled_steam_copy(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> bool {
    let Some(breadcrumb) = ctx.owner.entry(app_id).and_then(|e| {
        e.pointer("/install/steamResumeTargetSteamappsDir")?
            .as_str()
            .map(str::to_string)
    }) else {
        return false;
    };
    if breadcrumb.is_empty() {
        return false;
    }
    resolve_path(&breadcrumb) == resolve_path(&path_text(&steam_bottle_steamapps(ctx, host)))
}

/// `steaminstall_prescreen` under the authenticated lease, persisting the answer as `bridge.steamApi`
/// (`setBridgeSteamApiPrescreen`). `Err` carries the lease's refusal.
fn prescreen(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> Result<(), String> {
    let release = host.lease.acquire("prescreen", app_id)?;
    let target = bridge_bottle_name_for(app_id)
        .map(|name| path_text(&bottle_steamapps_dir(&ctx.paths.home, &name)))
        .unwrap_or_default();
    let mut opts = json!({
        "os": "windows",
        "targetSteamappsDir": target,
        "installdir": app_id,
    });
    if let Some(path) = ctx
        .store
        .global_settings()
        .and_then(|s| s.get("defaultSteamPath").cloned())
    {
        opts["defaultSteamPath"] = path;
    }
    let steam_api = match ctx
        .install
        .prescreen(json!({ "appId": app_id, "opts": opts }))
    {
        Ok(reply) => SteamApi::from_prescreen(&reply),
        Err(_) => SteamApi::Unknown,
    };
    {
        let _write = gamelib_steambridge::verdict::lock_bridge_writes();
        let mut record = match ctx.store.bridge_record(app_id) {
            Some(Value::Object(record)) => record,
            _ => Map::new(),
        };
        record.insert("steamApi".into(), json!(steam_api.as_str()));
        match ctx
            .store
            .replace_bridge_record(app_id, Some(Value::Object(record)))
        {
            Ok(true) => {}
            Ok(false) => log::warn!(
                "SteamGame: appId {app_id} has no metadata entry; the prescreen's steamApi was not recorded"
            ),
            Err(reason) => log::warn!("SteamGame: recording appId {app_id}'s prescreen failed: {reason}"),
        }
    }
    release();
    Ok(())
}

/// The `steamBridgeRouteNotice` payload of `verdict`.
fn notice_payload(app_id: &str, verdict: &RouteVerdict, force: bool) -> Value {
    let reason = verdict
        .reason
        .filter(|r| NOTICE_REASONS.contains(r))
        .unwrap_or(RouteReason::KnownBad);
    let mut notice = json!({
        "appName": app_id,
        "reason": reason.as_str(),
        "knownBadReason": verdict.known_bad_reason,
        "missingSymbols": verdict.missing_symbols,
        "route": verdict.route,
        "userRoute": verdict.user_route,
    });
    if force {
        notice["forceWindowsViaBottle"] = json!(true);
    }
    notice
}

/// `install()`'s route, after the caller's auth trigger, stale-verdict clear, resume pre-step and
/// platform capture: the Windows-via-bottle override gate, then (through the bottle) the CrossOver fact,
/// the demoted-native check, the bridge verdict with the bottled-copy keep (WR-08), the prescreen of a
/// never-scanned title, the CrossOver refusal, the notice, the bridge, the setup request and the bottled
/// depot; else the native depot when native installs are on, else the hand-off.
pub fn install_route(
    ctx: &LaunchCtx,
    host: &RouteHost,
    app_id: &str,
    force_requested: bool,
) -> InstallRouteAnswer {
    let mac = is_mac(ctx);
    let entry = metadata(ctx, app_id);
    let windows_depot = entry
        .as_ref()
        .is_some_and(|e| is_true(e, "is_windows_native"));
    let force = force_requested && mac && windows_depot;
    if force_requested && !force {
        log::warn!(
            "SteamGame: appId {app_id} requested a Windows-via-bottle install override but it was rejected (isMac={mac}, is_windows_native={windows_depot}) — falling through to legacy routing"
        );
    }
    let answer = |route: InstallRoute, verdict: Option<RouteVerdict>, native_orphan: bool| {
        InstallRouteAnswer {
            route,
            force_windows_via_bottle: force,
            verdict,
            native_orphan,
        }
    };

    if force || is_bottle_eligible(mac, entry.as_ref()) {
        let crossover_missing = mac && !host.bottle.crossover_installed(ctx);
        let native_orphan = demoted_native_orphan(ctx, host, app_id);
        let mut verdict = bridge_route(ctx, host, app_id, force);
        if verdict.route == Route::Bridge
            && verdict.reason != Some(RouteReason::UserForcedBridge)
            && has_bottled_steam_copy(ctx, host, app_id)
        {
            log::info!(
                "SteamGame: appId {app_id} already has bits in the GameLibSteam bottle -- keeping the bottled install path (51-REVIEW WR-08)"
            );
            verdict.route = Route::Bottle;
            verdict.notice_required = false;
        }
        if verdict.route == Route::Bridge
            && verdict.reason == Some(RouteReason::PendingScan)
            && read_bridge_verdict(ctx, app_id)
                .and_then(|v| v.steam_api)
                .is_none()
        {
            if let Err(reason) = prescreen(ctx, host, app_id) {
                log::warn!(
                    "SteamGame: appId {app_id} install refused, no authenticated Steam session ({reason})"
                );
                return answer(
                    InstallRoute::SessionRefused { reason },
                    Some(verdict),
                    native_orphan,
                );
            }
            verdict = bridge_route(ctx, host, app_id, force);
        }
        if crossover_missing && verdict.route != Route::Bridge {
            log::warn!(
                "SteamGame: CrossOver is not installed — bottled-Steam install of appId {app_id} stopped (precondition, not a bridge failure)"
            );
            return answer(
                InstallRoute::CrossoverRequired,
                Some(verdict),
                native_orphan,
            );
        }
        if verdict.route != Route::NotEligible
            && verdict.notice_required
            && verdict.reason.is_some()
        {
            let notice = notice_payload(app_id, &verdict, force);
            return answer(
                InstallRoute::Notice { notice },
                Some(verdict),
                native_orphan,
            );
        }
        if verdict.route == Route::Bridge {
            return answer(InstallRoute::Bridge, Some(verdict), native_orphan);
        }
        if !host.bottle.is_ready(ctx) {
            return answer(InstallRoute::SetupRequired, Some(verdict), native_orphan);
        }
        let target_steamapps_dir = steam_bottle_steamapps(ctx, host);
        return answer(
            InstallRoute::Bottle {
                target_steamapps_dir,
            },
            Some(verdict),
            native_orphan,
        );
    }

    if native_install_enabled(ctx) {
        return answer(
            InstallRoute::Native {
                os: host_steam_depot_os(ctx),
            },
            None,
            false,
        );
    }
    answer(
        InstallRoute::Handoff {
            experimental_install_app: experimental_install_app(ctx),
        },
        None,
        false,
    )
}

// ---------------------------------------------------------------------------------------------
// The uninstall route (`uninstallRouteShell.ts` `uninstall()`, before its terminal)
// ---------------------------------------------------------------------------------------------

/// Where an uninstall goes. The caller runs the terminal each variant names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UninstallRoute {
    /// `uninstallBridgeGame`: the copy sits in this bridge bottle.
    Bridge { bottle: String },
    /// Bottle-eligible and the Steam bottle is not provisioned: send [`SETUP_CHANNEL`] with `{ appName }`,
    /// answer `{ stdout: '', stderr: '', refused: true }`.
    BottleSetupRequired,
    /// `uninstallBottleGameDirectly`: `install_path` is inside the Steam bottle's `steamapps/common`.
    Bottle,
    /// The native uninstall: `gamelib_delete` is the setting (`isSteamNativeDeleteEnabled`).
    /// `uninstall_route` decides the mode with its `native_rule`.
    Native { gamelib_delete: bool },
    /// Refused, with this stderr: no `install_path` inside a known root, or a non-numeric appId.
    Refused { stderr: String },
}

/// Which known root `install_path` resolves inside (`resolveInstallRoot`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InstallRoot {
    Bottle,
    Native,
}

/// `resolveInstallRoot`: on macOS the Steam bottle's `steamapps/common` first, then each Steam library's
/// `steamapps/common`; `None` for an empty path or one outside them all.
fn resolve_install_root(
    ctx: &LaunchCtx,
    host: &RouteHost,
    install_path: Option<&str>,
) -> Option<InstallRoot> {
    let install_path = install_path.filter(|p| !p.trim().is_empty())?;
    let resolved = resolve_path(install_path);
    if is_mac(ctx) {
        let bottle_common = normalize_lexical(&steam_bottle_steamapps(ctx, host).join("common"));
        if is_path_contained_in(&bottle_common, &resolved) {
            return Some(InstallRoot::Bottle);
        }
    }
    let default_steam_path = setting(ctx, "defaultSteamPath")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    steam_libraries(&default_steam_path)
        .iter()
        .any(|library| {
            let common = resolve_path(library).join("steamapps").join("common");
            is_path_contained_in(&common, &resolved)
        })
        .then_some(InstallRoot::Native)
}

/// The root `app_id`'s recorded `install_path` resolves inside (`resolveInstallRoot` over the library entry's
/// `install.install_path`, as `getSteamDeleteRoute` read it): `Some("bottle")`, `Some("native")`, or `None` for no
/// path or one outside every known root. Reads no metadata and captures nothing.
pub fn install_root_of(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> Option<&'static str> {
    let install_path = ctx.owner.entry(app_id).and_then(|e| {
        e.pointer("/install/install_path")?
            .as_str()
            .map(str::to_string)
    });
    resolve_install_root(ctx, host, install_path.as_deref()).map(|root| match root {
        InstallRoot::Bottle => "bottle",
        InstallRoot::Native => "native",
    })
}

/// `uninstall()`'s route: the platforms captured, then a bridge install bottle first, the unprovisioned
/// bottle, and the root `install_path` resolves inside (`install_path` is the routing truth, never the
/// title's attributes).
pub fn uninstall_route(
    ctx: &LaunchCtx,
    host: &RouteHost,
    enricher: &Enricher,
    app_id: &str,
) -> UninstallRoute {
    enricher.ensure_platforms_captured(ctx, app_id);
    if let Some(bottle) = find_bridge_install_bottle(&ctx.paths.home, app_id) {
        return UninstallRoute::Bridge { bottle };
    }
    if bottle_eligible_now(ctx, app_id) && !host.bottle.is_ready(ctx) {
        log::info!(
            "SteamGame: appId {app_id} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of uninstalling"
        );
        return UninstallRoute::BottleSetupRequired;
    }
    let install_path = ctx.owner.entry(app_id).and_then(|e| {
        e.pointer("/install/install_path")?
            .as_str()
            .map(str::to_string)
    });
    // 90.5-09 (todo 2026-12-05 steam-uninstall-missing-install-path-uses-outside-known-roots-text): an entry with
    // no recorded install folder is refused as that, not as a path outside every known root.
    if install_path.as_deref().is_none_or(|p| p.trim().is_empty()) {
        log::warn!("SteamGame: uninstall() refused for appId {app_id} — no install_path recorded");
        let mut params = Map::new();
        params.insert("appId".to_string(), json!(app_id));
        return UninstallRoute::Refused {
            stderr: ctx
                .catalog
                .t_unescaped(NO_INSTALL_PATH_KEY, NO_INSTALL_PATH_DEFAULT, &params),
        };
    }
    match resolve_install_root(ctx, host, install_path.as_deref()) {
        Some(InstallRoot::Bottle) => UninstallRoute::Bottle,
        Some(InstallRoot::Native) if !numeric_app_id(app_id) => UninstallRoute::Refused {
            stderr: format!("Invalid appId: {app_id}"),
        },
        Some(InstallRoot::Native) => UninstallRoute::Native {
            gamelib_delete: native_delete_enabled(ctx),
        },
        None => {
            log::warn!(
                "SteamGame: uninstall() refused for appId {app_id} — install_path does not resolve inside any known root (bottle or native library)"
            );
            UninstallRoute::Refused {
                stderr: format!(
                    "Refused to uninstall: install_path does not resolve inside any known root for appId {app_id}"
                ),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The launch route (`gameLaunch.ts` `launch()`, before its terminal)
// ---------------------------------------------------------------------------------------------

const PREFLIGHT_CROSSOVER: &str = "engine_preflight_crossover";
const PREFLIGHT_KINDS: [&str; 4] = ["healthy", "expired", "broken", "missing"];

/// Where a Play goes. The caller runs the terminal each variant names.
#[derive(Clone, Debug, PartialEq)]
pub enum LaunchRoute {
    /// Not bottle-eligible: the Steam protocol launch (the adoption gate, the `steam://` URL for the
    /// platform, the watch). A non-numeric appId builds no URL and answers false.
    Native,
    /// A bottle monitor for the appId is live (`starting` or `running`): no second dispatch, answer true.
    BottleMonitorLive { phase: String },
    /// The bits sit in this bridge bottle: the update gate, then `launchBridgeGame`. A bridge failure
    /// earlier this session retries the bridge (`retry_after_failure`), never bottled Steam.
    Bridge {
        bottle: String,
        retry_after_failure: bool,
    },
    /// The Steam bottle is not provisioned: send [`SETUP_CHANNEL`] with `{ appName }`, answer false.
    BottleSetupRequired,
    /// CrossOver passed its pre-flight: `tellBottledSteamToLaunch`, answer whether it was done.
    BottledSteam,
    /// The CrossOver pre-flight answered something other than healthy:
    /// `notifyCrossoverRequired('bottled', preflight)`, the launch-done frame, answer false.
    CrossoverRequired { preflight: Value },
}

/// `launch()`'s route, after the caller's auth trigger, stale-verdict clear and platform capture. On the
/// bottled-Steam path it runs the engine's CrossOver pre-flight; a pre-flight that fails or answers a
/// kind it does not know is an `Err` (the TS rejected the launch).
pub fn launch_route(
    ctx: &LaunchCtx,
    host: &RouteHost,
    app_id: &str,
) -> Result<LaunchRoute, String> {
    if let Some(routed) = route_before_bottle(ctx, host, app_id) {
        match &routed {
            LaunchRoute::BottleMonitorLive { phase } => log::info!(
                "SteamGame: appId {app_id} launch already {phase} — not dispatching another"
            ),
            LaunchRoute::Bridge {
                bottle,
                retry_after_failure: true,
            } => log::info!(
                "SteamGame: appId {app_id} bridge failed earlier this session but its bits live in {bottle}; retrying the bridge launch, never bottled Steam"
            ),
            _ => {}
        }
        return Ok(routed);
    }
    bottled_route(ctx, host, app_id)
}

/// Whether a Play of `app_id` would take [`LaunchRoute::Bridge`] now: the read the shell's update gate (`downloads_launch_gate.rs`) asks before
/// `steamlaunch_play` (97.3 review WR-63). It reads nothing of the Steam bottle and runs no CrossOver pre-flight, which is
/// slow and stops the bottle's wineserver when a probe times out; that stays inside the Play.
pub fn launches_on_bridge(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> bool {
    matches!(
        route_before_bottle(ctx, host, app_id),
        Some(LaunchRoute::Bridge { .. })
    )
}

/// The routes decided without the Steam bottle: native, a live monitor or the bridge. `None` is a route that needs it.
fn route_before_bottle(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> Option<LaunchRoute> {
    if !bottle_eligible_now(ctx, app_id) {
        return Some(LaunchRoute::Native);
    }
    if let Some(phase) = host.monitors.phase(app_id) {
        return Some(LaunchRoute::BottleMonitorLive { phase });
    }
    let bottle = find_bridge_install_bottle(&ctx.paths.home, app_id)?;
    let failed = ctx.owner.bridge_failed(app_id);
    let needs_windows_steam_client =
        read_bridge_verdict(ctx, app_id).and_then(|v| v.drm) == Some(VerdictDrm::Ceg);
    if failed && needs_windows_steam_client {
        return None;
    }
    Some(LaunchRoute::Bridge {
        bottle,
        retry_after_failure: failed,
    })
}

/// The bottled-Steam tail of [`launch_route`]: setup, or the CrossOver pre-flight's answer.
fn bottled_route(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> Result<LaunchRoute, String> {
    if !host.bottle.is_ready(ctx) {
        log::info!(
            "SteamGame: appId {app_id} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of launching"
        );
        return Ok(LaunchRoute::BottleSetupRequired);
    }
    let bottle_name = host
        .steam_bottle
        .stored_name()
        .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string());
    let args = json!({ "bottleName": bottle_name, "hintWineBins": host.bottle.wine_bin_hints() });
    let preflight = ctx.engine.op(PREFLIGHT_CROSSOVER, args)?;
    let kind = preflight.get("kind").and_then(Value::as_str);
    match kind {
        Some("healthy") => Ok(LaunchRoute::BottledSteam),
        Some(kind) if preflight.is_object() && PREFLIGHT_KINDS.contains(&kind) => {
            Ok(LaunchRoute::CrossoverRequired { preflight })
        }
        _ => Err("steamlaunch:preflight-malformed".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    /// An input that reaches the rows: bottle-eligible, 32-bit-or-unknown, the 64-bit shim present.
    fn eligible_input(verdict: Option<BridgeVerdict>) -> BridgeRouteInput {
        BridgeRouteInput {
            platforms_bottle_eligible: true,
            win64_shim_present: true,
            verdict,
            ..BridgeRouteInput::default()
        }
    }

    fn stored(user_route: Option<UserRoute>, drm: Option<VerdictDrm>) -> BridgeVerdict {
        BridgeVerdict {
            user_route,
            drm,
            ..BridgeVerdict::default()
        }
    }

    /// D-12 (97-04), row 2: a title that failed this session retries the bridge, with no notice owed.
    #[test]
    fn route_failed_this_session_retries_the_bridge() {
        let mut input = eligible_input(None);
        input.failed_this_session = true;
        let verdict = resolve_bridge_route(&input);
        assert_eq!(verdict.route, Route::Bridge);
        assert_eq!(verdict.reason, Some(RouteReason::FailedThisSession));
        assert!(!verdict.notice_required);
        assert_eq!(verdict.known_bad_reason, None);
    }

    /// D-12 (97-04): the failed-this-session check no longer pre-empts rows 3 and 4. A failed title the
    /// player forced to the bottle still answers the player's choice, and a failed CEG title answers known-bad.
    #[test]
    fn route_failed_this_session_does_not_pre_empt_the_bottle_choice_or_ceg() {
        let mut forced = eligible_input(Some(stored(Some(UserRoute::Bottle), None)));
        forced.failed_this_session = true;
        let verdict = resolve_bridge_route(&forced);
        assert_eq!(verdict.route, Route::Bottle);
        assert_eq!(verdict.reason, Some(RouteReason::UserForcedBottle));

        let mut ceg = eligible_input(Some(stored(None, Some(VerdictDrm::Ceg))));
        ceg.failed_this_session = true;
        let verdict = resolve_bridge_route(&ceg);
        assert_eq!(verdict.route, Route::Bottle);
        assert_eq!(verdict.reason, Some(RouteReason::KnownBad));
        assert_eq!(verdict.known_bad_reason, Some(KnownBadReason::DrmWrapped));
        assert!(verdict.notice_required);
    }

    /// D-12 (97-04), row 5: a 64-bit title without the 64-bit shim goes to the bridge with the missing symbols
    /// and the one-time notice, not to the bottle.
    #[test]
    fn route_win64_without_the_shim_answers_the_bridge() {
        let mut input = eligible_input(Some(BridgeVerdict {
            steam_api: Some(SteamApi::X64),
            ..BridgeVerdict::default()
        }));
        input.win64_shim_present = false;
        let verdict = resolve_bridge_route(&input);
        assert_eq!(verdict.route, Route::Bridge);
        assert_eq!(verdict.reason, Some(RouteReason::Win64NoShim));
        assert!(verdict.notice_required);

        // The notice is owed once: an acknowledged one is not owed again.
        let mut acknowledged = input.clone();
        if let Some(stored) = acknowledged.verdict.as_mut() {
            stored.notice_acknowledged_for = Some("win64-no-shim".to_string());
        }
        assert!(!resolve_bridge_route(&acknowledged).notice_required);
    }

    /// D-16 (97-04): a user-forced bridge carries no known-bad reason, over CEG or over a missing 64-bit shim,
    /// while an unforced CEG title still answers the bottle with `drm-wrapped`.
    #[test]
    fn route_user_forced_bridge_carries_no_known_bad_reason() {
        let forced_ceg =
            eligible_input(Some(stored(Some(UserRoute::Bridge), Some(VerdictDrm::Ceg))));
        let verdict = resolve_bridge_route(&forced_ceg);
        assert_eq!(verdict.route, Route::Bridge);
        assert_eq!(verdict.reason, Some(RouteReason::UserForcedBridge));
        assert_eq!(verdict.known_bad_reason, None);
        assert!(!verdict.notice_required);

        let mut forced_no_shim = eligible_input(Some(BridgeVerdict {
            steam_api: Some(SteamApi::X64),
            ..stored(Some(UserRoute::Bridge), Some(VerdictDrm::Ceg))
        }));
        forced_no_shim.win64_shim_present = false;
        let verdict = resolve_bridge_route(&forced_no_shim);
        assert_eq!(verdict.reason, Some(RouteReason::Win64NoShim));
        assert_eq!(verdict.known_bad_reason, None);

        let mut known_fix = eligible_input(Some(stored(Some(UserRoute::Bridge), None)));
        known_fix.known_fix_ceg = true;
        assert_eq!(resolve_bridge_route(&known_fix).known_bad_reason, None);

        let unforced = eligible_input(Some(stored(None, Some(VerdictDrm::Ceg))));
        let verdict = resolve_bridge_route(&unforced);
        assert_eq!(verdict.route, Route::Bottle);
        assert_eq!(verdict.known_bad_reason, Some(KnownBadReason::DrmWrapped));
    }

    /// Quick 261206-boy: the crate's one u32 appId predicate.
    #[test]
    fn route_u32_app_id_is_a_u32_in_at_most_ten_digits() {
        for ok in ["0", "70", "0000000070", "4294967295"] {
            assert!(u32_app_id(ok), "{ok}");
        }
        for bad in [
            "",
            "+70",
            " 70",
            "70 ",
            "7a",
            "-1",
            "٣",
            "4294967296",
            "9999999999",
            "12345678901",
            "00000000070",
        ] {
            assert!(!u32_app_id(bad), "{bad}");
        }
    }

    /// Quick 261205-ugd retired the bundled knownBad list. The bundled file must still parse into every
    /// seed id: a struct parse that falls back to empty would silently move every seed off the seed row.
    #[test]
    fn route_bundled_allowlist_still_reads_every_seed() {
        let file: Value = serde_json::from_str(ALLOWLIST_JSON).expect("bundled allowlist is JSON");
        assert_eq!(file["version"], json!(2));
        assert!(file.get("knownBad").is_none());
        let seed = file["seed"].as_array().expect("seed is an array");
        assert!(!seed.is_empty());
        for entry in seed {
            let app_id = entry["appId"].as_str().expect("seed appId is a string");
            assert!(allowlist_is_seed(app_id), "seed {app_id} did not load");
        }
        assert!(!allowlist_is_seed("1"));
    }

    /// `SteamGame.isNative()` as `gameEligibility.ts` decides it (moved from the shell's opt-in read,
    /// which now calls this one copy).
    #[test]
    fn route_is_native_follows_the_bottle_eligibility_verdict() {
        let mac = |meta: Value| is_native(true, Some(&meta));
        // Any host but macOS is native, whatever the entry says.
        assert!(is_native(
            false,
            Some(&json!({ "mac_arch": "32", "forcedWindowsViaBottle": true }))
        ));
        // No entry, or an entry with nothing confirmed: native.
        assert!(is_native(true, None));
        assert!(mac(json!({})));
        // A never-captured entry's default is_mac_native false is ambiguous on its own (D-11).
        assert!(mac(json!({ "is_mac_native": false })));
        assert!(mac(
            json!({ "platformsCaptured": false, "is_mac_native": false })
        ));
        assert!(mac(
            json!({ "platformsCaptured": true, "is_mac_native": true })
        ));
        // Confirmed not native.
        assert!(!mac(
            json!({ "platformsCaptured": true, "is_mac_native": false })
        ));
        // MAC32-02: a confirmed 32-bit Mac build, whatever its platforms say.
        assert!(!mac(json!({ "mac_arch": "32", "is_mac_native": true })));
        assert!(mac(json!({ "mac_arch": "64" })));
        // D-17: a forced-Windows install committed to the Steam bottle.
        assert!(!mac(json!({ "forcedWindowsViaBottle": true })));
        // Strict equality: other types never re-route.
        assert!(mac(json!({ "forcedWindowsViaBottle": "true" })));
        assert!(mac(json!({ "mac_arch": 32 })));
        assert!(mac(
            json!({ "platformsCaptured": 1, "is_mac_native": false })
        ));
    }

    /// Quick 261204-9n7 (merged in 90.2-28): `isPathContainedIn` compares the first segment, so a folder
    /// named like `..x` is inside; the root itself and a sibling are not.
    #[test]
    fn a_folder_that_only_begins_with_two_dots_is_contained() {
        let root = Path::new("/b/steamapps/common");
        assert!(is_path_contained_in(
            root,
            Path::new("/b/steamapps/common/..x")
        ));
        assert!(is_path_contained_in(
            root,
            Path::new("/b/steamapps/common/..x/game")
        ));
        assert!(!is_path_contained_in(root, root));
        assert!(!is_path_contained_in(root, Path::new("/b/steamapps/other")));
    }
}
