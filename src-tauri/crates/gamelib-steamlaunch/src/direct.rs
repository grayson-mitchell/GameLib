//! The direct-launch verdict, its v4 cache, the launch without Steam and its early-exit report (90.2-12,
//! STM-02, ruling 6). The Mac-native arm is here; the arms for a game installed on Windows or Linux (the
//! Windows exe, a native Linux build, a Windows game under Proton) are in [`crate::installed`] and share the
//! cache, the statuses, the follow, the notices and the scripts (quick 261229-vij).
//!
//! The Mac arms are ported line for line from the TypeScript they replace:
//!
//! | TypeScript | Rust |
//! | --- | --- |
//! | `directLaunchVerdict.ts` `getDirectLaunchVerdict` / `readCached` / `computeMacNative` | [`direct_launch_verdict`] |
//! | `directLaunchVerdict.ts` `splitLaunchArguments`, `toView` | [`split_launch_arguments`], [`Verdict::to_view`] |
//! | `directLaunchProbes.ts` `resolveInput`, `pickLaunchEntry`, `isOffline`, `readPicsLaunchEntry` | [`resolve_input`], [`pick_launch_entry`], the PICS read |
//! | `launchWithoutSteam.ts` `launchWithoutSteam` | [`launch_without_steam`] |
//! | `launchWithoutSteam.ts` `launchMacNativeWithoutSteam` | [`launch_mac_native_without_steam`] |
//! | `directLaunchOutcome.ts` `reportDirectLaunchEarlyExit`, `pushDirectLaunchNotice` | [`report_early_exit`], [`push_notice`] |
//! | `noticeSeq.ts` `noticeSeq` | [`NoticeSeq::next`] |
//! | `machoSteamApi.ts`, `locateMachOBinary` | [`crate::macho`] |
//!
//! Ruling 6, as amended by 97-06 and 97.3-08. A title whose install lives in a bridge bottle is answered here
//! too, by [`bridge_direct_launch_verdict`] (`directLaunchVerdictCore.ts` `getBridgeDirectLaunchVerdict`,
//! `computeBridge`, `readCached`) over the [`BridgeProbes`] port; its production fill is
//! [`crate::prod::ProdBridgeProbes`]. [`verdict_and_input`] calls it live. The two arms share
//! one v4 cache reader ([`read_cached`]) and one store rule.
//!
//! Ports. What the verdict and the launch need that the frozen `ports.rs` has no port for is a narrow
//! trait here, bundled in the per-boot [`DirectHost`] the shell builds once (90.2-20), as `stop`'s
//! `StopHost` and `enrich`'s `Enricher` are: the anonymous PICS read ([`LaunchPics`]), the known-fix
//! `drm` field ([`KnownFixDrm`]), the stored Steam bottle name ([`SteamBottle`]) and the tracked game run
//! ([`DirectGames`]). [`ProcSpawn::spawn_game`](crate::ports::ProcSpawn::spawn_game) cannot register a run
//! in gamelib-launch's tracked table and does not say whether a kill ended it, and the TS run did both
//! (Stop's `killTracked('steam-direct', appId)`, and `killedByUs` keeping a user Stop from reading as
//! "needs Steam"), so the run is [`DirectGames::start`]; its production form [`FunnelDirectGames`] spawns
//! through the funnel's game spawner (`SpawnClass::Game`) and registers the run under
//! [`STEAM_DIRECT_TRACK_RUNNER`].
//!
//! Recorded TS behaviours kept (D-18): a cached `steam-drm` verdict is honoured and every other cached "no"
//! is recomputed (so is a cached applies verdict whose binary is gone, 90.5-07); an `unknown` warning and an
//! empty buildid are never cached, except that the Windows and Linux arms keep an `unknown` about a script
//! (quick 261229-vij), which no check can read and which must still start offline. A cached record's members other than the verdict's own are dropped when
//! it is answered. A relative PICS `workingdir` is joined onto the install folder and used when it exists
//! inside it (90.5-07; the TS resolved it against the sidecar's cwd and always ran in the binary's folder).
//!
//! The early-exit notice (90.5-10, D-07, D-08, D-12). A game GameLib started itself that ends inside
//! [`DIRECT_LAUNCH_EARLY_EXIT_MS`] by an exit GameLib did not cause pushes [`NOTICE_EXIT_OFFER_PLAY`] when
//! nothing took the launch over and Steam never attached to the launched process (90.5-20: an attach means
//! the launch worked, so a quit the user made gets no offer), and
//! brings GameLib's window to the front with it (D-12 case (b), [`report_early_exit`]): the follow decides
//! (at the grace, or the window's end for a declared launcher) and calls the hook [`early_exit_hooks`] built;
//! with no follow it goes out at once. Two more hooks cover what takes the launch over (90.5-12): Steam's
//! claim (RunningAppID, or Steam's game log) pushes [`NOTICE_EXIT_STEAM_TOOK_OVER`] while Launch without
//! Steam is still on (D-12 case (a): no dialog and no raise, the game is running; the frontend turns the
//! setting off and shows a notice with Undo), and [`NOTICE_EXIT_RETRACT`] when it is already off and an offer
//! was shown; another process taking over pushes [`NOTICE_EXIT_RETRACT`] only for a shown offer. D-12
//! supersedes D-09 and the (a) half of D-07: there is no turn-off dialog, and the Rust writes no setting.
//! The bridge's own `direct-launch-needs-steam` toast is not this path and is unchanged.
//!
//! Nothing here writes, copies or emulates a steam_api file (DRM boundary). The launch sends no free
//! text to the frontend: the notice is a closed kind.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fixes;
use gamelib_knownfix::types::Runner;
use gamelib_launch::game::capture::{capture_file_labelled, create_capture, remove_capture};
use gamelib_launch::game::end::{wait_end, Ended, GameEnd};
use gamelib_launch::game::record::RecordMember;
use gamelib_launch::game::registry::RunIds;
use gamelib_launch::game::spawn::GameSpawn as FunnelGameSpawn;
use gamelib_launch::CancellationToken;
use gamelib_steambridge::ports::PeScans;
use gamelib_steambridge::session::ports::GameScripts;
use gamelib_steaminstall::bridge_facts::{
    bottle_steamapps_dir, bridge_bottle_name_for, find_bridge_install_bottle, sanitize_bottle_name,
};
use gamelib_steaminstall::location::{sanitize_installdir_from, InstalldirSource};
use serde_json::{json, Map, Value};

use crate::installed;
use crate::macho::{self, Links, Runnable};
use crate::ports::{GameStarted, LaunchCtx, LaunchStoreName, SpawnClass};
use crate::steam_log;
use crate::stop::{SteamLibraries, GAME_STATUS_UPDATE, STEAM_DIRECT_TRACK_RUNNER};
use crate::user_args;
use crate::watch::{self, FollowKind, Handoff, LauncherRoot, WatchHost, WatchOptions, WatchStatus};

/// The cache record version (`CACHE_VERSION`). v3 added the `libsteam_api.bundle` detection, v4 the
/// runnable-arch check; a record of any other version is a miss.
pub const CACHE_VERSION: u64 = 4;
/// A game launched without Steam that is gone sooner than this after it started, by an exit GameLib did
/// not cause and with Steam never attached to the launched process, probably needs the Steam app
/// (`DIRECT_LAUNCH_EARLY_EXIT_MS`).
pub const DIRECT_LAUNCH_EARLY_EXIT_MS: u64 = 15_000;
/// The anonymous connect bound (`STEAM_INSTALLDIR_CONNECT_TIMEOUT_MS`).
pub const PICS_CONNECT_TIMEOUT: Duration = Duration::from_millis(20_000);
/// The product-info read bound (`STEAM_PICS_TIMEOUT_MS`).
pub const PICS_READ_TIMEOUT: Duration = Duration::from_millis(25_000);
/// The Steam bottle when none is stored, or the stored name is not a plain one: the engine's one definition of the shared
/// bottle's name, re-exported under this name (96.3-06).
pub use gamelib_steambridge::bottle::guard::STEAM_BOTTLE_DEFAULT_NAME as DEFAULT_STEAM_BOTTLE;
/// The class a direct launch runs as: the game outlives GameLib.
pub const DIRECT_SPAWN_CLASS: SpawnClass = SpawnClass::Game;
/// The frame the in-app notice is sent on.
pub const STEAM_REQUEST_NOTICE: &str = "steamRequestNotice";
/// The poll crate's notice sequence op.
pub const NEXT_NOTICE_SEQ: &str = "steampoll_next_notice_seq";
/// The poll crate's ACF read op.
pub const ACF_READ_UPDATE: &str = "steampoll_acf_read_update";
/// The notice a start failure pushes.
pub const NOTICE_FAILED: &str = "direct-launch-failed";
/// The notice an early exit pushes when nothing took the launch over (90.5-10, D-07): the frontend offers
/// to play the game with Steam, and GameLib's main window is brought to the front with it (90.5-17, D-12
/// case (b)). Only a game GameLib started itself sends it; the bridge keeps its own
/// `direct-launch-needs-steam` toast (D-08).
pub const NOTICE_EXIT_OFFER_PLAY: &str = "direct-launch-exit-offer-play";
/// The notice a Steam claim pushes after an early exit while Launch without Steam is still on for the game
/// (90.5-17, D-12 case (a)): Steam started the game itself. It is not a dialog: the frontend closes a shown
/// offer for the game, turns the setting off for this game and shows a notice with Undo. Never the bridge's
/// (D-08). The Rust writes no setting: per-game settings are the sidecar's to write.
pub const NOTICE_EXIT_STEAM_TOOK_OVER: &str = "direct-launch-exit-steam-took-over";
/// The notice that withdraws an offer already shown (90.5-12, D-07 case (c), kept by D-12): another process
/// took the launch over, or Steam claimed it after the setting was already off. Pushed only when an offer
/// to play went out first; the frontend closes its dialog. It never raises GameLib.
pub const NOTICE_EXIT_RETRACT: &str = "direct-launch-exit-retract";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The verdict
// ---------------------------------------------------------------------------------------------

/// Which route a direct launch takes (`DirectLaunchKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectLaunchKind {
    MacNative,
    Bridge,
    /// The Windows game's exe, on Windows.
    Windows,
    /// The native build, on Linux.
    LinuxNative,
    /// The Windows game on Linux, in the prefix Steam made for it.
    Proton,
}

impl DirectLaunchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DirectLaunchKind::MacNative => "mac-native",
            DirectLaunchKind::Bridge => "bridge",
            DirectLaunchKind::Windows => "windows",
            DirectLaunchKind::LinuxNative => "linux-native",
            DirectLaunchKind::Proton => "proton",
        }
    }
}

/// What a launch without Steam may meet (`SteamDirectLaunchWarning`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// Nothing found that calls Steam.
    None,
    /// The game ships or loads the Steam API.
    SteamApi,
    /// The binary could not be read or found.
    Unknown,
}

impl Warning {
    pub fn as_str(self) -> &'static str {
        match self {
            Warning::None => "none",
            Warning::SteamApi => "steam-api",
            Warning::Unknown => "unknown",
        }
    }
}

/// Why a launch without Steam does not apply (`VerdictUnavailableReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    HostUnsupported,
    RouteUnsupported,
    NotInstalled,
    SteamDrm,
    MacArchUnsupported,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::HostUnsupported => "host-unsupported",
            Reason::RouteUnsupported => "route-unsupported",
            Reason::NotInstalled => "not-installed",
            Reason::SteamDrm => "steam-drm",
            Reason::MacArchUnsupported => "mac-arch-unsupported",
        }
    }
}

/// What a launch without Steam runs (`DirectLaunchPlan`): the binary, the PICS arguments and the PICS
/// working folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchPlan {
    pub binary_path: Option<String>,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
}

impl LaunchPlan {
    /// The TS shape: `binaryPath` and `workingDir` only when present.
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        if let Some(binary) = &self.binary_path {
            out.insert("binaryPath".into(), json!(binary));
        }
        out.insert("args".into(), json!(self.args));
        if let Some(dir) = &self.working_dir {
            out.insert("workingDir".into(), json!(dir));
        }
        Value::Object(out)
    }
}

/// A computed verdict (`DirectLaunchVerdict`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Applies {
        kind: DirectLaunchKind,
        warning: Warning,
        launch: LaunchPlan,
    },
    No(Reason),
}

impl Verdict {
    /// The TS shape, as cached and as the frontend's view is cut from.
    pub fn to_json(&self) -> Value {
        match self {
            Verdict::Applies {
                kind,
                warning,
                launch,
            } => json!({
                "applies": true,
                "kind": kind.as_str(),
                "warning": warning.as_str(),
                "launch": launch.to_json(),
            }),
            Verdict::No(reason) => json!({ "applies": false, "reason": reason.as_str() }),
        }
    }

    /// `toView`: the verdict without its launch plan (`SteamDirectLaunchView`).
    pub fn to_view(&self) -> Value {
        match self {
            Verdict::Applies { kind, warning, .. } => json!({
                "applies": true,
                "kind": kind.as_str(),
                "warning": warning.as_str(),
            }),
            Verdict::No(reason) => json!({ "applies": false, "reason": reason.as_str() }),
        }
    }
}

/// A title installed in a bridge bottle: the `DirectLaunchInput` [`bridge_direct_launch_verdict`] computes
/// its verdict from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeInstall {
    pub app_id: String,
    pub host: String,
    /// The game's own folder, `<bridge steamapps>/common/<installdir>` (D-10(a)). `""` is no install path.
    pub install_path: String,
    /// The bridge ACF's buildid, `""` when it has none.
    pub buildid: String,
}

impl BridgeInstall {
    /// The TS `DirectLaunchInput` of the bridge arm.
    pub fn to_json(&self) -> Value {
        json!({
            "appId": self.app_id,
            "host": self.host,
            "kind": DirectLaunchKind::Bridge.as_str(),
            "installPath": self.install_path,
            "buildid": self.buildid,
        })
    }
}

/// What [`direct_launch_verdict`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectLaunchVerdict {
    /// The verdict, answered here (every host, route and install reason, and every arm but the bridge's).
    Answered(Verdict),
}

/// Where an install lives (`DirectLaunchInput`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectLaunchInput {
    pub app_id: String,
    /// `darwin`, `linux` or `win32`.
    pub host: String,
    pub kind: Option<DirectLaunchKind>,
    pub install_path: Option<String>,
    /// The ACF's buildid, `""` when there is none.
    pub buildid: String,
}

/// What the PE probes found of the Steam DRM on a bridge launch exe (`'steamstub' | 'ceg' | 'none'`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeDrm {
    /// A SteamStub `.bind` section.
    Steamstub,
    /// CEG markers.
    Ceg,
    /// Neither.
    None,
}

/// What the import scan found of an exe's Steam API (`'none' | 'steam-api' | 'error'`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeImports {
    /// The exe imports no `steam_api(64).dll`.
    None,
    /// It imports one.
    SteamApi,
    /// The scan could not say.
    Error,
}

/// The probes the bridge arm reads (`DirectLaunchBridgeProbes`): the shared known-fix and launch-entry reads
/// and the bridge-only PE probes. Production fill: [`crate::prod::ProdBridgeProbes`]. Every probe only reads
/// (DRM boundary), and a probe that cannot tell answers its "unknown" value, never fails.
pub trait BridgeProbes: Send + Sync {
    /// `knownFixCeg`: the title's known fix says `drm: "ceg"` (a read failure is "no").
    fn known_fix_ceg(&self) -> bool;
    /// `readLaunchEntry`: the PICS launch entry for `os` (`"windows"` here), `None` for no entry.
    fn read_launch_entry(&self, os: &str) -> Option<LaunchEntry>;
    /// `resolveBridgeExe`: the launch exe inside the bridge bottle, `None` when it cannot be resolved.
    fn resolve_bridge_exe(&self) -> Option<PathBuf>;
    /// `peDrm`: `None` when the exe could not be read or parsed (cannot tell).
    fn pe_drm(&self, exe: &Path) -> Option<PeDrm>;
    /// `peImports`.
    fn pe_imports(&self, exe: &Path) -> PeImports;
    /// `peSteamApiDlls`: how many `steam_api(64).dll` the install tree holds beside, and for an Unreal
    /// layout under, the exe.
    fn pe_steam_api_dlls(&self, exe: &Path) -> usize;
}

// ---------------------------------------------------------------------------------------------
// The narrow ports and the per-boot host
// ---------------------------------------------------------------------------------------------

/// The anonymous PICS read the launch entry comes from (`anonymousClient.get('launch-target')`, then
/// `getProductInfo([appId], [], true)`).
pub trait LaunchPics: Send + Sync + 'static {
    /// `Ok(None)` when there is no anonymous client; `Ok(Some(reply))` the product-info reply
    /// (`{apps: {<appId>: {missingToken, appinfo}}}`); `Err` when the connect or the read failed or ran
    /// past its bound.
    fn launch_product_info(&self, app_id: u32) -> Result<Option<Value>, String>;
}

/// The known-fix catalogue's `drm` field for a Steam app (`readKnownFixes(...)?.drm`). `Err` when the
/// catalogue cannot be read.
pub trait KnownFixDrm: Send + Sync + 'static {
    fn drm(&self, app_id: &str) -> Result<Option<Value>, String>;
}

/// The stored Steam bottle name (`wineCrossoverBottle` of the Steam config row), `None` when none is
/// stored. A name that is not a plain one is replaced by [`DEFAULT_STEAM_BOTTLE`] before any path is
/// built from it.
pub trait SteamBottle: Send + Sync + 'static {
    fn stored_name(&self) -> Option<String>;
}

/// A launch without Steam to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectRun {
    pub app_id: String,
    /// `argv[0]` is the program: the game's binary, or what runs it.
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    /// `None` is the shell's environment as it is. `Some` drops the inherited Steam ids and compatibility
    /// variables, then adds these ([`child_env`]).
    pub env: Option<Vec<(String, String)>>,
    /// When the run is over.
    pub end: GameEnd,
}

/// How a started direct run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectExit {
    pub code: Option<i32>,
    /// A kill through the tracked table (Stop, the quit's kill-all) ended it (`killedByUs`).
    pub killed_by_us: bool,
}

/// Called once when a started run's leader has exited.
pub type OnDirectExit = Box<dyn FnOnce(DirectExit) + Send + 'static>;

/// The run of every game GameLib starts itself without Steam but a bridged one (Mac-native, Windows, native
/// Linux, Proton): the launch funnel's tracked game run (`runner.run(binary, args, { track: { runner: 'steam-direct',
/// key: appId }, timeout: { none }, resolveOn: 'exit' })`).
pub trait DirectGames: Send + Sync + 'static {
    /// Starts `run` as [`DIRECT_SPAWN_CLASS`], tracked under [`STEAM_DIRECT_TRACK_RUNNER`] keyed by its
    /// appId, with no timeout, and calls `on_exit` once its leader has exited. Never called when
    /// GameLib is going away first (the game keeps running). `Err` is a spawn failure.
    fn start(
        &self,
        ctx: &LaunchCtx,
        run: DirectRun,
        on_exit: OnDirectExit,
    ) -> Result<GameStarted, String>;
}

/// The highest notice seq handed out this boot (`steamInstallRuntime.noticeSeq`), for the fallback when
/// the poll crate cannot be asked.
#[derive(Debug, Default)]
pub struct NoticeSeq {
    last: Mutex<f64>,
}

impl NoticeSeq {
    pub fn new() -> NoticeSeq {
        NoticeSeq::default()
    }

    /// `noticeSeq`: the poll crate's next seq, or the midpoint between the highest seq seen and the next
    /// integer when it cannot answer (newer than every seq handed out here, never equal to or ahead of
    /// the next one Rust issues). Never fails.
    pub fn next(&self, ctx: &LaunchCtx, app_id: &str) -> Value {
        let answer = ctx.poll.op(NEXT_NOTICE_SEQ, Value::Null);
        let mut last = locked(&self.last);
        match answer {
            Ok(Value::Number(seq)) if seq.as_f64().is_some_and(f64::is_finite) => {
                *last = last.max(seq.as_f64().unwrap_or(0.0));
                Value::Number(seq)
            }
            other => {
                let fallback = (*last + last.floor() + 1.0) / 2.0;
                let why = match other {
                    Ok(v) => format!("non-numeric notice seq {v}"),
                    Err(e) => e,
                };
                log::warn!(
                    "SteamGame: notice seq read failed for appId {app_id}, using local seq {fallback}: {why}"
                );
                *last = fallback;
                json!(fallback)
            }
        }
    }
}

/// One boot's direct-launch state and narrow ports. The shell builds one (90.2-20) and hands it to every
/// verdict and launch with the [`LaunchCtx`].
pub struct DirectHost {
    pub pics: Arc<dyn LaunchPics>,
    pub known_fix: Arc<dyn KnownFixDrm>,
    pub steam_bottle: Arc<dyn SteamBottle>,
    pub games: Arc<dyn DirectGames>,
    pub notice_seq: Arc<NoticeSeq>,
    /// What follows a game that handed off after its leader exited (90.2-34). [`Hosts::assemble`]
    /// (crate::ctx::Hosts::assemble) fills it from the one per-boot [`WatchHost`], so Stop's registry is
    /// the follow's; `None` keeps the old end (`done` at the leader's exit).
    pub follow: Option<FollowHost>,
    /// The bridge verdict (97.3-08): the verdict of a bridge install, computed in process. `None` answers a
    /// bridge install `route-unsupported` with a warn line (a host the shell did not wire; never production).
    pub bridge: Option<Arc<dyn BridgeVerdicts>>,
    /// The game's before and after scripts (quick 261229-txd): run here for a launch GameLib starts itself (on
    /// macOS, Windows or Linux), by the bridge session for a bridge install.
    pub scripts: Arc<dyn GameScripts>,
    /// The PE scans a Windows build is judged with (quick 261229-vij). Production: `InProcessScans`.
    pub pe_scans: Arc<dyn PeScans>,
    /// The Steam libraries, the instance Stop reads: where a compatibility tool may be installed.
    pub libraries: Arc<dyn SteamLibraries>,
}

/// Runs the before script from the plain thread a launch runs on, and waits for it. `false` ends the launch.
/// `prefix` is the Wine prefix the game runs in, when it runs in one.
fn run_before_script(host: &DirectHost, app_id: &str, prefix: Option<PathBuf>) -> bool {
    let run = host.scripts.before(app_id, prefix);
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(run),
        Err(_) => {
            log::warn!("launch without Steam: appId {app_id}: no runtime for the before script");
            false
        }
    }
}

/// The bridge arm's verdict over one install (97.3-08, D-13): [`bridge_direct_launch_verdict`] over the
/// [`BridgeProbes`] of that install. Production: [`crate::prod::ProdBridgeVerdicts`], built over
/// [`crate::prod::ProdBridgeProbes`] and the installed bridge head's context. Reads only (DRM boundary).
pub trait BridgeVerdicts: Send + Sync {
    fn verdict(&self, ctx: &LaunchCtx, install: &BridgeInstall) -> Verdict;
}

/// The watch host a direct launch's follow runs over, and its options (90.2-34).
#[derive(Clone)]
pub struct FollowHost {
    pub watch: WatchHost,
    pub options: WatchOptions,
}

// ---------------------------------------------------------------------------------------------
// The input (`resolveInput`)
// ---------------------------------------------------------------------------------------------

pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `isBottleEligible`: on a Mac, a confirmed-32-bit build, a captured not-native title, or a title an
/// earlier install forced into the Steam bottle.
fn bottle_eligible(ctx: &LaunchCtx, app_id: &str) -> bool {
    if ctx.platform != "darwin" {
        return false;
    }
    let Some(meta) = ctx.owner.metadata(app_id) else {
        return false;
    };
    meta.get("mac_arch").and_then(Value::as_str) == Some("32")
        || (meta.get("platformsCaptured") == Some(&Value::Bool(true))
            && meta.get("is_mac_native") == Some(&Value::Bool(false)))
        || meta.get("forcedWindowsViaBottle") == Some(&Value::Bool(true))
}

/// The Steam bottle's name: the stored one when it is plain, else the default.
fn steam_bottle_name(host: &DirectHost) -> String {
    host.steam_bottle
        .stored_name()
        .filter(|name| sanitize_bottle_name(name) == Some(name.as_str()))
        .unwrap_or_else(|| DEFAULT_STEAM_BOTTLE.to_string())
}

/// `readAcfUpdateState(appId, source)`'s buildid: `""` for a non-numeric appId, no `defaultSteamPath`,
/// an absent manifest or a failed read.
pub(crate) fn acf_buildid(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    source: &str,
) -> String {
    if !is_digits(app_id) {
        return String::new();
    }
    let Some(steam_root) = ctx
        .store
        .global_settings()
        .and_then(|s| s.get("defaultSteamPath")?.as_str().map(str::to_string))
    else {
        return String::new();
    };
    let home = ctx.paths.home.as_path();
    let bridge = find_bridge_install_bottle(home, app_id)
        .or_else(|| bridge_bottle_name_for(app_id))
        .map(|name| path_text(&bottle_steamapps_dir(home, &name)));
    let roots = json!({
        "steamRoot": steam_root.replace('\'', ""),
        "bottleSteamappsRoot": path_text(&bottle_steamapps_dir(home, &steam_bottle_name(host))),
        "bridgeSteamappsRoot": bridge,
    });
    let args = json!({ "roots": roots, "appId": app_id, "source": source });
    match ctx.poll.op(ACF_READ_UPDATE, args) {
        Ok(fields) => fields
            .get("buildid")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        Err(_) => String::new(),
    }
}

/// The largest bridge appmanifest read for its `installdir` (`gamelib_steamfiles` `ACF_MAX_BYTES`).
const BRIDGE_ACF_MAX_BYTES: u64 = gamelib_steamfiles::acf::ACF_MAX_BYTES as u64;

/// D-10(a): the game's own folder in a bridge bottle, `<steamapps>/common/<installdir>`, with the
/// `installdir` the bottle's appmanifest names, refused when it is not one plain folder name (the install
/// crate's ACF denylist). `None` when the manifest is absent, does not parse or has no `installdir`: the
/// title then has no install path and is `not-installed`. Read only; the TypeScript carried
/// `<steamapps>/common` itself, which no game folder is.
fn bridge_game_folder(ctx: &LaunchCtx, steamapps: &Path, app_id: &str) -> Option<String> {
    let manifest = steamapps.join(format!("appmanifest_{app_id}.acf"));
    let bytes = ctx.files.read(&manifest, BRIDGE_ACF_MAX_BYTES).ok()?;
    let installdir = gamelib_steamfiles::acf::read_acf_bytes(&bytes)
        .record?
        .installdir
        .filter(|dir| !dir.trim().is_empty())?;
    match sanitize_installdir_from(InstalldirSource::Acf, Some(&installdir), app_id, steamapps) {
        Ok(dir) => Some(path_text(&steamapps.join("common").join(dir))),
        Err(_) => {
            log::warn!("direct-launch: rejected an unsafe bridge installdir for appId {app_id}");
            None
        }
    }
}

/// `resolveInput`: where this install lives, in `launch()`'s location order (a bridge bottle first,
/// then a native install of a title that is not bottle-eligible), and its ACF buildid.
pub fn resolve_input(ctx: &LaunchCtx, host: &DirectHost, app_id: &str) -> DirectLaunchInput {
    let home = ctx.paths.home.as_path();
    let mut kind = None;
    let mut install_path = None;
    if let Some(bottle) = find_bridge_install_bottle(home, app_id) {
        kind = Some(DirectLaunchKind::Bridge);
        install_path = bridge_game_folder(ctx, &bottle_steamapps_dir(home, &bottle), app_id);
    } else if !bottle_eligible(ctx, app_id) {
        if let Some(entry) = ctx.owner.entry(app_id) {
            let path = entry
                .pointer("/install/install_path")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty());
            if let (true, Some(path)) = (truthy(entry.get("is_installed")), path) {
                kind = Some(DirectLaunchKind::MacNative);
                install_path = Some(path.to_string());
            }
        }
    }
    let buildid = kind.map_or_else(String::new, |kind| {
        let source = if kind == DirectLaunchKind::Bridge {
            "bridge"
        } else {
            "native"
        };
        acf_buildid(ctx, host, app_id, source)
    });
    DirectLaunchInput {
        app_id: app_id.to_string(),
        host: ctx.platform.to_string(),
        kind,
        install_path,
        buildid,
    }
}

// ---------------------------------------------------------------------------------------------
// The PICS launch entry
// ---------------------------------------------------------------------------------------------

/// One PICS launch entry (`LaunchEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchEntry {
    pub executable: String,
    pub arguments: String,
    pub workingdir: Option<String>,
}

/// `Object.values` order: array-index keys ascending, then the other keys in the map's order.
fn js_values(obj: &Map<String, Value>) -> Vec<&Value> {
    let index = |k: &str| -> Option<u32> {
        let canonical = k == "0" || (!k.starts_with('0') && is_digits(k));
        canonical.then(|| k.parse::<u32>().ok()).flatten()
    };
    let mut indexed: Vec<(u32, &Value)> = obj
        .iter()
        .filter_map(|(k, v)| Some((index(k)?, v)))
        .collect();
    indexed.sort_by_key(|(i, _)| *i);
    let rest = obj
        .iter()
        .filter(|(k, _)| index(k).is_none())
        .map(|(_, v)| v);
    indexed.into_iter().map(|(_, v)| v).chain(rest).collect()
}

/// `pickLaunchEntry`: the first entry tagged for `os`, else the first untagged one that fits it (any
/// for `windows`, a `.app` for `macos`).
pub fn pick_launch_entry(appinfo: &Value, os: &str) -> Option<LaunchEntry> {
    let launch = appinfo.pointer("/config/launch")?;
    let values: Vec<&Value> = match launch {
        Value::Object(map) => js_values(map),
        Value::Array(items) => items.iter().collect(),
        _ => Vec::new(),
    };
    let entries: Vec<(&Value, &str)> = values
        .into_iter()
        .filter_map(|e| {
            let exe = e.get("executable")?.as_str()?;
            (!exe.is_empty()).then_some((e, exe))
        })
        .collect();
    let (picked, executable) = entries
        .iter()
        .find(|(e, _)| os_tags(e).iter().any(|t| t == os))
        .or_else(|| {
            entries.iter().find(|(e, exe)| {
                os_tags(e).is_empty() && (os == "windows" || exe.ends_with(".app"))
            })
        })?;
    Some(launch_entry_of(picked, executable))
}

/// The systems a launch entry is tagged for (`config.oslist`, split on commas), none when it has no tag.
pub(crate) fn os_tags(entry: &Value) -> Vec<String> {
    match entry.pointer("/config/oslist").and_then(Value::as_str) {
        Some(list) if !list.is_empty() => list.split(',').map(|t| t.trim().to_string()).collect(),
        _ => Vec::new(),
    }
}

/// The picked PICS entry as GameLib reads it.
pub(crate) fn launch_entry_of(picked: &Value, executable: &str) -> LaunchEntry {
    LaunchEntry {
        executable: executable.to_string(),
        arguments: picked
            .get("arguments")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        workingdir: picked
            .get("workingdir")
            .and_then(Value::as_str)
            .filter(|w| !w.is_empty())
            .map(str::to_string),
    }
}

/// `isPublicOnlyEntry`: an entry PICS answered without the app's access token.
fn is_public_only(entry: &Value) -> bool {
    if !entry.is_object() {
        return false;
    }
    if entry.get("missingToken") == Some(&Value::Bool(true)) {
        return true;
    }
    match entry.get("appinfo").and_then(|a| a.as_object()) {
        Some(appinfo) => match appinfo.get("public_only") {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64() == Some(1.0),
            Some(Value::String(s)) => s == "1",
            _ => false,
        },
        None => false,
    }
}

/// `readPicsLaunchEntry`: the launch entry for `os` from the anonymous PICS read, `None` offline, with no
/// anonymous client, for no or a public-only entry, or when the read failed (logged).
fn read_pics_launch_entry(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    os: &str,
) -> Option<LaunchEntry> {
    read_launch_entry(host.pics.as_ref(), ctx.network.offline(), app_id, os)
}

/// [`read_pics_launch_entry`] over the ports it needs: the PICS read and whether the network is offline.
/// The bridge arm's [`crate::prod::ProdBridgeProbes`] reads the launch entry through this too.
pub fn read_launch_entry(
    pics: &dyn LaunchPics,
    offline: bool,
    app_id: &str,
    os: &str,
) -> Option<LaunchEntry> {
    pick_launch_entry(&read_launch_appinfo(pics, offline, app_id)?, os)
}

/// The one bounded PICS read behind [`read_launch_entry`], for a caller that asks it for more than one system:
/// the app's `appinfo` (`Null` when the reply has none), `None` offline, with no anonymous client, for no or a
/// public-only entry, or when the read failed (logged).
pub(crate) fn read_launch_appinfo(
    pics: &dyn LaunchPics,
    offline: bool,
    app_id: &str,
) -> Option<Value> {
    if offline {
        return None;
    }
    let Ok(app) = app_id.parse::<u32>() else {
        log::warn!("direct-launch: PICS launch read failed for appId {app_id}: not a Steam appId");
        return None;
    };
    let reply = match pics.launch_product_info(app) {
        Ok(reply) => reply?,
        Err(e) => {
            log::warn!("direct-launch: PICS launch read failed for appId {app_id}: {e}");
            return None;
        }
    };
    let entry = reply.get("apps")?.get(app.to_string())?;
    if is_public_only(entry) {
        return None;
    }
    Some(entry.get("appinfo").cloned().unwrap_or(Value::Null))
}

/// `knownFixSaysCeg`: a read failure is "no" (logged).
pub fn known_fix_says_ceg(known_fix: &dyn KnownFixDrm, app_id: &str) -> bool {
    match known_fix.drm(app_id) {
        Ok(drm) => drm.as_ref().and_then(Value::as_str) == Some("ceg"),
        Err(e) => {
            log::warn!(
                "Steam: could not read known fixes for appId {app_id} while checking drm: {e}"
            );
            false
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The Mac-native arm (`computeMacNative`)
// ---------------------------------------------------------------------------------------------

pub use gamelib_steambridge::launch_exe::split_launch_arguments;

/// `computeMacNative`: the known-fix CEG flag, then the PICS entry, the binary, whether this Mac can run
/// it, the shipped Steam API files and the binary's own links.
fn compute_mac_native(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    install_path: &str,
) -> Verdict {
    if known_fix_says_ceg(host.known_fix.as_ref(), app_id) {
        return Verdict::No(Reason::SteamDrm);
    }
    let entry = read_pics_launch_entry(ctx, host, app_id, "macos");
    let install = Path::new(install_path);
    let binary = macho::locate_macho_binary(
        ctx.files.as_ref(),
        install,
        entry.as_ref().map(|e| e.executable.as_str()),
    );
    let args = split_launch_arguments(entry.as_ref().map_or("", |e| e.arguments.as_str()));
    let working_dir = entry.and_then(|e| e.workingdir);
    let Some(binary) = binary else {
        return Verdict::Applies {
            kind: DirectLaunchKind::MacNative,
            warning: Warning::Unknown,
            launch: LaunchPlan {
                binary_path: None,
                args,
                working_dir,
            },
        };
    };
    if macho::runnable_here(ctx.files.as_ref(), &binary, ctx.arch) == Runnable::No {
        return Verdict::No(Reason::MacArchUnsupported);
    }
    let warning = if !macho::find_mac_steam_api_files(ctx.files.as_ref(), install).is_empty() {
        Warning::SteamApi
    } else {
        match macho::links_steam_api(ctx.files.as_ref(), &binary) {
            Links::Links => Warning::SteamApi,
            Links::Unreadable => Warning::Unknown,
            Links::Clean => Warning::None,
        }
    };
    Verdict::Applies {
        kind: DirectLaunchKind::MacNative,
        warning,
        launch: LaunchPlan {
            binary_path: Some(path_text(&binary)),
            args,
            working_dir,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// The v4 cache (`readCached` and the write)
// ---------------------------------------------------------------------------------------------

/// A cached verdict as the TS validated it: an `applies` one only with a `none` or `steam-api` warning,
/// this kind and a well-formed launch plan; a "no" only for `steam-drm`. The Windows and Linux kinds also
/// answer `unknown`, which [`log_and_store`] keeps only for a script.
fn verdict_from_cache(v: &Value, kind: DirectLaunchKind) -> Option<Verdict> {
    let v = v.as_object()?;
    match v.get("applies")? {
        Value::Bool(true) => {
            let warning = match v.get("warning")?.as_str()? {
                "none" => Warning::None,
                "steam-api" => Warning::SteamApi,
                "unknown"
                    if matches!(
                        kind,
                        DirectLaunchKind::Windows
                            | DirectLaunchKind::LinuxNative
                            | DirectLaunchKind::Proton
                    ) =>
                {
                    Warning::Unknown
                }
                _ => return None,
            };
            if v.get("kind")?.as_str()? != kind.as_str() {
                return None;
            }
            let launch = v.get("launch")?.as_object()?;
            let args = launch
                .get("args")?
                .as_array()?
                .iter()
                .map(|a| a.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?;
            let optional = |key: &str| -> Result<Option<String>, ()> {
                match launch.get(key) {
                    None => Ok(None),
                    Some(Value::String(s)) => Ok(Some(s.clone())),
                    Some(_) => Err(()),
                }
            };
            let binary_path = optional("binaryPath").ok()?;
            let working_dir = optional("workingDir").ok()?;
            Some(Verdict::Applies {
                kind,
                warning,
                launch: LaunchPlan {
                    binary_path,
                    args,
                    working_dir,
                },
            })
        }
        Value::Bool(false) => {
            (v.get("reason")?.as_str()? == "steam-drm").then_some(Verdict::No(Reason::SteamDrm))
        }
        _ => None,
    }
}

/// `readCached`: the record for this appId when it is version 4 and was computed for this kind, install
/// folder and buildid. One reader for every arm (T-97-12): a record is answered only for the same kind,
/// install path and buildid, and only a `steam-drm` "no" is honoured. It does not look at the disk: a caller
/// that launches the binary itself recomputes a hit whose binary is gone ([`cached_binary_is_gone`]).
pub(crate) fn read_cached(
    ctx: &LaunchCtx,
    app_id: &str,
    buildid: &str,
    install_path: &str,
    kind: DirectLaunchKind,
) -> Option<Verdict> {
    let rec = ctx
        .store
        .get(LaunchStoreName::DirectLaunchVerdict, app_id)?;
    let rec = rec.as_object()?;
    if rec.get("v")?.as_u64()? != CACHE_VERSION {
        return None;
    }
    if rec.get("kind")?.as_str()? != kind.as_str()
        || rec.get("installPath")?.as_str()? != install_path
        || rec.get("buildid")?.as_str()? != buildid
    {
        return None;
    }
    verdict_from_cache(rec.get("verdict")?, kind)
}

/// Whether `binary` is positively a script of a Windows or Linux game: a `#!` file natively, a batch file for
/// Windows or Proton. An exe that cannot be read or is no PE is not one. Never for the Mac or bridge arm.
fn is_script(ctx: &LaunchCtx, kind: DirectLaunchKind, binary: &str) -> bool {
    match kind {
        DirectLaunchKind::LinuxNative => ctx
            .files
            .read_range(Path::new(binary), 0, 2)
            .is_ok_and(|head| head == b"#!"),
        DirectLaunchKind::Windows | DirectLaunchKind::Proton => {
            let lower = binary.to_ascii_lowercase();
            lower.ends_with(".bat") || lower.ends_with(".cmd")
        }
        DirectLaunchKind::MacNative | DirectLaunchKind::Bridge => false,
    }
}

/// The log line and the store rule every arm shares (`getDirectLaunchVerdict`'s tail): the recompute is
/// logged, and a verdict is stored only when the buildid is known and the verdict is neither an `unknown`
/// warning (unless it is about a script, [`is_script`]) nor `route-unsupported`, nor on Linux `steam-drm`. A store failure is logged and never fails the
/// verdict.
pub(crate) fn log_and_store(
    ctx: &LaunchCtx,
    app_id: &str,
    kind: DirectLaunchKind,
    install_path: &str,
    buildid: &str,
    verdict: &Verdict,
    computed_at: i64,
) {
    let shown = match verdict {
        Verdict::Applies { warning, .. } => format!("applies (warning {})", warning.as_str()),
        Verdict::No(reason) => reason.as_str().to_string(),
    };
    let known = if buildid.is_empty() {
        "unknown"
    } else {
        buildid
    };
    log::info!(
        "direct-launch verdict for appId {app_id} recomputed ({}, buildid {known}): {shown}",
        kind.as_str()
    );
    let cacheable = match verdict {
        Verdict::Applies {
            kind,
            warning: Warning::Unknown,
            launch,
        } => launch
            .binary_path
            .as_deref()
            .is_some_and(|binary| is_script(ctx, *kind, binary)),
        Verdict::Applies { .. } => true,
        Verdict::No(Reason::RouteUnsupported) => false,
        // On Linux the record names no file, and Steam keeps the buildid when a game is switched between its
        // Linux and Windows build, so a stored "no" could outlive the build it was about.
        Verdict::No(Reason::SteamDrm) => ctx.platform != "linux",
        Verdict::No(_) => true,
    };
    if !buildid.is_empty() && cacheable {
        let record = json!({
            "v": CACHE_VERSION,
            "kind": kind.as_str(),
            "installPath": install_path,
            "buildid": buildid,
            "verdict": verdict.to_json(),
            "computedAt": computed_at,
        });
        if let Err(e) = ctx
            .store
            .set(LaunchStoreName::DirectLaunchVerdict, app_id, record)
        {
            log::warn!("direct-launch verdict for appId {app_id} not cached: {e}");
        }
    }
}

/// Whether a cached applies verdict names a launch binary that no longer stats (90.5-07). A verdict without a
/// binary path, and every "no", has nothing to check.
pub(crate) fn cached_binary_is_gone(ctx: &LaunchCtx, cached: &Verdict) -> bool {
    let Verdict::Applies { launch, .. } = cached else {
        return false;
    };
    launch
        .binary_path
        .as_deref()
        .is_some_and(|binary| ctx.files.stat(Path::new(binary)).is_none())
}

/// The verdict and the input it was computed from.
///
/// The host check is first: Windows and Linux have their own arm ([`crate::installed`]), and a host that is
/// none of those nor macOS answers `host-unsupported` with a bare input, without resolving the install or
/// reading its ACF.
fn verdict_and_input(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
) -> (DirectLaunchInput, DirectLaunchVerdict) {
    let answered = |reason| DirectLaunchVerdict::Answered(Verdict::No(reason));
    if ctx.platform == "win32" || ctx.platform == "linux" {
        return installed::verdict(ctx, host, app_id);
    }
    if ctx.platform != "darwin" {
        let input = DirectLaunchInput {
            app_id: app_id.to_string(),
            host: ctx.platform.to_string(),
            kind: None,
            install_path: None,
            buildid: String::new(),
        };
        return (input, answered(Reason::HostUnsupported));
    }
    let input = resolve_input(ctx, host, app_id);
    let Some(kind) = input.kind else {
        return (input, answered(Reason::RouteUnsupported));
    };
    let Some(install_path) = input.install_path.clone().filter(|p| !p.is_empty()) else {
        return (input, answered(Reason::NotInstalled));
    };
    if kind == DirectLaunchKind::Bridge {
        let install = BridgeInstall {
            app_id: input.app_id.clone(),
            host: input.host.clone(),
            install_path,
            buildid: input.buildid.clone(),
        };
        // 97.3-08 (D-13): the verdict of a bridge install is computed here, never handed back to the router.
        let verdict = match &host.bridge {
            Some(bridge) => bridge.verdict(ctx, &install),
            None => {
                log::warn!(
                    "direct-launch: no bridge verdict is wired; appId {app_id} answers route-unsupported"
                );
                Verdict::No(Reason::RouteUnsupported)
            }
        };
        return (input, DirectLaunchVerdict::Answered(verdict));
    }
    if let Some(cached) = read_cached(ctx, &input.app_id, &input.buildid, &install_path, kind) {
        if cached_binary_is_gone(ctx, &cached) {
            // 90.5-07 (todo 19): an applies verdict whose binary no longer exists would only fail at the
            // launch, so it is recomputed. The path is never logged.
            log::info!(
                "cached direct-launch verdict for appId {app_id} names a binary that is gone; recomputing"
            );
        } else {
            return (input, DirectLaunchVerdict::Answered(cached));
        }
    }

    let verdict = compute_mac_native(ctx, host, app_id, &install_path);
    log_and_store(
        ctx,
        app_id,
        kind,
        &install_path,
        &input.buildid,
        &verdict,
        i64::try_from(ctx.clock.now_ms()).unwrap_or(i64::MAX),
    );
    (input, DirectLaunchVerdict::Answered(verdict))
}

// ---------------------------------------------------------------------------------------------
// The bridge arm (`computeBridge`, `getBridgeDirectLaunchVerdict`)
// ---------------------------------------------------------------------------------------------

/// `computeBridge`: the known-fix CEG flag, the Windows launch entry's arguments, the launch exe, then what
/// the exe says ([`judge_exe`]). Steam DRM is the only result that makes the setting not apply; an exe or PE
/// the probes could not read applies with the `unknown` warning. `running` names the probe being asked, for
/// the caller's line about one that panicked.
fn compute_bridge(probes: &dyn BridgeProbes, running: &Cell<&'static str>) -> Verdict {
    running.set("known_fix_ceg");
    if probes.known_fix_ceg() {
        return Verdict::No(Reason::SteamDrm);
    }
    running.set("read_launch_entry");
    let entry = probes.read_launch_entry("windows");
    let launch = LaunchPlan {
        binary_path: None,
        args: split_launch_arguments(entry.as_ref().map_or("", |e| e.arguments.as_str())),
        working_dir: None,
    };
    let yes = |warning| Verdict::Applies {
        kind: DirectLaunchKind::Bridge,
        warning,
        launch: launch.clone(),
    };
    running.set("resolve_bridge_exe");
    let Some(exe) = probes.resolve_bridge_exe() else {
        return yes(Warning::Unknown);
    };
    match judge_exe(probes, &exe, running) {
        None => Verdict::No(Reason::SteamDrm),
        Some(warning) => yes(warning),
    }
}

/// What a Windows exe and its folder say, the same rules on every host (D-05): its Steam DRM, its Steam API
/// imports and the runtime-loaded Steam API files. `None` is Steam DRM, else the warning.
pub(crate) fn judge_exe(
    probes: &dyn BridgeProbes,
    exe: &Path,
    running: &Cell<&'static str>,
) -> Option<Warning> {
    running.set("pe_drm");
    match probes.pe_drm(exe) {
        None => return Some(Warning::Unknown),
        Some(PeDrm::Steamstub | PeDrm::Ceg) => return None,
        Some(PeDrm::None) => {}
    }
    running.set("pe_imports");
    match probes.pe_imports(exe) {
        PeImports::Error => return Some(Warning::Unknown),
        PeImports::SteamApi => return Some(Warning::SteamApi),
        PeImports::None => {}
    }
    running.set("pe_steam_api_dlls");
    if probes.pe_steam_api_dlls(exe) > 0 {
        return Some(Warning::SteamApi);
    }
    Some(Warning::None)
}

/// What a caught panic said: its message, or a fixed word for a payload that is not text.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&'static str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

/// Runs `compute`, which names each probe in `running` before it asks it. A probe that panics is a defect, so
/// the line names it and the message (97 WR-05), and the answer is `applies` with the `unknown` warning and an
/// empty plan, which is never stored: the Play still gets an answer.
pub(crate) fn guarded(
    app_id: &str,
    kind: DirectLaunchKind,
    compute: impl FnOnce(&Cell<&'static str>) -> Verdict,
) -> Verdict {
    let running = Cell::new("");
    let computed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| compute(&running)));
    computed.unwrap_or_else(|payload| {
        log::warn!(
            "direct-launch verdict for appId {app_id} failed: the probe {} panicked: {:?}",
            running.get(),
            panic_message(payload.as_ref())
        );
        Verdict::Applies {
            kind,
            warning: Warning::Unknown,
            launch: LaunchPlan::default(),
        }
    })
}

/// The bridge verdict over `install` (`getBridgeDirectLaunchVerdict`): the host and install gates, the v4
/// cached record, else [`compute_bridge`] over `probes`, stored when it is worth keeping. A probe that
/// fails (panics) answers `applies` with the `unknown` warning and no arguments, which is never stored.
/// `now_ms` is the record's `computedAt`. Detection
/// only reads (DRM boundary).
pub fn bridge_direct_launch_verdict(
    ctx: &LaunchCtx,
    probes: &dyn BridgeProbes,
    install: &BridgeInstall,
    now_ms: i64,
) -> Verdict {
    if install.host != "darwin" {
        return Verdict::No(Reason::HostUnsupported);
    }
    if install.install_path.is_empty() {
        return Verdict::No(Reason::NotInstalled);
    }
    let kind = DirectLaunchKind::Bridge;
    if let Some(cached) = read_cached(
        ctx,
        &install.app_id,
        &install.buildid,
        &install.install_path,
        kind,
    ) {
        return cached;
    }
    let verdict = guarded(&install.app_id, kind, |running| {
        compute_bridge(probes, running)
    });
    log_and_store(
        ctx,
        &install.app_id,
        kind,
        &install.install_path,
        &install.buildid,
        &verdict,
        now_ms,
    );
    verdict
}

/// `getSteamDirectLaunchVerdict`: whether `app_id` can be launched without Steam here, at query and at
/// launch. A bridge install's verdict is [`bridge_direct_launch_verdict`], answered here (97.3-08, D-13).
pub fn direct_launch_verdict(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
) -> DirectLaunchVerdict {
    verdict_and_input(ctx, host, app_id).1
}

// ---------------------------------------------------------------------------------------------
// The launch (`launchWithoutSteam`, `launchMacNativeWithoutSteam`)
// ---------------------------------------------------------------------------------------------

/// What [`launch_without_steam`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectLaunchOutcome {
    /// The game started (the launch answers `true`); its exit is reported when it comes.
    Started,
    /// The game never started; the `direct-launch-failed` notice was pushed and no status frame was sent
    /// (the launch answers `false`).
    NotStarted,
    /// Nothing to launch without Steam: the router runs the normal Steam launch (`viaSteam(reason)`).
    ViaSteam { reason: String },
    /// A bridge install whose verdict applies (97.3-08): the bridge head runs without Steam with these launch
    /// arguments (the Windows launch entry's, split).
    Bridge { args: Vec<String> },
}

/// `sendGameStatusUpdate(..., runner: 'steam', status)`: the frame and the app-runtime bus event.
pub(crate) fn send_status(ctx: &LaunchCtx, app_id: &str, status: &str) {
    let payload = json!({ "appName": app_id, "runner": "steam", "status": status });
    ctx.frontend
        .emit(GAME_STATUS_UPDATE, Value::Array(vec![payload.clone()]));
    ctx.frontend.bus(GAME_STATUS_UPDATE, payload);
}

/// `isInside`: `candidate` is strictly below `root`. A relative candidate is never inside (the TS resolved
/// it against the sidecar's cwd).
pub(crate) fn is_inside(root: &Path, candidate: &str) -> bool {
    let candidate = Path::new(candidate);
    candidate.is_absolute()
        && macho::relative_inside(root, candidate).is_some_and(|rel| !rel.as_os_str().is_empty())
}

/// The folder a direct launch runs in (90.5-07, todo 18). An absolute `working_dir` strictly below `root`
/// is used as it comes. A relative one (what a PICS launch entry carries) has its `\` separators read as
/// `/`, is joined onto `root`, and is used only when it stays inside `root` (a lexical test with
/// [`macho::relative_inside`], never a string prefix, so a `..` escape fails) and `is_dir` says it is an
/// existing directory. Anything else runs in the binary's own folder. The recorded TypeScript resolved a
/// relative folder against the sidecar's cwd, so it always fell back to the binary's folder.
fn run_folder(
    root: &Path,
    binary: &str,
    working_dir: Option<&str>,
    is_dir: impl Fn(&Path) -> bool,
) -> PathBuf {
    let from_pics = working_dir.and_then(|w| {
        if Path::new(w).is_absolute() {
            return is_inside(root, w).then(|| PathBuf::from(w));
        }
        let joined = root.join(w.replace('\\', "/"));
        // The normalised relative part, so a `bin/../data` entry is stat'ed and used as the folder the
        // check judged, not as a path the OS would resolve through a symlinked directory (90.5 IN-01).
        let inside = root.join(macho::relative_inside(root, &joined)?);
        is_dir(&inside).then_some(inside)
    });
    from_pics.unwrap_or_else(|| {
        Path::new(binary)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    })
}

/// The `steamRequestNotice` frame of a closed kind, with the library title and the next seq. Never fails.
pub fn emit_notice(ctx: &LaunchCtx, notice_seq: &NoticeSeq, app_id: &str, kind: &str) {
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let seq = notice_seq.next(ctx, app_id);
    ctx.frontend.emit(
        STEAM_REQUEST_NOTICE,
        json!([{ "appId": app_id, "title": title, "kind": kind, "seq": seq }]),
    );
}

/// `pushDirectLaunchNotice`: the in-app notice of a closed kind, with the library title. Never fails.
pub fn push_notice(ctx: &LaunchCtx, host: &DirectHost, app_id: &str, kind: &str) {
    emit_notice(ctx, &host.notice_seq, app_id, kind);
    log::info!("launch without Steam notice {kind} pushed for appId {app_id} (surface=in-app)");
}

// ---------------------------------------------------------------------------------------------
// The launchers a game's own files declare (quick 261206-shw)
// ---------------------------------------------------------------------------------------------

/// A launcher a game hands over to from outside its install folder, found by a marker file at the install
/// root. The root is fixed by this table, never read from the marker.
struct KnownLauncher {
    /// The name the follow logs.
    name: &'static str,
    platform: &'static str,
    /// The marker file at the install root.
    marker: &'static str,
    /// The launcher's root, under the user's home.
    home_relative: &'static [&'static str],
}

/// Paradox: `launcher-settings.json` at the install root, the bootstrapper and the Paradox Launcher under
/// `~/Library/Application Support/Paradox Interactive/` (Stellaris: `dowser` exits, then those run).
const KNOWN_LAUNCHERS: &[KnownLauncher] = &[KnownLauncher {
    name: "Paradox Launcher",
    platform: "darwin",
    marker: "launcher-settings.json",
    home_relative: &["Library", "Application Support", "Paradox Interactive"],
}];

/// The most a marker is read for.
const LAUNCHER_MARKER_MAX: u64 = 64 * 1024;

/// A Paradox `launcher-settings.json` declares the launcher: a JSON object whose `gameId` and `exePath`
/// are both strings. Nothing else in it is used.
pub fn launcher_settings_declare(bytes: &[u8]) -> bool {
    let Ok(Value::Object(settings)) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    ["gameId", "exePath"]
        .iter()
        .all(|key| settings.get(*key).is_some_and(Value::is_string))
}

/// The launcher a game declares on `platform`, from the marker's bytes (`None` when it is absent).
fn declared_launcher_from(
    platform: &str,
    home: &Path,
    marker_bytes: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<LauncherRoot> {
    KNOWN_LAUNCHERS
        .iter()
        .filter(|l| l.platform == platform)
        .find(|l| marker_bytes(l.marker).is_some_and(|bytes| launcher_settings_declare(&bytes)))
        .map(|l| LauncherRoot {
            name: l.name,
            root: path_text(
                &l.home_relative
                    .iter()
                    .fold(home.to_path_buf(), |p, s| p.join(s)),
            ),
        })
}

/// The launcher the install folder declares, if any. A marker that cannot be read is no declaration.
pub(crate) fn declared_launcher(ctx: &LaunchCtx, install_path: &str) -> Option<LauncherRoot> {
    declared_launcher_from(ctx.platform, &ctx.paths.home, |marker| {
        ctx.files
            .read(&Path::new(install_path).join(marker), LAUNCHER_MARKER_MAX)
            .ok()
    })
}

/// `reportDirectLaunchEarlyExit` for a game GameLib started itself: the line, the offer to play, and GameLib's
/// window brought to the front so the dialog is seen (90.5-17, D-12 case (b)). This is the at-once path
/// (no follow host, or a follow that did not start); a follow pushes the same notice later through
/// [`EarlyExitHooks::offer_play`], and a declared launcher's window end goes through it too (D-10). The
/// raise comes after the push, so the dialog's frame is already sent when the window comes forward, and
/// is skipped once exit work has begun.
pub fn report_early_exit(
    ctx: &LaunchCtx,
    host: &DirectHost,
    app_id: &str,
    kind: DirectLaunchKind,
    elapsed_ms: u64,
) {
    log::info!(
        "launch without Steam: appId {app_id} (kind {}) ended {elapsed_ms} ms after start, under the {DIRECT_LAUNCH_EARLY_EXIT_MS} ms early-exit window; offering to play with Steam",
        kind.as_str()
    );
    push_notice(ctx, host, app_id, NOTICE_EXIT_OFFER_PLAY);
    if !ctx.shutting_down() {
        ctx.frontend.raise_main_window();
        log::info!(
            "launch without Steam: appId {app_id}: asked the shell to bring GameLib to the front for the offer to play"
        );
    }
}

/// What an early exit hands the follow (90.5-10, 90.5-12): the offer to play, called by the follow when
/// nothing took the launch over, and the hooks for the two ways something did.
pub struct EarlyExitHooks {
    /// Pushes [`NOTICE_EXIT_OFFER_PLAY`] for the game.
    pub offer_play: Box<dyn FnOnce() + Send + 'static>,
    /// Steam claimed the game (RunningAppID or Steam's game log): pushes [`NOTICE_EXIT_STEAM_TOOK_OVER`]
    /// while Launch without Steam is on (no dialog, no raise; D-12), and retracts a shown offer when it is
    /// already off.
    pub on_claim: Box<dyn FnOnce() + Send + 'static>,
    /// Another process took the launch over: retracts a shown offer, pushes nothing otherwise.
    pub on_other_successor: Box<dyn FnOnce() + Send + 'static>,
}

/// The hooks an early exit gives the follow for `app_id`.
pub fn early_exit_hooks(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    app_id: &str,
    kind: DirectLaunchKind,
    elapsed_ms: u64,
) -> EarlyExitHooks {
    // Set when the offer to play went out and cleared when it is retracted, so a retract goes out only for
    // an offer that is on screen.
    let offered = Arc::new(AtomicBool::new(false));
    let offer_play = {
        let (ctx, host, app_id) = (ctx.clone(), Arc::clone(host), app_id.to_string());
        let offered = Arc::clone(&offered);
        Box::new(move || {
            report_early_exit(&ctx, &host, &app_id, kind, elapsed_ms);
            offered.store(true, Ordering::SeqCst);
        })
    };
    let on_claim = {
        let (ctx, host, app_id) = (ctx.clone(), Arc::clone(host), app_id.to_string());
        let offered = Arc::clone(&offered);
        Box::new(move || {
            // Read when the claim fires, so a turn-off the user already made is respected (T-90.5-27).
            if ctx.store.launch_without_steam(&app_id) {
                // The took-over notice closes a shown offer itself, so no retract follows it.
                offered.store(false, Ordering::SeqCst);
                log::info!(
                    "launch without Steam: appId {app_id}: Steam started the game with the setting still on; the frontend turns it off and shows a notice with Undo"
                );
                push_notice(&ctx, &host, &app_id, NOTICE_EXIT_STEAM_TOOK_OVER);
            } else if offered.swap(false, Ordering::SeqCst) {
                log::info!(
                    "launch without Steam: appId {app_id}: Steam claimed the game with the setting off; retracting the offer"
                );
                push_notice(&ctx, &host, &app_id, NOTICE_EXIT_RETRACT);
            } else {
                log::info!(
                    "launch without Steam: appId {app_id}: Steam claimed the game with the setting off; nothing was offered"
                );
            }
        })
    };
    let on_other_successor = {
        let (ctx, host, app_id) = (ctx.clone(), Arc::clone(host), app_id.to_string());
        Box::new(move || {
            if offered.swap(false, Ordering::SeqCst) {
                log::info!(
                    "launch without Steam: appId {app_id}: another process took the launch over; retracting the offer"
                );
                push_notice(&ctx, &host, &app_id, NOTICE_EXIT_RETRACT);
            } else {
                log::info!(
                    "launch without Steam: appId {app_id}: another process took the launch over; nothing was offered"
                );
            }
        })
    };
    EarlyExitHooks {
        offer_play,
        on_claim,
        on_other_successor,
    }
}

/// `launchMacNativeWithoutSteam`: starts the plan's binary when it is inside the install folder and
/// exists, in the plan's working folder when that is inside the install folder too, else the binary's
/// own. `true` once it started: `playing` is sent then, and `done` when it ends, with the offer to play
/// ([`NOTICE_EXIT_OFFER_PLAY`]) when it ended inside [`DIRECT_LAUNCH_EARLY_EXIT_MS`] by an exit GameLib did
/// not cause, nothing took the launch over and Steam never attached to the launched process (a quit the
/// user made after Steam attached is a launch that worked, D-12 case (b)). `false` when it never did (a
/// refusal or a failed spawn): no status frame is sent. The caller pushes the `direct-launch-failed`
/// notice, and on a Play the funnel's own terminal `done` closes the `launching` status.
///
/// A game whose install folder declares a launcher ([`KNOWN_LAUNCHERS`]) hands the follow that launcher and
/// the leader's start stamp, so processes the launcher starts after the launch are followed too. An early
/// exit hands the follow the offer to play ([`early_exit_hooks`]): the follow pushes it when no successor
/// has shown by the grace (`noSuccessorGraceMs`, 10 s), or by the start window's end for a game that
/// declares a launcher (D-10), and drops it when one shows first or when Steam attached to the launched
/// process (the launch worked); it keeps following after the grace's
/// push. With no follow host, or a follow that does not start, the offer goes out at once. The follow also
/// reports Steam's claim and another process's takeover, each at most once and never after a Stop: a claim
/// with the setting on pushes [`NOTICE_EXIT_STEAM_TOOK_OVER`] (no dialog, no raise; D-12 supersedes D-09),
/// a claim with the setting off or a takeover pushes [`NOTICE_EXIT_RETRACT`] when the offer to play was
/// shown, and nothing otherwise. Only the offer to play raises GameLib's window. The claim probe
/// on Steam's game log ([`crate::steam_log`]) is armed at spawn, before the game starts, so a line Steam
/// logged earlier never counts. The spawn pid reaches the probe (`set_launch_pid`, from the exit callback,
/// before the follow starts) so the follow can tell Steam attaching to this process from any other; an
/// attach is evidence the launch ran, never a claim (D-11).
///
/// Known limits (90.5-20, recorded not fixed): a game that never talks to the Steam API and is quit by the
/// user inside the window still gets the offer, because nothing in Steam's game log or the process table
/// separates it from a failed launch; and the two at-once paths (no follow host, a follow that does not
/// start) offer without reading Steam's game log.
pub fn launch_mac_native_without_steam(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    app_id: &str,
    install_path: &str,
    launch: &LaunchPlan,
) -> bool {
    let root = Path::new(install_path);
    let Some(binary) = launch.binary_path.as_deref().filter(|b| is_inside(root, b)) else {
        log::warn!(
            "direct launch refused for appId {app_id}: binary is outside the install folder"
        );
        return false;
    };
    if ctx.files.stat(Path::new(binary)).is_none() {
        log::warn!("direct launch refused for appId {app_id}: binary is missing");
        return false;
    }
    let cwd = run_folder(root, binary, launch.working_dir.as_deref(), |p| {
        ctx.files.stat(p).is_some_and(|s| s.is_dir)
    });
    let mut argv = vec![binary.to_string()];
    argv.extend(launch.args.iter().cloned());
    let run = DirectRun {
        app_id: app_id.to_string(),
        argv,
        cwd,
        env: None,
        end: GameEnd::Exit,
    };
    start_direct(
        ctx,
        host,
        DirectLaunchKind::MacNative,
        install_path,
        binary,
        run,
    )
    .is_ok()
}

/// Keeps the record of a game GameLib started itself, naming its process, so that a restart of GameLib finds it while it
/// was never handed over (quick 261231-fqv, D-07). Not a Windows game under Proton: its processes run from Proton's
/// folder, where neither the follow nor Stop looks.
fn keep_record(host: &DirectHost, kind: DirectLaunchKind, app_id: &str, started: GameStarted) {
    let (Some(follow), Some(stamp)) = (&host.follow, started.stamp) else {
        return;
    };
    if kind == DirectLaunchKind::Proton {
        return;
    }
    let leader = RecordMember {
        pid: started.pid,
        stamp,
    };
    follow.watch.stop.watches.keep(app_id, None, &[leader]);
}

/// Removes that record where no follow takes the game over.
fn forget_record(host: &DirectHost, app_id: &str) {
    if let Some(follow) = &host.follow {
        follow.watch.stop.watches.forget(app_id, None);
    }
}

/// The start every launch GameLib makes itself shares, after its caller built the run: the statuses, the
/// exit report, the follow, the notices and the after script. `binary` is the game's binary, for the line.
/// `Err` is what the port answered for a failed start.
pub(crate) fn start_direct(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    kind: DirectLaunchKind,
    install_path: &str,
    binary: &str,
    mut run: DirectRun,
) -> Result<(), String> {
    let app_id = run.app_id.clone();
    let app_id = app_id.as_str();
    // The user's own arguments come last, after the launch entry's.
    run.argv.extend(user_args::read_or_none(ctx, app_id));
    // `playing` goes out before the exit's `done`: the exit waits for this gate, which is held until the
    // start has been announced (the TS `onSpawn` ran before any exit could settle the run).
    let gate = Arc::new(Mutex::new(()));
    let announced = locked(&gate);
    // What `start` answered (the spawn pid and the leader's start stamp), set once it started and read by
    // the exit callback after the gate.
    let leader: Arc<Mutex<Option<GameStarted>>> = Arc::new(Mutex::new(None));
    let spawned_at = ctx.clock.now_ms();
    // The mark on Steam's game log (macOS): only lines Steam appends after this launch can count (D-11).
    let mut claim_log = steam_log::begin(ctx.files.as_ref(), &ctx.paths.home, ctx.platform, app_id);
    let on_exit: OnDirectExit = {
        let ctx = ctx.clone();
        let host = Arc::clone(host);
        let app_id = app_id.to_string();
        let install_path = install_path.to_string();
        let gate = Arc::clone(&gate);
        let leader = Arc::clone(&leader);
        Box::new(move |exit: DirectExit| {
            drop(locked(&gate));
            let stopped_at = ctx.clock.now_ms();
            let early = !exit.killed_by_us
                && stopped_at >= spawned_at
                && stopped_at - spawned_at < DIRECT_LAUNCH_EARLY_EXIT_MS;
            let spawned = *locked(&leader);
            // Only GameLib's own spawn pid and the exit code are logged (T-90.5-49); "not ended by GameLib"
            // because a quit the user made lands here too.
            log::info!(
                "launch without Steam: appId {app_id}: the launch process exited {} ms after start ({}), pid {}, exit code {}",
                stopped_at.saturating_sub(spawned_at),
                if exit.killed_by_us {
                    "ended by GameLib"
                } else {
                    "not ended by GameLib"
                },
                spawned.map_or_else(|| "unknown".to_string(), |s| s.pid.to_string()),
                exit.code
                    .map_or_else(|| "none (ended by a signal)".to_string(), |c| c.to_string())
            );
            // A leader GameLib killed (Stop) is never followed; any other exit may be a hand-off to a
            // second process (a Steam relaunch, a launcher), which the follow looks for (G-90.2-4-WATCH).
            let follow = host.follow.as_ref().filter(|_| !exit.killed_by_us);
            let Some(follow) = follow else {
                forget_record(&host, &app_id);
                send_status(&ctx, &app_id, "done");
                if early {
                    report_early_exit(&ctx, &host, &app_id, kind, stopped_at - spawned_at);
                }
                host.scripts.after(&app_id);
                return;
            };
            let elapsed_ms = stopped_at - spawned_at;
            let mut launcher = declared_launcher(&ctx, &install_path);
            let stamp = spawned.and_then(|s| s.stamp);
            if launcher.is_some() && stamp.is_none() {
                log::info!(
                    "launch without Steam: appId {app_id}: the launch process has no start stamp; following the install folder only"
                );
                launcher = None;
            }
            // An early exit owes the offer to play to the follow: a Steam relaunch or a launcher may be what
            // took the launch over, and the follow picks the grace or, for a declared launcher, the window
            // (D-10).
            let defer_notice = early;
            // The follow learns the spawn pid only through the claim log (no field on `Handoff`): a
            // no-command attach line naming it proves the launch ran (90.5-20, G-90.5-5).
            if let (Some(log), Some(spawned)) = (claim_log.as_mut(), spawned) {
                log.set_launch_pid(spawned.pid);
            }
            let mut handoff = Handoff {
                claim_log,
                on_end: Some({
                    let (scripts, app_id) = (Arc::clone(&host.scripts), app_id.clone());
                    Box::new(move || scripts.after(&app_id))
                }),
                ..Handoff::default()
            };
            if let Some(found) = launcher {
                handoff.launcher = Some(found);
                handoff.after_stamp = stamp;
            }
            if defer_notice {
                log::info!(
                    "launch without Steam: appId {app_id}: the offer to play waits for the follow"
                );
                let hooks = early_exit_hooks(&ctx, &host, &app_id, kind, elapsed_ms);
                handoff.on_no_successor = Some(hooks.offer_play);
                handoff.on_claim = Some(hooks.on_claim);
                handoff.on_other_successor = Some(hooks.on_other_successor);
            }
            let look = if early {
                FollowKind::Early
            } else {
                FollowKind::Late
            };
            let started = watch::start_follow(
                &ctx,
                &follow.watch,
                &app_id,
                &install_path,
                look,
                follow.options,
                handoff,
            );
            // A follow that started removes the record when it ends.
            if started.status != WatchStatus::Started {
                forget_record(&host, &app_id);
                send_status(&ctx, &app_id, "done");
                if defer_notice {
                    report_early_exit(&ctx, &host, &app_id, kind, elapsed_ms);
                }
                host.scripts.after(&app_id);
            }
        })
    };
    match host.games.start(ctx, run, on_exit) {
        Ok(started) => {
            log::info!(
                "launch without Steam started for appId {app_id}: kind {}, binary {binary}",
                kind.as_str()
            );
            *locked(&leader) = Some(started);
            keep_record(host, kind, app_id, started);
            host.scripts
                .started(app_id, started.pid, started.stamp, install_path);
            send_status(ctx, app_id, "playing");
            drop(announced);
            Ok(())
        }
        Err(e) => {
            drop(announced);
            // A game that needs administrator rights is not a failure: the caller hands it to Steam.
            if e != ELEVATION_REQUIRED {
                log::warn!("direct launch of appId {app_id} failed: {e}");
            }
            Err(e)
        }
    }
}

/// `launchWithoutSteam`: the per-game "Launch without Steam" setting honoured by Play. Re-derives the
/// verdict; DRM and everything not launchable without Steam go through the normal Steam launch, never a
/// failure.
pub fn launch_without_steam(
    ctx: &LaunchCtx,
    host: &Arc<DirectHost>,
    app_id: &str,
) -> DirectLaunchOutcome {
    let via_steam = |reason: &str, warn: bool| {
        let line = format!(
            "launch without Steam skipped for appId {app_id} ({reason}); using the normal Steam launch"
        );
        if warn {
            log::warn!("{line}");
        } else {
            log::info!("{line}");
        }
        DirectLaunchOutcome::ViaSteam {
            reason: reason.to_string(),
        }
    };
    let (input, verdict) = verdict_and_input(ctx, host, app_id);
    let (kind, warning, launch) = match verdict {
        DirectLaunchVerdict::Answered(Verdict::No(reason)) => {
            return via_steam(reason.as_str(), reason == Reason::SteamDrm)
        }
        DirectLaunchVerdict::Answered(Verdict::Applies {
            kind,
            warning,
            launch,
        }) => (kind, warning, launch),
    };
    if warning != Warning::None {
        log::info!(
            "launch without Steam for appId {app_id} carries warning {}",
            warning.as_str()
        );
    }
    if input.kind == Some(DirectLaunchKind::Bridge) {
        log::info!("direct launch of bridge appId {app_id} (no shim, no helper, no overlay)");
        return DirectLaunchOutcome::Bridge { args: launch.args };
    }
    let install_path = input.install_path.unwrap_or_default();
    if install_path.is_empty() || launch.binary_path.is_none() {
        return via_steam("no launch binary", true);
    }
    // The prefix and Proton are asked again at the click; nothing runs when they are gone.
    let proton = if kind == DirectLaunchKind::Proton {
        match installed::proton_run(ctx, host, app_id, &install_path) {
            Some(run) => Some(run),
            None => return via_steam(Reason::RouteUnsupported.as_str(), false),
        }
    } else {
        None
    };
    let prefix = proton.as_ref().map(|run| run.prefix.clone());
    if !run_before_script(host, app_id, prefix) {
        log::warn!(
            "launch without Steam: appId {app_id} was not launched: its before script could not be started"
        );
        return DirectLaunchOutcome::NotStarted;
    }
    let started = if kind == DirectLaunchKind::MacNative {
        launch_mac_native_without_steam(ctx, host, app_id, &install_path, &launch)
            .then_some(())
            .ok_or_else(String::new)
    } else {
        installed::launch(ctx, host, app_id, kind, &install_path, &launch, proton)
    };
    match started {
        Ok(()) => DirectLaunchOutcome::Started,
        Err(e) if e == ELEVATION_REQUIRED => {
            host.scripts.after(app_id);
            // GameLib never asks for elevation itself (T-261229vij-08): Steam does.
            via_steam("the game needs administrator rights", true)
        }
        Err(_) => {
            host.scripts.after(app_id);
            push_notice(ctx, host, app_id, NOTICE_FAILED);
            DirectLaunchOutcome::NotStarted
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Production ports
// ---------------------------------------------------------------------------------------------

/// The `Err` a production port answers when its worker thread could not be started.
pub const WORKER_FAILED: &str = "steamlaunch:direct-worker";
/// The start error of a Windows exe that must run as administrator (`ERROR_ELEVATION_REQUIRED`).
pub const ELEVATION_REQUIRED: &str = "steamlaunch:elevation-required";
/// The OS code [`ELEVATION_REQUIRED`] stands for.
const ELEVATION_OS_ERROR: i32 = 740;
/// The variables of another Steam launch that a game GameLib starts itself must not inherit (GameLib may
/// itself have been started from Steam). None is ever added back (D-04).
const INHERITED_STEAM_IDS: [&str; 3] = ["SteamAppId", "SteamGameId", "SteamOverlayGameId"];
/// The prefix of Steam's compatibility-tool variables.
const STEAM_COMPAT_PREFIX: &str = "STEAM_COMPAT_";

/// What a failed start is reported as: one fixed word for an exe that needs elevation, else the error.
pub fn spawn_error_text(error: &std::io::Error) -> String {
    if error.raw_os_error() == Some(ELEVATION_OS_ERROR) {
        ELEVATION_REQUIRED.to_string()
    } else {
        error.to_string()
    }
}

/// The environment a run starts with, from the shell's `inherited` one and the run's `set`
/// ([`DirectRun::env`]). Names are compared without case, as Windows reads them.
pub fn child_env(
    inherited: Vec<(String, String)>,
    set: Option<&[(String, String)]>,
) -> Vec<(String, String)> {
    let Some(set) = set else {
        return inherited;
    };
    let dropped = |name: &str| {
        INHERITED_STEAM_IDS
            .iter()
            .any(|id| name.eq_ignore_ascii_case(id))
            || name
                .get(..STEAM_COMPAT_PREFIX.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(STEAM_COMPAT_PREFIX))
    };
    let mut env: Vec<(String, String)> = inherited
        .into_iter()
        .filter(|(name, _)| !dropped(name))
        .collect();
    env.extend(set.iter().cloned());
    env
}

/// The `Err` [`SteamcmLaunchPics`] answers past its bound.
pub const PICS_TIMEOUT: &str = "steamlaunch:pics-timeout";

/// [`LaunchPics`] over `gamelib_steamcm::dispatch("steamcm_anon_product_info")`. steamcm's anonymous
/// session connects on demand, so there is always a client; the connect and the read share one bound
/// (the TS's two, summed). The read runs on a thread of its own (the steamcm facade refuses inside a
/// runtime); one past the bound answers [`PICS_TIMEOUT`] and is left to finish on its own (steamcm bounds
/// its own reads), holding no registrant.
pub struct SteamcmLaunchPics;

impl LaunchPics for SteamcmLaunchPics {
    fn launch_product_info(&self, app_id: u32) -> Result<Option<Value>, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        let args = json!({ "apps": [app_id], "packages": [], "inclTokens": true });
        std::thread::Builder::new()
            .name("steamlaunch-direct-pics".into())
            .spawn(move || {
                let _ = tx.send(gamelib_steamcm::dispatch(
                    "steamcm_anon_product_info",
                    &[args],
                ));
            })
            .map_err(|_| WORKER_FAILED.to_string())?;
        let reply = match rx.recv_timeout(PICS_CONNECT_TIMEOUT + PICS_READ_TIMEOUT) {
            Ok(reply) => reply?,
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(PICS_TIMEOUT.to_string()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("steamcm_anon_product_info:panic".to_string())
            }
        };
        if reply.get("ok") == Some(&Value::Bool(true)) {
            Ok(Some(reply.get("result").cloned().unwrap_or(Value::Null)))
        } else {
            let kind = reply
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("failed");
            Err(format!("steamcm_anon_product_info:{kind}"))
        }
    }
}

/// [`KnownFixDrm`] over the known-fix catalogue (`readKnownFixes(appId, 'steam')?.drm`).
pub struct KnownFixDrmReader {
    ctx: KnownFixCtx,
}

impl KnownFixDrmReader {
    pub fn new(ctx: KnownFixCtx) -> KnownFixDrmReader {
        KnownFixDrmReader { ctx }
    }
}

impl KnownFixDrm for KnownFixDrmReader {
    fn drm(&self, app_id: &str) -> Result<Option<Value>, String> {
        Ok(read_known_fixes(&self.ctx, app_id, Runner::Steam).and_then(|fix| fix.drm))
    }
}

/// [`SteamBottle`] over a reader of the Steam config row's `wineCrossoverBottle`, which the shell hands
/// in (read on every call, so a changed setting is seen by the next verdict).
pub struct SettingsSteamBottle {
    read: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

impl SettingsSteamBottle {
    pub fn new(read: Box<dyn Fn() -> Option<String> + Send + Sync>) -> SettingsSteamBottle {
        SettingsSteamBottle { read }
    }
}

impl SteamBottle for SettingsSteamBottle {
    fn stored_name(&self) -> Option<String> {
        (self.read)()
    }
}

/// [`DirectGames`] over the launch funnel the shell built: the game is spawned by the funnel's game
/// spawner (`gamelib_proc::spawn_game_tracked`, [`SpawnClass::Game`]: its own session, never in the
/// helper set, so it outlives GameLib), registered in the funnel's tracked table under
/// [`STEAM_DIRECT_TRACK_RUNNER`] keyed by its appId (so `launch_tracked_kill` and the quit's kill-all
/// reach it and mark it killed), and waited on by a thread of its own until the run is over
/// ([`DirectRun::end`]) or GameLib's shutdown token fires. The wait holds no registrant: exit never waits on
/// a game, and a run dropped by the shutdown reports nothing. Both streams go to a 0600 capture file under
/// `launches/`, removed when the game is over. The environment is the one the shell hands in (this crate
/// reads none of its own), as [`child_env`] leaves it.
pub struct FunnelDirectGames {
    funnel: Arc<gamelib_launch::ctx::LaunchCtx>,
    env: Box<dyn Fn() -> Vec<(String, String)> + Send + Sync>,
    runs: AtomicU64,
}

impl FunnelDirectGames {
    pub fn new(
        funnel: Arc<gamelib_launch::ctx::LaunchCtx>,
        env: Box<dyn Fn() -> Vec<(String, String)> + Send + Sync>,
    ) -> FunnelDirectGames {
        FunnelDirectGames {
            funnel,
            env,
            runs: AtomicU64::new(0),
        }
    }
}

impl DirectGames for FunnelDirectGames {
    fn start(
        &self,
        ctx: &LaunchCtx,
        run: DirectRun,
        on_exit: OnDirectExit,
    ) -> Result<GameStarted, String> {
        let Some((program, args)) = run.argv.split_first() else {
            return Err("steamlaunch:empty-argv".to_string());
        };
        let capture = capture_file_labelled(
            &ctx.paths.app_folder,
            STEAM_DIRECT_TRACK_RUNNER,
            &run.app_id,
        );
        create_capture(&capture).map_err(|e| format!("steamlaunch:capture ({})", e.kind()))?;
        let env = child_env((self.env)(), run.env.as_deref());
        let cwd = path_text(&run.cwd);
        let spec = FunnelGameSpawn {
            program,
            argv: args,
            env: &env,
            cwd: Some(&cwd),
            capture: &capture,
            // The game's own program, with no store CLI or PowerShell before it: a console here is the game's.
            hide_console: false,
        };
        let handle = match self.funnel.game_spawner.spawn(&spec) {
            Ok(handle) => handle,
            Err(e) => {
                let _ = remove_capture(&capture);
                return Err(spawn_error_text(&e));
            }
        };
        let started = GameStarted {
            pid: handle.pid,
            stamp: handle.stamp,
        };
        let n = self.runs.fetch_add(1, Ordering::SeqCst);
        let ids = RunIds {
            runner: STEAM_DIRECT_TRACK_RUNNER.to_string(),
            key: run.app_id.clone(),
            abort_id: format!("{STEAM_DIRECT_TRACK_RUNNER}:{}:{n}", run.app_id),
            stream_id: String::new(),
        };
        let registry = Arc::clone(&self.funnel.registry);
        let id = registry.register_game(ids, ctx.clock.now_ms(), CancellationToken::new(), handle);
        let shutdown = self.funnel.engine.shutdown.token();
        let capture_if_no_waiter = capture.clone();
        let end = run.end;
        let waiter = {
            let registry = Arc::clone(&registry);
            move || {
                let Some(entry) = registry.entry(id) else {
                    return;
                };
                let ended = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt.block_on(wait_end(&entry, end, &shutdown)),
                    Err(_) => Ended::Shutdown,
                };
                let killed_by_us = entry.was_killed();
                registry.unregister(id);
                if let Ended::Finished(status) = ended {
                    let _ = remove_capture(&capture);
                    on_exit(DirectExit {
                        code: status.and_then(|s| s.code()),
                        killed_by_us,
                    });
                }
            }
        };
        if std::thread::Builder::new()
            .name("steamlaunch-direct-wait".into())
            .spawn(waiter)
            .is_err()
        {
            // WR-04: the game is already running, so this is not a failed start. The run stays in the
            // funnel's tracked table (Stop's `launch_tracked_kill`, the quit's kill-all and the shutdown
            // still reach it); only the exit report is lost, because no thread watches for it. The
            // capture file is removed (the running game keeps its open handle).
            log::warn!(
                "{WORKER_FAILED}: the exit watcher for game {} (pid {}) could not start; the run stays tracked and its exit will not be reported",
                run.app_id,
                started.pid
            );
            let _ = remove_capture(&capture_if_no_waiter);
        }
        Ok(started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_settings_declare_the_paradox_launcher() {
        let stellaris = br#"{"gameId":"stellaris","version":"v4","distPlatform":"steam","exePath":"./stellaris","exeArgs":[]}"#;
        assert!(launcher_settings_declare(stellaris));
        assert!(!launcher_settings_declare(br#"{"gameId":"stellaris"}"#));
        assert!(!launcher_settings_declare(
            br#"{"gameId":"stellaris","exePath":7}"#
        ));
        assert!(!launcher_settings_declare(b"[1,2]"));
        assert!(!launcher_settings_declare(b"not json"));
        assert!(!launcher_settings_declare(b""));

        let home = Path::new("/h");
        let declared = |_: &str| Some(stellaris.to_vec());
        assert_eq!(declared_launcher_from("linux", home, declared), None);
        assert_eq!(declared_launcher_from("win32", home, declared), None);
        assert_eq!(
            declared_launcher_from("darwin", home, declared),
            Some(LauncherRoot {
                name: "Paradox Launcher",
                // Joined a part at a time, as the launcher's root is: the text holds the host's separators.
                root: path_text(
                    &home
                        .join("Library")
                        .join("Application Support")
                        .join("Paradox Interactive")
                ),
            })
        );
        assert_eq!(declared_launcher_from("darwin", home, |_| None), None);
    }

    #[test]
    fn split_honours_quotes_and_runs_of_space() {
        assert_eq!(
            split_launch_arguments(r#"-windowed  "-name Oracle Player" -x"#),
            vec!["-windowed", "-name Oracle Player", "-x"]
        );
        assert_eq!(split_launch_arguments(r#""""#), vec![""]);
        assert!(split_launch_arguments("   ").is_empty());
        assert_eq!(split_launch_arguments(r#"a"b c"d"#), vec!["ab cd"]);
    }

    #[test]
    fn the_pick_prefers_the_os_tag_then_an_untagged_app() {
        let appinfo = json!({ "config": { "launch": {
            "1": { "executable": "Game.exe", "config": { "oslist": "windows" } },
            "10": { "executable": "Late.app", "config": { "oslist": "macos" } },
            "2": { "executable": "Early.app", "config": { "oslist": "linux, macos" } },
        } } });
        assert_eq!(
            pick_launch_entry(&appinfo, "macos").map(|e| e.executable),
            Some("Early.app".to_string())
        );
        let untagged = json!({ "config": { "launch": {
            "0": { "executable": "Game.exe" },
            "1": { "executable": "Game.app", "arguments": "-x", "workingdir": "" },
        } } });
        assert_eq!(
            pick_launch_entry(&untagged, "macos"),
            Some(LaunchEntry {
                executable: "Game.app".into(),
                arguments: "-x".into(),
                workingdir: None
            })
        );
        assert_eq!(
            pick_launch_entry(&untagged, "windows").map(|e| e.executable),
            Some("Game.exe".to_string())
        );
        assert_eq!(pick_launch_entry(&json!({}), "macos"), None);
    }

    #[test]
    fn a_cached_verdict_is_validated_as_the_ts_did() {
        let kind = DirectLaunchKind::MacNative;
        let ok = json!({ "applies": true, "kind": "mac-native", "warning": "none",
            "launch": { "binaryPath": "/a/b", "args": ["-x"] } });
        assert!(verdict_from_cache(&ok, kind).is_some());
        let unknown = json!({ "applies": true, "kind": "mac-native", "warning": "unknown",
            "launch": { "args": [] } });
        assert_eq!(verdict_from_cache(&unknown, kind), None);
        let bad_args = json!({ "applies": true, "kind": "mac-native", "warning": "none",
            "launch": { "args": [1] } });
        assert_eq!(verdict_from_cache(&bad_args, kind), None);
        let other_kind = json!({ "applies": true, "kind": "bridge", "warning": "none",
            "launch": { "args": [] } });
        assert_eq!(verdict_from_cache(&other_kind, kind), None);
        let drm = json!({ "applies": false, "reason": "steam-drm" });
        assert_eq!(
            verdict_from_cache(&drm, kind),
            Some(Verdict::No(Reason::SteamDrm))
        );
        let arch = json!({ "applies": false, "reason": "mac-arch-unsupported" });
        assert_eq!(verdict_from_cache(&arch, kind), None);
    }

    #[test]
    fn inside_is_strictly_below_the_root_and_never_relative() {
        // An absolute root on this host: `/games` is not absolute on Windows.
        let base = if cfg!(windows) { "C:/games" } else { "/games" };
        let root = PathBuf::from(format!("{base}/Oracle Game"));
        let root = root.as_path();
        assert!(is_inside(
            root,
            &format!("{base}/Oracle Game/Oracle Game.app/Contents")
        ));
        assert!(!is_inside(root, &format!("{base}/Oracle Game")));
        assert!(!is_inside(root, &format!("{base}/Oracle Game/../Other/x")));
        assert!(!is_inside(root, "Oracle Game.app/Contents"));
    }

    /// The absolute games folder on this host: `/games` is not absolute on Windows.
    fn games() -> &'static str {
        if cfg!(windows) {
            "C:/games"
        } else {
            "/games"
        }
    }

    fn dir_set(dirs: &[String]) -> impl Fn(&Path) -> bool {
        let dirs: Vec<PathBuf> = dirs.iter().map(PathBuf::from).collect();
        move |p| dirs.iter().any(|d| d == p)
    }

    /// `(root, binary, binary's folder)` for one install.
    fn run_install() -> (PathBuf, String, PathBuf) {
        let root = format!("{}/Oracle Game", games());
        let folder = format!("{root}/Game.app/Contents/MacOS");
        (
            PathBuf::from(root),
            format!("{folder}/Game"),
            PathBuf::from(folder),
        )
    }

    #[test]
    fn relative_workingdir_inside_is_used() {
        let (root, binary, _) = run_install();
        let resources = format!("{}/Game.app/Contents/Resources", root.display());
        let is_dir = dir_set(std::slice::from_ref(&resources));
        assert_eq!(
            run_folder(&root, &binary, Some("Game.app/Contents/Resources"), &is_dir),
            PathBuf::from(&resources)
        );
        assert_eq!(
            run_folder(
                &root,
                &binary,
                Some("Game.app\\Contents\\Resources"),
                &is_dir
            ),
            PathBuf::from(&resources)
        );
    }

    #[test]
    fn relative_workingdir_is_returned_normalised() {
        let (root, binary, _) = run_install();
        let resources = format!("{}/Game.app/Contents/Resources", root.display());
        let is_dir = dir_set(std::slice::from_ref(&resources));
        assert_eq!(
            run_folder(
                &root,
                &binary,
                Some("Game.app/Contents/../Contents/Resources"),
                &is_dir
            ),
            PathBuf::from(&resources)
        );
    }

    #[test]
    fn relative_workingdir_escaping_falls_back() {
        let (root, binary, folder) = run_install();
        // Even where the escaped-to folder exists, it is never used.
        let is_dir = dir_set(&[
            format!("{}/Other", games()),
            format!("{}/../Other", root.display()),
            games().to_string(),
        ]);
        for escape in ["../Other", "..\\Other", "Game.app/../../Other", ".."] {
            assert_eq!(
                run_folder(&root, &binary, Some(escape), &is_dir),
                folder,
                "{escape}"
            );
        }
    }

    #[test]
    fn missing_workingdir_falls_back() {
        let (root, binary, folder) = run_install();
        let none = dir_set(&[]);
        assert_eq!(
            run_folder(&root, &binary, Some("Game.app/Contents/Resources"), &none),
            folder
        );
        assert_eq!(run_folder(&root, &binary, None, &none), folder);
    }

    #[test]
    fn absolute_workingdir_inside_is_used() {
        let (root, binary, folder) = run_install();
        let none = dir_set(&[]);
        let inside = format!("{}/Game.app/Contents", root.display());
        assert_eq!(
            run_folder(&root, &binary, Some(&inside), &none),
            PathBuf::from(&inside)
        );
        // An absolute folder outside the root, or the root itself, still falls back.
        let outside = format!("{}/Other", games());
        assert_eq!(run_folder(&root, &binary, Some(&outside), &none), folder);
        let root_str = root.display().to_string();
        assert_eq!(run_folder(&root, &binary, Some(&root_str), &none), folder);
    }

    #[test]
    fn a_public_only_entry_is_recognised() {
        assert!(is_public_only(&json!({ "missingToken": true })));
        assert!(is_public_only(
            &json!({ "appinfo": { "public_only": "1" } })
        ));
        assert!(is_public_only(&json!({ "appinfo": { "public_only": 1 } })));
        assert!(!is_public_only(
            &json!({ "appinfo": { "public_only": "0" } })
        ));
        assert!(!is_public_only(&json!({ "appinfo": {} })));
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn an_unknown_record_is_answered_only_for_the_new_kinds() {
        for (kind, answered) in [
            (DirectLaunchKind::MacNative, false),
            (DirectLaunchKind::Bridge, false),
            (DirectLaunchKind::Windows, true),
            (DirectLaunchKind::LinuxNative, true),
            (DirectLaunchKind::Proton, true),
        ] {
            let record = json!({
                "applies": true,
                "kind": kind.as_str(),
                "warning": "unknown",
                "launch": { "binaryPath": "/x", "args": [] },
            });
            assert_eq!(
                verdict_from_cache(&record, kind).is_some(),
                answered,
                "{}",
                kind.as_str()
            );
        }
    }
}
