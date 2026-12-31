//! The Rust launch head, `head::run` (97-10, SC3): what prepares a bridged Play before the launch op runs, from the TypeScript
//! gate (`gameBridgeLaunchGate.ts`) through the body (`gameBridgeLaunch.ts`) to the fire step (`gameBridgeWineLaunch.ts`).
//!
//! Built dark (D-13): nothing calls [`run`] before the 97.3 cutover, which adds `PlayTerminals::bridge_launch` over it. The
//! pre-launch update gate is not here (D-14): it stays a TypeScript pre-step the 98 router runs before `steamlaunch_play`.
//!
//! **The order, as the TypeScript's.** The gate joins a run already in flight for the app (G26: the `alreadyLaunching` toast,
//! no second launch, both callers answered the same outcome); otherwise it cancels the exit settle, sets the running flag, runs
//! the body, and, for a launch that did not start, drops the engine selection once more. The body takes a fresh connectivity
//! reading (G25), resolves the exe, checks the bottle and the exe exist, reads the DRM wrapper and the CEG markers, decides the
//! arm (the mode verdict is written unless the launch is without Steam), then:
//!
//! - **DRM arm:** the install root, then the [`DrmSeam`] (97.1-10, two-phase): the seam prepares everything up to a ready launch
//!   (the offline pre-check, the CrossOver preflight, the setup, the other-session guard, the trace file and the anchor) and
//!   sends the notices and the terminal `done` of a launch that does not become ready; the one fire step below starts a ready
//!   one ([`FireArm::Drm`]).
//! - **TCP arm:** the engine choice ([`super::engine::select_launch_engine`]), the stale DRM runner's clear, the overlay's TCP preparation
//!   ([`OverlaySeam`], 97.2), then the without-Steam launch (no placement, no verdict write, no helper) or the placement with
//!   the persisted pool and fingerprints, its refusals (`win64-no-shim`, `shim-refresh-failed`), the scan verdict write, the
//!   stale-SteamStub clear, the CEG refusal (`drm-wrapped`, unless the player forced the bridge), the prescreen reconcile and
//!   the fire step with or without the helper.
//!
//! The fire step applies the known fixes and the DLL overrides, merges the overlay (the TCP arms) or restores the DRM runner and
//! builds the DRM environment (the DRM arm), picks the start folder and the command parts, builds the op's input
//! ([`super::input`]) and runs the op. A head step that fails before the op drops the engine
//! selection and reports `bridge-launch-failed` (or the direct-launch notice for a launch without Steam).
//!
//! **Deltas from the TypeScript** (named; none changes a word a player reads):
//! - a rejected launch op reads as a launch that did not start and nothing else (the golden's `op-rejects`: no
//!   `bridge-launch-failed`, no failed mark), as the TypeScript narrowed it;
//! - the `drmLaunchSetup` call of a TCP launch is not made: its one effect on this arm, ending a stale runner of either
//!   kind, is the registry's clear here;
//! - the arms' session reactions (`expectBridgeSessionReactions`, `bindBridgeSessionGeneration`) are the TypeScript residue's
//!   until 97.3: the Rust op owns the session's own;
//! - the started line of a direct launch names no exe path (T-28-04), where the TypeScript's named it;
//! - an app id that is not a Steam app id (one to ten digits) is refused at the gate with no side effect, where the
//!   TypeScript threw out of `getBridgeBottleSettings`.
//!
//! **The shutdown contract (97-11, T-97-25).** A run holds a `steambridge-head` registrant on the context's shutdown (the
//! shell fills `bridge.shutdown` with `gamelib_core::shutdown::global()`, as every `steambridge-*` registrant is) from the
//! moment it is admitted until it settles, and watches that shutdown's token on every await it makes: a quit drops the
//! in-flight steps, the owner's slot answers its joiners "not started", and the run ends with no frame, toast, dialog or port
//! call after the cancel (the session's own rule, Pitfall 3). A run asked after the quit began is refused with one fixed log
//! line and calls no port. The run spawns nothing itself: every child under it is a `gamelib-wine` or `gamelib-engine` helper
//! run (`SpawnClass::Helper`), and the launch op that began a session holds that session's own registrant, so a quit after
//! the op started is the session's exit stop, not the head's. The run adds no wait to the exit path: the cancel ends it where
//! it stands.
//!
//! Secret hygiene (T-28-04): a log line names an app id, a status word or a fixed word, never a path, a setting value or the
//! user's home (`head_log_hygiene.rs` plants each and finds none).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::shutdown::Shutdown;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{Map, Value};
use tokio::sync::watch;

use super::connectivity::check_now;
use super::engine::{select_launch_engine_reasoned, EngineChoice, EngineRequest};
use super::input::{HelperParts, LaunchParts};
use super::known_fixes::{
    apply, apply_dll_overrides, apply_godot_default, launch_command_parts, shim_feature_cfg_lines,
    with_user_game_env,
};
use super::notices::{
    normalise_cause, notify_already_launching, notify_bridge_limited, notify_cloud_off,
    notify_drm_cloud_stale, notify_drm_mode_failed, notify_missing_imports,
    push_direct_launch_notice, send_launch_done, setup_required, DirectLaunchNotice, DrmStep,
    SetupReason,
};
use super::ports::{
    ConnectivityPort, DrmPrepared, DrmReady, DrmSeam, DrmSetupArgs, EnginePorts, HeadOps,
    KnownFixPorts, NoticePorts, OverlayLaunch, OverlayMergeRequest, OverlaySeam, SettingsSource,
    TcpOverlayRequest,
};
use super::settings::{bridge_bottle_settings, RunnerKind, RunnerRegistry};
use super::steam_links::register_steam_links;
use super::wine_log::drm_wine_log_path;
use crate::app_id::is_steam_app_id;
use crate::drm::env::{build_drm_launch_environment, drm_wine_debug_from_env, DrmEnvInput};
use crate::drm_stamp::Wrapper;
use crate::install::flow::reconcile_prescreen;
use crate::install::root::{resolve_bridge_game_install_root, resolve_bridge_mode};
use crate::place::{PersistedFingerprint, PlaceArgs};
use crate::ports::BridgeCtx;
use crate::session::registry::Generation;
use crate::verdict::{
    read_bridge_verdict, write_drm_verdict, write_mode_verdict, write_scan_verdict, BridgeMode,
    BridgeVerdict, UserRoute, VerdictDrm,
};

/// The name a run holds on the app's shutdown while it is in flight (the `steambridge-*` naming of the crate's other
/// registrants).
const REGISTRANT: &str = "steambridge-head";

/// The status word of a ready helper that fell back to the identity-only app id (`fallback-identity`).
const FALLBACK_IDENTITY: &str = "fallback-identity";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a head run answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadOutcome {
    /// The game's wine process was started. `generation` is the session the op began; `None` when the op reported none.
    Started { generation: Option<Generation> },
    /// The launch did not start: a refusal (it sent its own notices), a launch the op did not start, a head step that failed.
    NotStarted,
    /// The without-Steam launch needs Steam after all (a stale verdict: the exe carries SteamStub). The caller falls back to
    /// the normal Steam launch after this run settles; the head sends no notice and no `done` status for it.
    NeedsSteam,
}

impl HeadOutcome {
    /// Whether the game was started.
    pub fn started(&self) -> bool {
        matches!(self, HeadOutcome::Started { .. })
    }
}

/// What a caller asks of one run.
#[derive(Debug, Clone, Default)]
pub struct HeadOptions {
    /// `Some(args)` is the launch without Steam: no shim, no helper, no overlay, no steamclient-layer DRM mode, and `args`
    /// appended to the wine command (quick 261117-p38).
    pub without_steam: Option<Vec<String>>,
    /// The user's launch arguments for the game. They come last on the game's command line, on every arm.
    pub user_args: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// The in-flight table (G26)
// ---------------------------------------------------------------------------------------------

type OutcomeRx = watch::Receiver<Option<HeadOutcome>>;

/// The runs in flight, one per app: a second Play of an app joins the first instead of starting another.
///
/// An entry is a watch of the run's outcome. It is released when the run settles, or when the run's future is dropped
/// before it settled (a joiner then reads "not started"), so a cancelled run never leaves an app permanently "in flight".
#[derive(Default)]
pub struct InFlight {
    runs: Mutex<HashMap<String, OutcomeRx>>,
}

enum Entered<'a> {
    /// This call owns the run.
    Owner(Slot<'a>),
    /// A run is already in flight; wait for its outcome.
    Joined(OutcomeRx),
}

/// The owner's hold on its table entry.
struct Slot<'a> {
    table: &'a InFlight,
    app_id: String,
    tx: watch::Sender<Option<HeadOutcome>>,
    settled: bool,
}

impl InFlight {
    pub fn new() -> InFlight {
        InFlight::default()
    }

    /// How many runs are in flight.
    pub fn len(&self) -> usize {
        locked(&self.runs).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether a run is in flight for `app_id`.
    pub fn contains(&self, app_id: &str) -> bool {
        locked(&self.runs).contains_key(app_id)
    }

    fn enter(&self, app_id: &str) -> Entered<'_> {
        let mut runs = locked(&self.runs);
        if let Some(existing) = runs.get(app_id) {
            return Entered::Joined(existing.clone());
        }
        let (tx, rx) = watch::channel(None);
        runs.insert(app_id.to_string(), rx);
        Entered::Owner(Slot {
            table: self,
            app_id: app_id.to_string(),
            tx,
            settled: false,
        })
    }
}

impl Slot<'_> {
    fn release(&self) {
        locked(&self.table.runs).remove(&self.app_id);
    }

    /// Settles the run: the entry goes first, so a Play after this one starts a fresh run, then the joiners are answered.
    fn settle(mut self, outcome: HeadOutcome) {
        self.release();
        self.tx.send_replace(Some(outcome));
        self.settled = true;
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if !self.settled {
            self.release();
            self.tx.send_replace(Some(HeadOutcome::NotStarted));
        }
    }
}

/// A joiner's wait for the owner's outcome.
async fn wait_for(mut rx: OutcomeRx) -> HeadOutcome {
    match rx.wait_for(Option::is_some).await {
        Ok(value) => value.clone().unwrap_or(HeadOutcome::NotStarted),
        Err(_) => HeadOutcome::NotStarted,
    }
}

// ---------------------------------------------------------------------------------------------
// The context
// ---------------------------------------------------------------------------------------------

/// Everything a head run reaches. Built by the shell at the 97.3 cutover; the tests build it from scripted ports.
///
/// It derives no `Debug` (T-28-04): it holds paths.
pub struct HeadCtx {
    /// The launch's own effects (session state, exe, placement, DRM read, facts, the op).
    pub ops: Arc<dyn HeadOps>,
    /// The engine services (97-09).
    pub engine: Arc<dyn EnginePorts>,
    /// What the bridge bottle settings are composed from (97-09).
    pub settings: Arc<dyn SettingsSource>,
    /// The notices (97-08).
    pub notices: Arc<dyn NoticePorts>,
    /// The fresh connectivity reading's port (97-08).
    pub connectivity: Arc<dyn ConnectivityPort>,
    /// The known-fix applier's effects (97-07).
    pub known_fix_ports: Arc<dyn KnownFixPorts>,
    /// The known-fix reader's context (97-07).
    pub known_fix: KnownFixCtx,
    /// The bridge crate's own context: the `.bridge` store and the user's home.
    pub bridge: BridgeCtx,
    /// The per-app runner registry 97.1 (DRM) and 97.2 (overlay) insert their entries into.
    pub runners: Arc<RunnerRegistry>,
    /// The DRM arm (97.1).
    pub drm: Arc<dyn DrmSeam>,
    /// The overlay arm (97.2).
    pub overlay: Arc<dyn OverlaySeam>,
    /// GameLib's app folder, which the DRM seam's setup names.
    pub app_folder: PathBuf,
    /// The runs in flight.
    pub in_flight: InFlight,
}

// ---------------------------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------------------------

/// `launchBridgeGame`: one bridged Play, from the gate to the launch op. A second call for an app already in flight joins the
/// first (G26): it sends the `alreadyLaunching` toast, starts nothing, and answers what the first run answers. The in-flight
/// entry is released when the first run settles.
pub async fn run(ctx: &Arc<HeadCtx>, app_id: &str, opts: HeadOptions) -> HeadOutcome {
    if !is_steam_app_id(app_id) {
        ctx.notices
            .warn("SteamGame: a bridge launch was asked for an id that is not a Steam app id");
        return HeadOutcome::NotStarted;
    }
    // The Rust shutdown contract: the registrant is taken before the token is read, so a drain that begins in between is
    // either seen here (and refuses the run) or waits for this run's registrant.
    let shutdown: &Shutdown = &ctx.bridge.shutdown;
    let _in_flight = shutdown.register(REGISTRANT);
    let quit = shutdown.token();
    if quit.is_cancelled() {
        ctx.notices
            .info("SteamGame: a bridge launch was not started: GameLib is quitting");
        return HeadOutcome::NotStarted;
    }
    // The one fixed start line the live gate greps for: the app id and no path (T-28-04).
    ctx.notices.info(&format!("bridge head [{app_id}]: start"));
    let slot = match ctx.in_flight.enter(app_id) {
        Entered::Joined(rx) => {
            ctx.notices.info(&format!(
                "SteamGame: appId {app_id} bridge launch already in progress; joining it instead of starting a second (G26)"
            ));
            notify_already_launching(&*ctx.notices, &title_of(ctx, app_id));
            return tokio::select! {
                biased;
                () = quit.cancelled() => HeadOutcome::NotStarted,
                outcome = wait_for(rx) => outcome,
            };
        }
        Entered::Owner(slot) => slot,
    };
    // A quit drops the gate where it stands: nothing it was waiting on is waited for, and nothing is sent after the cancel. The
    // slot answers the joiners "not started" and releases the app.
    let outcome = tokio::select! {
        biased;
        () = quit.cancelled() => {
            slot.settle(HeadOutcome::NotStarted);
            return HeadOutcome::NotStarted;
        }
        outcome = gate(ctx, app_id, &opts) => outcome,
    };
    // `syncBridgeRunning` after the run: the flag follows the live session, which a started launch has. Written while the slot
    // is still held, so it cannot land on top of the flag a next Play sets (97 WR-04).
    ctx.ops.set_running(app_id, ctx.ops.session_live(app_id));
    slot.settle(outcome.clone());
    outcome
}

/// One bridged Play from a plain thread over the installed head context: `Err(steambridge:not-ready)` before the shell
/// installed it, otherwise [`bridge_play_with`].
pub fn bridge_play(app_id: &str, opts: HeadOptions) -> Result<HeadOutcome, String> {
    let ctx = super::current().ok_or_else(|| super::NOT_READY.to_string())?;
    bridge_play_with(&ctx, app_id, opts)
}

/// One bridged Play from a plain thread over `ctx`: the head runs on the session runtime and the caller waits on a std
/// channel, never `block_on` inside a tokio context (97.3 RESEARCH Pitfall 4).
///
/// `Err(steambridge:wrong-thread)` when the caller is inside a tokio runtime (nothing is spawned),
/// `Err(steambridge:shutting-down)` once the quit began, `Err(steambridge:head-dropped)` when the run's task ended without
/// an answer. The head ends itself on the quit (its registrant and token), so the wait is bounded by the token.
pub fn bridge_play_with(
    ctx: &Arc<HeadCtx>,
    app_id: &str,
    opts: HeadOptions,
) -> Result<HeadOutcome, String> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(super::WRONG_THREAD.to_string());
    }
    if ctx.bridge.shutdown.token().is_cancelled() {
        return Err(super::SHUTTING_DOWN.to_string());
    }
    let runtime = crate::session::runtime::runtime()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let (ctx, app_id) = (Arc::clone(ctx), app_id.to_string());
    runtime.spawn(async move {
        let outcome = run(&ctx, &app_id, opts).await;
        let _ = tx.send(outcome);
    });
    rx.recv().map_err(|_| super::HEAD_DROPPED.to_string())
}

/// `runBridgeLaunch`: the settle's cancel, the running flag, the body, and the engine selection dropped for a launch that did
/// not start (a started launch keeps it until the process monitor's stop clears it).
async fn gate(ctx: &HeadCtx, app_id: &str, opts: &HeadOptions) -> HeadOutcome {
    // The previous run's exit settle may still be waiting to end this bottle's idle Wine services, or be doing it: let it
    // finish or never fire before this launch starts a session in the same bottle. The op cancels again in process, but the
    // known fixes run before it, so this early cancel keeps a pending settle from reaping what they spawn.
    ctx.ops.settle_cancel(app_id).await;
    ctx.ops.set_running(app_id, true);
    let outcome = body(ctx, app_id, opts).await;
    if !outcome.started() {
        drop_selection(ctx, app_id).await;
    }
    outcome
}

/// The game's title (`getGameInfo().title`): the library's, else the app id.
fn title_of(ctx: &HeadCtx, app_id: &str) -> String {
    let title = ctx.notices.library_title(app_id);
    if title.is_empty() {
        app_id.to_string()
    } else {
        title
    }
}

/// `dropEngineSelection`: never fails a launch; a rejected clear is logged.
async fn drop_selection(ctx: &HeadCtx, app_id: &str) {
    if ctx.engine.clear_selection(app_id).await.is_err() {
        ctx.notices.warn(&format!(
            "SteamGame: appId {app_id} could not drop its engine selection"
        ));
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// What the body knows once the exe is resolved and the arm decided.
struct Resolved {
    exe: PathBuf,
    offline: bool,
    bottle: String,
}

async fn body(ctx: &HeadCtx, app_id: &str, opts: &HeadOptions) -> HeadOutcome {
    let notices = &*ctx.notices;
    // G25: one fresh connectivity check at Play (the monitor can be stale); the launch-target read and the early offline
    // refusal both use this result.
    let connectivity = check_now(&*ctx.connectivity, &format!("launch {app_id}")).await;
    let offline = connectivity.offline;

    let Some(exe) = ctx.ops.resolve_launch_exe(app_id, offline).await else {
        notices.warn(&format!(
            "SteamGame: could not resolve a Windows launch executable for appId {app_id} -- not launching a bare/undefined path"
        ));
        ctx.ops.mark_failed(app_id).await;
        setup_required(notices, app_id, SetupReason::LaunchExeNotResolved);
        return HeadOutcome::NotStarted;
    };

    // D-UAT-24-02: a bridge-eligible game can be installed by a non-bridge path, so the resolved exe and the bottle may never
    // have been placed on disk. Firing wine at a missing exe is a silent no-op. A RECOVERABLE install-state mismatch, not a
    // bridge failure: no failed mark here, since that would poison the session against the very install the dialog steers to.
    let mut settings = match bridge_bottle_settings(&*ctx.settings, &ctx.runners, app_id) {
        Ok(view) => view,
        Err(word) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} bridge settings could not be composed: {word}"
            ));
            return HeadOutcome::NotStarted;
        }
    };
    let bottle = settings.wine_crossover_bottle.clone();
    if !ctx.ops.bottle_ready(&bottle) || !ctx.ops.file_exists(&exe) {
        notices.warn(&format!(
            "SteamGame: appId {app_id} is bridge-eligible and marked installed, but the bridge bottle/exe is absent on disk (installed via a non-bridge path) -- not firing wine at a non-existent exe (D-UAT-24-02)"
        ));
        setup_required(notices, app_id, SetupReason::BridgeNotInstalled);
        return HeadOutcome::NotStarted;
    }

    // Phase 56 (D-12): the steamclient-layer DRM mode branch, before any shim placement. The read is a read-only stamp of the
    // exe (the DRM boundary).
    let drm = ctx.ops.detect_launch_drm(&bottle, &exe);
    if drm.wrapper == Some(Wrapper::Steamstub) && drm.exe != exe {
        notices.info(&format!(
            "SteamGame: appId {app_id} SteamStub .bind found on a UE runtime exe"
        ));
    }
    let previous_runner = ctx.runners.get(app_id);
    // Only a DRM runner's absence changes the settings a TCP launch clears; an overlay entry is the overlay's.
    let had_drm_runner = ctx.runners.kind(app_id) == Some(RunnerKind::Drm);
    let wants_drm =
        resolve_bridge_mode(drm.wrapper, &drm.ceg_markers) == BridgeMode::SteamclientLayer;

    if opts.without_steam.is_some() && wants_drm {
        // A stale verdict: DRM mode needs Steam. The caller falls back to the Steam launch after this run settles, so no
        // notification and no terminal `done` here.
        notices.warn(&format!(
            "SteamGame: appId {app_id} needs Steam DRM mode; falling back to the normal Steam launch"
        ));
        return HeadOutcome::NeedsSteam;
    }
    // A direct launch must not rewrite the persisted bridge-mode verdict.
    if opts.without_steam.is_none() {
        let mode = if wants_drm {
            BridgeMode::SteamclientLayer
        } else {
            BridgeMode::Tcp
        };
        if write_mode_verdict(ctx.bridge.store.as_ref(), app_id, mode).is_err() {
            notices.warn(&format!(
                "SteamGame: appId {app_id} could not record its bridge mode"
            ));
        }
    }

    let resolved = Resolved {
        exe,
        offline,
        bottle,
    };

    // 97.3 gate G1: the game page's `wine --demo-status` probe boots this bottle's wineserver without the launch's sync
    // environment, and it retries after the session end below kills it. Held off for both arms until this body has
    // answered; a launch that spawned has marked the running-games ledger by then, which holds it off from there.
    let _page_probes = ctx.engine.hold_page_probes(&resolved.bottle).await;

    if wants_drm {
        return drm_arm(ctx, app_id, opts, &resolved, &drm).await;
    }

    // The TCP arm.
    let request = EngineRequest {
        app_id,
        title: &title_of(ctx, app_id),
        bottle: &resolved.bottle,
        offline,
    };
    let (choice, selection_reason) = select_launch_engine_reasoned(
        &*ctx.engine,
        notices,
        &*ctx.settings,
        &ctx.runners,
        &request,
    )
    .await;
    match choice {
        EngineChoice::Ready(view) => settings = *view,
        EngineChoice::Refused => {
            // The caller's half of a refusal (`gameBridgeLaunch.ts`): the terminal status. The selection is cleared once
            // more by the gate after this body answers (a refusal inside the engine's own selection cleared it already).
            send_launch_done(notices, app_id);
            return HeadOutcome::NotStarted;
        }
        EngineChoice::Failed(_) => {
            send_launch_done(notices, app_id);
            report_launch_failure(ctx, app_id, opts, "the engine selection failed").await;
            return HeadOutcome::NotStarted;
        }
    }

    // `drmLaunchSetup`'s `not-applicable` ended a registered runner of EITHER kind on every TCP launch, after the engine
    // choice: the previous launch's overlay clone outlives its session and outranks the engine selection and the stock
    // settings, so a launch that registers no runner of its own (overlay off, an engine override, without Steam, a failed
    // overlay preparation) would keep running on it (D-04, D-11). `previous_runner` still names it, for the wineserver end
    // the overlay preparation makes.
    if previous_runner.is_some() {
        ctx.runners.clear(app_id);
    }
    // The engine choice answered the DRM clone's settings; the overlay's preparation recomposes for an overlay entry itself.
    if had_drm_runner {
        match bridge_bottle_settings(&*ctx.settings, &ctx.runners, app_id) {
            Ok(view) => settings = view,
            Err(word) => {
                notices.warn(&format!(
                    "SteamGame: appId {app_id} bridge settings could not be composed: {word}"
                ));
                return HeadOutcome::NotStarted;
            }
        }
    }

    // Phase 60: on by default (D-01); with the overlay off a TCP-mode game runs on stock CrossOver exactly as before (D-04).
    // Runs on every TCP launch so a runner change always ends the old wineserver.
    // A facts read that fails here is the overlay's to log and go on from (`endPerGameBridgeBottleSessionWith` caught it); the
    // fire step reads them again and fails the launch if they still cannot be read.
    let facts = ctx.ops.bottle_facts(app_id).ok();
    let tcp = ctx
        .overlay
        .prepare_tcp(TcpOverlayRequest {
            app_id: app_id.to_string(),
            settings,
            previous_runner,
            selection_reason,
            overlay_off: opts.without_steam.is_some(),
            facts,
        })
        .await;
    let settings = tcp.settings;
    let overlay = tcp.overlay;

    if opts.without_steam.is_some() {
        // Nothing below runs for a direct launch: no shim, no verdict writes, no CEG refusal, no bridge helper, no cfg.
        notices.info(&format!(
            "SteamGame: launching appId {app_id} in its bridge bottle without Steam"
        ));
        return fire(
            ctx,
            app_id,
            opts,
            Fire {
                exe: resolved.exe,
                settings,
                arm: FireArm::Tcp {
                    helper: None,
                    overlay: None,
                },
                offline,
            },
        )
        .await;
    }

    placed_launch(ctx, app_id, opts, resolved, settings, overlay).await
}

/// The DRM arm: the install root, then the seam (97.1-10, two-phase). The seam owns the preflight, the setup, the other-session
/// guard and every refusal notice up to a ready launch; the one fire step starts it. This arm refuses only for an install root
/// that did not resolve, and sends the terminal `done` for a launch the op did not start.
async fn drm_arm(
    ctx: &HeadCtx,
    app_id: &str,
    opts: &HeadOptions,
    resolved: &Resolved,
    drm: &super::ports::LaunchDrm,
) -> HeadOutcome {
    let notices = &*ctx.notices;
    let install_root = resolve_bridge_game_install_root(
        &ctx.bridge.paths.user_home,
        &resolved.bottle,
        &resolved.exe,
    );
    let Some(install_root) = install_root else {
        notify_drm_mode_failed(
            notices,
            app_id,
            DrmStep::BottleStage,
            &normalise_cause("install root not resolved"),
        );
        // `maybeNotifyDrmModeFailed` sends no status; end the card.
        send_launch_done(notices, app_id);
        return HeadOutcome::NotStarted;
    };
    let installdir = install_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let prepared = ctx
        .drm
        .prepare(DrmSetupArgs {
            app_id: app_id.to_string(),
            app_folder: ctx.app_folder.clone(),
            bottle_name: resolved.bottle.clone(),
            exe_path: resolved.exe.clone(),
            install_root,
            installdir,
            drm_wrapper: drm.wrapper,
            ceg_markers: drm.ceg_markers.clone(),
            drm_exe: drm.exe.clone(),
            offline: resolved.offline,
        })
        .await;
    let ready = match prepared {
        // The seam sent every notice and the terminal `done` of a launch that did not become ready.
        DrmPrepared::NotStarted => return HeadOutcome::NotStarted,
        DrmPrepared::Ready(ready) => ready,
    };
    let outcome = fire(
        ctx,
        app_id,
        opts,
        Fire {
            exe: resolved.exe.clone(),
            settings: ready.settings.clone(),
            arm: FireArm::Drm(ready),
            // The TypeScript's DRM launch passed no `offline` to the op (`launchDrmModeGame`), so its payload said `false`
            // offline or not. The op reads the flag only to ensure a bridge helper, which a DRM launch does not have, so it
            // is inert here, and the recorded payload is kept to the byte.
            offline: false,
        },
    )
    .await;
    // WR-01 (quick 261029-m68): `done` is sent on every non-launch. A launch the op started is left alone, so the status the
    // session's process monitor sets is not clobbered. `done` is idempotent.
    if !outcome.started() {
        send_launch_done(notices, app_id);
    }
    outcome
}

// ---------------------------------------------------------------------------------------------
// The placement
// ---------------------------------------------------------------------------------------------

/// `PlaceShimReply`, narrowed: only the members the head reads.
struct PlaceReply {
    status: String,
    shim_path: Option<String>,
    shim_paths: Option<Vec<String>>,
    verdict: Option<Value>,
    arch: Option<String>,
    drm_wrapper: Option<String>,
    /// `None`: the reply carries no `drm` member. `Some(None)`: `drm: null` (parsed, not CEG). `Some(Some(markers))`: CEG.
    drm: Option<Option<Vec<String>>>,
}

fn is_strings(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|list| list.iter().all(Value::is_string))
}

fn strings_of(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn is_arch(value: &Value) -> bool {
    matches!(value.as_str(), Some("x86" | "x64"))
}

/// `isPlacedVerdict`: the members of a scan verdict a caller persists.
fn is_placed_verdict(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    matches!(
        object.get("status").and_then(Value::as_str),
        Some("clean" | "miss")
    ) && object.get("arch").is_some_and(is_arch)
        && object.get("missingSymbols").is_some_and(is_strings)
        && object
            .get("interfaceVersions")
            .and_then(Value::as_object)
            .is_some_and(|m| m.values().all(Value::is_string))
        && object.get("stubbedInterfaces").is_some_and(is_strings)
        && object
            .get("shimExportSetVersion")
            .is_some_and(Value::is_string)
        && object.get("scannedAt").is_some_and(Value::is_string)
}

fn has_valid_stamp(reply: &Map<String, Value>) -> bool {
    if let Some(arch) = reply.get("exeArch") {
        if !arch.is_null() && !is_arch(arch) {
            return false;
        }
    }
    if let Some(wrapper) = reply.get("drmWrapper") {
        if !matches!(wrapper.as_str(), Some("steamstub" | "none")) {
            return false;
        }
    }
    if let Some(drm) = reply.get("drm") {
        if !drm.is_null() {
            let ok = drm.as_object().is_some_and(|o| {
                o.get("kind").and_then(Value::as_str) == Some("ceg")
                    && o.get("markers").is_some_and(is_strings)
            });
            if !ok {
                return false;
            }
        }
    }
    true
}

fn is_place_reply(reply: &Map<String, Value>) -> bool {
    let has = |key: &str| reply.get(key);
    match has("status").and_then(Value::as_str) {
        Some("placed" | "already-placed") => {
            has("shimPath")
                .and_then(Value::as_str)
                .is_some_and(|p| !p.is_empty())
                && has("shimPaths").is_none_or(is_strings)
                && has("verdict").is_none_or(is_placed_verdict)
        }
        Some("placed-miss") => {
            has("shimPaths").is_some_and(is_strings)
                && has("verdict").is_some_and(is_placed_verdict)
        }
        Some("no-steam-api") => has("verdict").is_some_and(is_placed_verdict),
        Some("withheld") => {
            has("verdict").is_some_and(is_placed_verdict) && has("restored").is_some_and(is_strings)
        }
        Some("shim-not-built") => has("arch").is_some_and(is_arch),
        Some("error") => has("error").is_some_and(Value::is_string),
        _ => false,
    }
}

/// `parsePlaceShimReply`: a known status with its members and a stamp of the documented shapes passes; any other shape, a
/// rejection included, is an `error` placement that did not happen.
fn narrow_place_reply(raw: Result<Value, String>, notices: &dyn NoticePorts) -> PlaceReply {
    let malformed = || PlaceReply {
        status: "error".to_string(),
        shim_path: None,
        shim_paths: None,
        verdict: None,
        arch: None,
        drm_wrapper: None,
        drm: None,
    };
    let Ok(raw) = raw else {
        notices.warn("steambridge_place_shim: the reply is not a placement result");
        return malformed();
    };
    let Some(object) = raw.as_object() else {
        notices.warn("steambridge_place_shim: the reply is not a placement result");
        return malformed();
    };
    if !is_place_reply(object) || !has_valid_stamp(object) {
        notices.warn("steambridge_place_shim: the reply is not a placement result");
        return malformed();
    }
    PlaceReply {
        status: object["status"].as_str().unwrap_or_default().to_string(),
        shim_path: object
            .get("shimPath")
            .and_then(Value::as_str)
            .map(str::to_string),
        shim_paths: object.get("shimPaths").map(strings_of),
        verdict: object.get("verdict").cloned(),
        arch: object
            .get("arch")
            .and_then(Value::as_str)
            .map(str::to_string),
        drm_wrapper: object
            .get("drmWrapper")
            .and_then(Value::as_str)
            .map(str::to_string),
        drm: object.get("drm").map(|drm| {
            if drm.is_null() {
                None
            } else {
                Some(strings_of(&drm["markers"]))
            }
        }),
    }
}

/// `persistBridgeDrmSignal` (`bridgeInstallState.ts`): persists the placement's Steam DRM signal (`bridge.drm`) and decides
/// whether it is a dead end. An absent signal leaves the stored value alone; `null` (parsed, not CEG) clears a stale `ceg`.
/// Answers the CEG markers when the caller must stop, or `None`, including when the player forced the bridge (D-51-11),
/// which is logged and honoured.
fn persist_bridge_drm_signal(
    ctx: &HeadCtx,
    app_id: &str,
    drm: &Option<Option<Vec<String>>>,
) -> Option<Vec<String>> {
    let drm = drm.as_ref()?;
    let store = ctx.bridge.store.as_ref();
    let verdict_drm = drm.as_ref().map(|_| VerdictDrm::Ceg);
    if write_drm_verdict(store, app_id, verdict_drm).is_err() {
        ctx.notices.warn(&format!(
            "SteamGame: appId {app_id} could not record its DRM finding"
        ));
    }
    let markers = drm.as_ref()?;
    // Phase 57 detector 2: before the forced-bridge return so a forced title still reports (Pitfall 6). Fire and forget.
    ctx.ops.report_ceg(app_id);
    if read_bridge_verdict(store, app_id).is_some_and(|v| v.user_route == Some(UserRoute::Bridge)) {
        ctx.notices.warn(&format!(
            "SteamGame: launchBridgeGame found Steam CEG DRM for appId {app_id} ({} markers) but the user forced the bridge -- continuing",
            markers.len()
        ));
        return None;
    }
    Some(markers.clone())
}

/// The persisted interface-version pool a placement is given (`persistedInterfaceVersions`): the scan's own pool when it
/// holds anything, else the pool retained at the top level when the scan was auto-cleared (51-REVIEW WR-01), else the
/// scan's (empty) pool.
fn persisted_pool(verdict: Option<&BridgeVerdict>) -> Option<BTreeMap<String, String>> {
    let to_strings = |pool: &Map<String, Value>| -> BTreeMap<String, String> {
        pool.iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
            .collect()
    };
    let scan_pool = verdict
        .and_then(|v| v.scan.as_ref())
        .map(|scan| to_strings(&scan.interface_versions));
    match scan_pool {
        Some(pool) if !pool.is_empty() => Some(pool),
        scan_pool => verdict
            .and_then(|v| v.interface_versions.as_ref())
            .map(to_strings)
            .or(scan_pool),
    }
}

/// The persisted original fingerprints (`persistedOriginalFingerprints`): the scan's own map (even empty) describes the
/// current scan; the copy `clearBridgeScanVerdict` retained at the top level is the fallback.
fn persisted_fingerprints(
    verdict: Option<&BridgeVerdict>,
) -> Option<BTreeMap<String, PersistedFingerprint>> {
    let map = verdict
        .and_then(|v| v.scan.as_ref())
        .and_then(|scan| scan.original_fingerprints.as_ref())
        .or_else(|| verdict.and_then(|v| v.original_fingerprints.as_ref()))?;
    Some(
        map.iter()
            .map(|(key, f)| {
                (
                    key.clone(),
                    PersistedFingerprint {
                        size: f.size as u64,
                        sha1: f.sha1.clone(),
                    },
                )
            })
            .collect(),
    )
}

/// The TCP bridge route after the without-Steam arm: the placement and everything it decides.
async fn placed_launch(
    ctx: &HeadCtx,
    app_id: &str,
    opts: &HeadOptions,
    resolved: Resolved,
    settings: GameSettingsView,
    overlay: Option<OverlayLaunch>,
) -> HeadOutcome {
    let notices = &*ctx.notices;
    let store = ctx.bridge.store.as_ref();
    let Resolved {
        exe,
        offline,
        bottle,
    } = resolved;

    // D-51-01: a byte-identity no-op on every normal launch; real work only when the placed shim has gone stale. The
    // persisted pool and fingerprints are the placement's only source for an already-shimmed target.
    let persisted = read_bridge_verdict(store, app_id);
    let persisted_scan = persisted.as_ref().and_then(|v| v.scan.clone());
    let persisted_versions = persisted_pool(persisted.as_ref());
    let install_root = resolve_bridge_game_install_root(&ctx.bridge.paths.user_home, &bottle, &exe);
    let args = PlaceArgs {
        app_id: app_id.to_string(),
        game_exe_path: exe.to_string_lossy().into_owned(),
        bottle_name: Some(settings.wine_crossover_bottle.clone()),
        persisted_interface_versions: persisted_versions.clone(),
        persisted_original_fingerprints: persisted_fingerprints(persisted.as_ref()),
        game_install_root: install_root.map(|root| root.to_string_lossy().into_owned()),
    };
    let placed_raw = ctx.ops.place_shim(args).await;
    let placed_value = placed_raw.clone().unwrap_or(Value::Null);
    let placed = narrow_place_reply(placed_raw, notices);

    if placed.status == "shim-not-built" || placed.status == "error" {
        notices.warn(&format!(
            "SteamGame: launchBridgeGame could not (re)place the shim for appId {app_id}: {}",
            if placed.status == "error" {
                "error".to_string()
            } else {
                format!(
                    "shim-not-built (arch={})",
                    placed.arch.as_deref().unwrap_or("?")
                )
            }
        ));
        ctx.ops.mark_failed(app_id).await;
        // D-51-13: a missing Win64 shim is its own named reason: the target does not exist at all until 51-15.
        let reason = if placed.status == "shim-not-built" && placed.arch.as_deref() == Some("x64") {
            SetupReason::Win64NoShim
        } else {
            SetupReason::ShimRefreshFailed
        };
        setup_required(notices, app_id, reason);
        return HeadOutcome::NotStarted;
    }

    // 'placed', 'placed-miss' and 'no-steam-api' carry a fresh verdict to persist (D-51-07); 'already-placed' is a true no-op
    // with no verdict at all.
    if let Some(verdict) = &placed.verdict {
        if write_scan_verdict(store, app_id, verdict).is_err() {
            notices.warn(&format!(
                "SteamGame: appId {app_id} could not record its scan verdict"
            ));
        }
    }

    // A fresh `drmWrapper: none` clears a stale persisted `steamstub`, so the persisted scan stays honest.
    if placed.drm_wrapper.as_deref() == Some("none")
        && placed.verdict.is_none()
        && persisted_scan
            .as_ref()
            .is_some_and(|scan| scan.drm_wrapper.is_some())
    {
        // The stored scan as it is (never a re-serialised copy: its absent members would read as `null`, which the shape
        // refuses), less the one member.
        let stored = store
            .bridge_record(app_id)
            .and_then(|record| record.get("scan").cloned());
        if let Some(Value::Object(mut scan)) = stored {
            scan.remove("drmWrapper");
            if write_scan_verdict(store, app_id, &Value::Object(scan)).is_ok() {
                notices.info(&format!(
                    "SteamGame: cleared stale persisted drmWrapper=steamstub for appId {app_id} (fresh scan says none)"
                ));
            }
        }
    }

    // Quick 261024-br4: an already-installed Steam CEG title would otherwise idle ~30s and exit silently. The bottle is NOT
    // removed (launch never deletes). A forced 'bridge' proceeds.
    if let Some(markers) = persist_bridge_drm_signal(ctx, app_id, &placed.drm) {
        notices.warn(&format!(
            "SteamGame: launchBridgeGame found Steam CEG DRM in the exe for appId {app_id} ({} markers) -- CEG needs the Windows Steam client, which a bridge bottle does not have; not launching",
            markers.len()
        ));
        ctx.ops.mark_failed(app_id).await;
        setup_required(notices, app_id, SetupReason::DrmWrapped);
        return HeadOutcome::NotStarted;
    }

    // CR-04: already-installed titles self-heal a wrong persisted 'none'.
    reconcile_prescreen(&ctx.bridge, app_id, &placed_value);

    // D-51-09: a title that imports nothing from steam_api(64).dll has nothing for the bridge helper to interpose on (and a
    // withheld shim has no helper either): launch directly, with no helper ensure and no cfg.
    if placed.status == "no-steam-api" || placed.status == "withheld" {
        let line = if placed.status == "withheld" {
            let gaps = placed
                .verdict
                .as_ref()
                .map(|v| strings_of(&v["missingSymbols"]).join(", "))
                .unwrap_or_default();
            format!(
                "SteamGame: launching appId {app_id} via the Steam bridge bottle directly (shim withheld: coverage gaps {gaps}, no helper)"
            )
        } else {
            format!(
                "SteamGame: launching appId {app_id} via the Steam bridge bottle directly (no-steam-api, no helper)"
            )
        };
        notices.info(&line);
        return fire(
            ctx,
            app_id,
            opts,
            Fire {
                exe,
                settings,
                arm: FireArm::Tcp {
                    helper: None,
                    overlay,
                },
                offline,
            },
        )
        .await;
    }

    // D-51-09: the shim's interface-version pool goes to the cfg: the FRESH verdict's own pool when this call just placed
    // one, else the previously persisted pool (the shim itself did not change).
    let pool: Vec<(String, String)> = match placed
        .verdict
        .as_ref()
        .and_then(|v| v["interfaceVersions"].as_object())
    {
        Some(fresh) => fresh
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
            .collect(),
        None => persisted_versions
            .map(|pool| pool.into_iter().collect())
            .unwrap_or_default(),
    };
    // The shim reads the cfg beside its own module, so the op writes it beside every shim path.
    let shim_paths = match (&placed.shim_paths, &placed.shim_path) {
        (Some(paths), _) => paths.clone(),
        (None, Some(path)) => vec![path.clone()],
        (None, None) => Vec::new(),
    };
    // Before the game starts: a function it imports and the shim lacks is a likely crash. Read back from the store, so an
    // `already-placed` shim (an install's own placement) is covered too.
    notify_missing_imports(
        notices,
        store,
        app_id,
        read_bridge_verdict(store, app_id).as_ref(),
    );
    notices.info(&format!(
        "SteamGame: launching appId {app_id} via the Steam bridge"
    ));
    fire(
        ctx,
        app_id,
        opts,
        Fire {
            exe,
            settings,
            arm: FireArm::Tcp {
                helper: Some(HelperParts {
                    shim_paths,
                    // Spike 034: the tier-2 profile's shimFeatures ride in the same cfg.
                    fix_lines: shim_feature_cfg_lines(&ctx.known_fix, app_id),
                    interface_versions: pool,
                }),
                overlay,
            },
            offline,
        },
    )
    .await
}

// ---------------------------------------------------------------------------------------------
// The fire step
// ---------------------------------------------------------------------------------------------

/// What the fire step is handed (`fireBridgeWineLaunch`'s arguments).
struct Fire {
    exe: PathBuf,
    settings: GameSettingsView,
    arm: FireArm,
    offline: bool,
}

/// What the arm adds to the one fire step.
enum FireArm {
    /// The TCP arms: the helper's parts (`None` for a launch without a helper) and the overlay's launch payload.
    Tcp {
        helper: Option<HelperParts>,
        overlay: Option<OverlayLaunch>,
    },
    /// The steamclient-layer DRM arm: what the seam made ready. No helper of GameLib's; its overlay tokens ride in the ready value.
    Drm(Box<DrmReady>),
}

/// `reportLaunchFailure`: a failed head step. A direct-launch failure must not poison the bridge route for this session.
///
/// `step` is one of this module's own fixed words (never the port's error text, which may carry a path: T-28-04).
async fn report_launch_failure(ctx: &HeadCtx, app_id: &str, opts: &HeadOptions, step: &str) {
    ctx.notices.warn(&format!(
        "SteamGame: bridge launch failed for appId {app_id}: {step}"
    ));
    if opts.without_steam.is_some() {
        push_direct_launch_notice(&*ctx.notices, app_id, DirectLaunchNotice::Failed);
        return;
    }
    ctx.ops.mark_failed(app_id).await;
    setup_required(&*ctx.notices, app_id, SetupReason::BridgeLaunchFailed);
}

/// The environment variable that names `WINEDEBUG` channels for a DRM launch (dev-only diagnosis, 56-20). Read once per launch,
/// here at the head; only an allowlisted value reaches the environment ([`drm_wine_debug_from_env`]).
const DRM_WINEDEBUG_ENV: &str = "GAMELIB_DRM_WINEDEBUG";

/// What an arm makes of the launch settings before the op's input is built.
struct Armed {
    settings: GameSettingsView,
    helper: Option<HelperParts>,
    /// The overlay's shim lines; `None` is no overlay.
    overlay: Option<Vec<String>>,
    wine_log: Option<String>,
    /// The DRM arm's trace file and command parts.
    drm: Option<(PathBuf, Vec<String>)>,
}

/// What the DRM branch of the fire step adds to the launch.
struct DrmFire {
    /// The launch settings: the runner restored, the DRM environment in.
    settings: GameSettingsView,
    /// `[...wrapper args, <helper's C:\ path>, <game's C:\ path>]`.
    command_parts: Vec<String>,
    /// The wine log beside the trace file, under the confined trace root.
    wine_log: Option<String>,
    /// The overlay arm of the op's input: an empty shim-line list exactly when overlay tokens were merged into the
    /// environment (the TypeScript's `overlayInjected`, wire `overlay: {shimLines: []}`), else none (97.2-06).
    overlay: Option<Vec<String>>,
}

/// The DRM branch of `fireBridgeWineLaunch`, after the known fixes and the DLL overrides: one runner per bottle (D-11), the
/// DRM environment and command parts, the allowlisted `WINEDEBUG`, the anchor and the launch line, and the wine log.
///
/// `Err` is the TypeScript's own cause word (a field the environment refused), which the caller reports as `bottle-stage`.
fn drm_fire(
    notices: &dyn NoticePorts,
    app_folder: &Path,
    app_id: &str,
    ready: &DrmReady,
    mut launch_settings: GameSettingsView,
    wine_debug: Option<&str>,
) -> Result<DrmFire, &'static str> {
    // One runner per bottle (D-11): a known fix must not swap it back.
    if launch_settings.wine_version.bin != ready.settings.wine_version.bin {
        notices.warn(&format!(
            "SteamGame: a launch step changed the wine runner for appId {app_id}; restoring the DRM clone runner (D-11)"
        ));
        launch_settings.wine_version = ready.settings.wine_version.clone();
        launch_settings.wine_prefix = ready.settings.wine_prefix.clone();
    }
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let env = build_drm_launch_environment(&DrmEnvInput {
        app_id: app_id.to_string(),
        trace_file: text(&ready.trace_file),
        mac_steam_client_dir: text(&ready.mac_steam_client_dir),
        steam_dir_host: text(&ready.steam_dir_host),
        windows_dll_dir: ready.windows_dll_dir.clone(),
        unix_dll_dir: ready.unix_dll_dir.clone(),
        base: launch_settings.environment_options.clone(),
        overlay_tokens: ready.overlay_tokens.clone(),
        wine_debug: wine_debug.map(str::to_string),
        helper_win_path: ready.helper_win_path.clone(),
        game_win_path: ready.game_win_path.clone(),
    })?;
    launch_settings.environment_options = env.env;
    if let Some(channels) = drm_wine_debug_from_env(wine_debug) {
        notices.info(&format!(
            "SteamGame: drm launch appId {app_id}: WINEDEBUG={channels} (GAMELIB_DRM_WINEDEBUG)"
        ));
    }
    notices.info(&ready.anchor_line);
    notices.info(&format!(
        "SteamGame: launching appId {app_id} in steamclient-layer DRM mode (helper={}, crossover={}, client={}, form={})",
        ready.helper_win_path, ready.crossover, ready.client, ready.launch_form
    ));
    // The wine log's path is the head's: beside the trace file, sharing its stamp (Pitfall 3), under the confined trace root.
    let wine_log = drm_wine_log_path(app_folder, app_id, ready.launch_id)
        .map(|path| path.to_string_lossy().into_owned());
    if wine_log.is_some() {
        notices.info(&format!(
            "SteamGame: drm launch appId {app_id}: wine log beside the trace file"
        ));
    }
    Ok(DrmFire {
        settings: launch_settings,
        command_parts: env.command_parts,
        wine_log,
        overlay: (!ready.overlay_tokens.is_empty()).then(Vec::new),
    })
}

/// `fireBridgeWineLaunch`: prepares one launch and sends it to the op. Answers whether the game's wine process was started:
/// the op's `started`, `NotStarted` for a refusal (the op sent its own notices) and for a head step that failed before the op.
///
/// The one copy of the fire step: the TCP arms and the DRM arm (97.1-10) differ only in what [`FireArm`] adds.
async fn fire(ctx: &HeadCtx, app_id: &str, opts: &HeadOptions, fire: Fire) -> HeadOutcome {
    let Fire {
        exe,
        settings: settings_in,
        arm,
        offline,
    } = fire;
    let notices = &*ctx.notices;

    // The bridge bottle settings are the global settings plus the bottle fields, so the game's own per-game env never reached
    // a bridge launch. Folded in before the known fixes and the overlay merge, so both see the user's values.
    let user_env = match ctx.ops.user_game_env(app_id) {
        Ok(env) => env,
        Err(_) => {
            notices.warn(&format!(
                "SteamGame: could not read per-game env for appId {app_id}"
            ));
            Vec::new()
        }
    };
    let bridge_settings = with_user_game_env(settings_in, &user_env);
    let bottle = bridge_settings.wine_crossover_bottle.clone();

    // The install root decides whether the op arms a launch deadline and starts a process monitor at all.
    let install_root = resolve_bridge_game_install_root(
        &ctx.bridge.paths.user_home,
        &bridge_settings.wine_crossover_bottle,
        &exe,
    );
    if install_root.is_none() {
        notices.warn(&format!(
            "SteamGame: launchBridgeGame could not resolve an install root for appId {app_id} -- no process monitor started, helper will outlive the game until app quit"
        ));
    }

    // quick 261024-tny: the known-fixes hook, on every launch (D2: verbs re-run, no ledger). The applier never fails by
    // contract, so a fix problem can never reach the failure report below.
    let fixed = apply(
        &*ctx.known_fix_ports,
        &ctx.known_fix,
        app_id,
        bridge_settings.clone(),
        install_root.as_deref(),
        Some(&exe),
    )
    .await;
    // Before the per-title table, so the bottle is read as earlier launches left it.
    apply_godot_default(&*ctx.known_fix_ports, &ctx.known_fix, app_id, &fixed, &exe).await;
    // 53-19 (D-53-06): the measured per-title DLL override in this appId's own bridge bottle. Never fails either.
    let launch_settings =
        apply_dll_overrides(&*ctx.known_fix_ports, &ctx.known_fix, app_id, fixed).await;
    // quick 261230-tzd: the game's own `steam://` links reach Mac Steam. Never fails either.
    register_steam_links(
        &*ctx.known_fix_ports,
        &ctx.known_fix,
        app_id,
        &launch_settings,
    )
    .await;

    // The DRM arm's cloud download rode in its ready value; the TCP arm's rides the op's answer.
    let drm_cloud = match &arm {
        FireArm::Drm(ready) => Some(ready.cloud),
        FireArm::Tcp { .. } => None,
    };

    // What the arm adds: the TCP arms merge the overlay (Phase 60: `injected` is true only where overlay tokens were actually
    // applied to this launch); the DRM arm restores its runner and builds its environment, which carries the overlay tokens the DRM seam handed it.
    let armed = match arm {
        FireArm::Tcp { helper, overlay } => {
            let merged = ctx
                .overlay
                .merge_for_launch(OverlayMergeRequest {
                    app_id: app_id.to_string(),
                    settings: launch_settings,
                    overlay,
                })
                .await;
            Armed {
                settings: merged.settings,
                helper,
                overlay: merged.injected.then_some(merged.shim_lines),
                wine_log: merged.wine_log,
                drm: None,
            }
        }
        FireArm::Drm(ready) => {
            let wine_debug = std::env::var(DRM_WINEDEBUG_ENV).ok();
            match drm_fire(
                notices,
                &ctx.app_folder,
                app_id,
                &ready,
                launch_settings,
                wine_debug.as_deref(),
            ) {
                Ok(drm) => Armed {
                    settings: drm.settings,
                    helper: None,
                    overlay: drm.overlay,
                    wine_log: drm.wine_log,
                    drm: Some((ready.trace_file.clone(), drm.command_parts)),
                },
                Err(cause) => {
                    notify_drm_mode_failed(
                        notices,
                        app_id,
                        DrmStep::BottleStage,
                        &normalise_cause(cause),
                    );
                    return HeadOutcome::NotStarted;
                }
            }
        }
    };
    let Armed {
        settings: launch_settings,
        helper,
        overlay: overlay_lines,
        wine_log,
        drm,
    } = armed;

    // Real Steam starts the game in the install root (or the launch entry's `workingdir`), not the exe's own dir.
    let launch_cwd = ctx
        .ops
        .launch_working_dir(app_id)
        .or_else(|| install_root.clone())
        .or_else(|| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();

    // The arguments Steam starts the game with (Portal's `-game portal`). A launch without Steam brings the same ones in its
    // verdict, and they are appended to the command parts there.
    let steam_args = if opts.without_steam.is_none() {
        ctx.ops.launch_arguments(app_id)
    } else {
        Vec::new()
    };
    if !steam_args.is_empty() {
        notices.info(&format!(
            "SteamGame: appId {app_id} has {} Steam launch argument(s)",
            steam_args.len()
        ));
    }
    let (drm_trace, mut command_parts) = match drm {
        // The helper starts the game with the rest of its own command line.
        Some((trace, mut command_parts)) => {
            command_parts.extend(steam_args);
            (Some(trace), command_parts)
        }
        None => (
            None,
            launch_command_parts(
                &ctx.known_fix,
                app_id,
                &exe,
                install_root.as_deref(),
                &steam_args,
            ),
        ),
    };

    // The user's arguments go last. The op appends a launch without Steam's own after the command parts, so there they
    // follow those instead.
    let mut without_steam = opts.without_steam.clone();
    without_steam
        .as_mut()
        .unwrap_or(&mut command_parts)
        .extend(opts.user_args.iter().cloned());

    // A head step that fails before the op began a session: only the engine selection the head registered is left to drop.
    let facts = match ctx.ops.bottle_facts(app_id) {
        Ok(facts) => facts,
        Err(_) => {
            drop_selection(ctx, app_id).await;
            report_launch_failure(ctx, app_id, opts, "the bottle facts could not be read").await;
            return HeadOutcome::NotStarted;
        }
    };

    let parts = LaunchParts {
        app_id: app_id.to_string(),
        offline,
        title: title_of(ctx, app_id),
        exe_path: exe.to_string_lossy().into_owned(),
        install_root: install_root.map(|root| root.to_string_lossy().into_owned()),
        helper,
        settings: launch_settings,
        redist_settings: bridge_settings,
        command_parts,
        start_folder: launch_cwd.to_string_lossy().into_owned(),
        facts,
        without_steam,
        drm: drm_trace.is_some(),
        overlay: overlay_lines,
        wine_log,
        drm_trace,
    };
    // The last step before the op, so every refusal above costs the user no script run.
    if !ctx.ops.before_script(app_id, &bottle).await {
        notices.warn(&format!(
            "SteamGame: appId {app_id} was not launched: its before script could not be started"
        ));
        send_launch_done(notices, app_id);
        return HeadOutcome::NotStarted;
    }
    let answer = ctx.ops.launch(parts).await;
    if !answer.started {
        ctx.ops.after_script(app_id);
        return HeadOutcome::NotStarted;
    }

    // The game is started: Rust's session is live. What follows is bookkeeping, and nothing in it reads as a failed launch.
    // D-51-02/D-51-04: the helper is ready or has fallen back to identity-only, so the game IS running; this is where any
    // limited functionality is logged and notified. Re-reads the verdict fresh so the placement's own write is reflected.
    if let Some(status) = answer.helper {
        let verdict = read_bridge_verdict(ctx.bridge.store.as_ref(), app_id);
        notify_bridge_limited(
            notices,
            ctx.bridge.store.as_ref(),
            app_id,
            verdict.as_ref(),
            status == FALLBACK_IDENTITY,
            answer.cloud.is_ready(),
        );
    }
    // 261230-vn4: the game is running; say so when its cloud saves are not.
    match drm_cloud {
        Some(verdict) => notify_drm_cloud_stale(notices, app_id, verdict),
        None => notify_cloud_off(notices, app_id, answer.cloud),
    }
    if opts.without_steam.is_some() {
        notices.info(&format!(
            "launch without Steam started for appId {app_id}: kind bridge"
        ));
    }
    HeadOutcome::Started {
        generation: answer.generation,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_malformed_place_reply_is_an_error_placement() {
        struct Quiet;
        impl NoticePorts for Quiet {
            fn copy(&self, _: &str, d: &str, _: &Map<String, Value>) -> String {
                d.to_string()
            }
            fn info(&self, _: &str) {}
            fn warn(&self, _: &str) {}
            fn notify(&self, _: &str, _: &str) {}
            fn raise_main_window(&self) {}
            fn new_ack_id(&self) -> String {
                String::new()
            }
            fn track_ack(&self, _: &str, _: &str) {}
            fn show_dialog(&self, _: &str, _: &str, _: &str) -> bool {
                true
            }
            fn claim_drm_notice(&self, _: &str) -> bool {
                true
            }
            fn send_frame(&self, _: &str, _: Value) {}
            fn send_status(&self, _: Value) {}
            fn library_title(&self, _: &str) -> String {
                String::new()
            }
            fn next_notice_seq(&self) -> Result<Value, String> {
                Err(String::new())
            }
            fn notice_seq_last(&self) -> f64 {
                0.0
            }
            fn set_notice_seq_last(&self, _: f64) {}
        }
        for raw in [
            Err("rejected".to_string()),
            Ok(json!({ "status": "whatever" })),
            Ok(json!({ "status": "placed" })),
            Ok(json!({ "status": "shim-not-built", "arch": "arm" })),
            Ok(json!({ "status": "error" })),
            Ok(json!({ "status": "already-placed", "shimPath": "/s", "drm": { "kind": "x" } })),
        ] {
            let reply = narrow_place_reply(raw, &Quiet);
            assert_eq!(reply.status, "error");
        }
        let ok = narrow_place_reply(
            Ok(json!({ "status": "shim-not-built", "arch": "x64", "drm": null })),
            &Quiet,
        );
        assert_eq!(ok.status, "shim-not-built");
        assert_eq!(ok.drm, Some(None));
    }

    /// A [`NoticePorts`] that keeps the info lines and says nothing else.
    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl NoticePorts for Lines {
        fn copy(&self, _: &str, d: &str, _: &Map<String, Value>) -> String {
            d.to_string()
        }
        fn info(&self, line: &str) {
            locked(&self.0).push(line.to_string());
        }
        fn warn(&self, line: &str) {
            locked(&self.0).push(line.to_string());
        }
        fn notify(&self, _: &str, _: &str) {}
        fn raise_main_window(&self) {}
        fn new_ack_id(&self) -> String {
            String::new()
        }
        fn track_ack(&self, _: &str, _: &str) {}
        fn show_dialog(&self, _: &str, _: &str, _: &str) -> bool {
            true
        }
        fn claim_drm_notice(&self, _: &str) -> bool {
            true
        }
        fn send_frame(&self, _: &str, _: Value) {}
        fn send_status(&self, _: Value) {}
        fn library_title(&self, _: &str) -> String {
            String::new()
        }
        fn next_notice_seq(&self) -> Result<Value, String> {
            Err(String::new())
        }
        fn notice_seq_last(&self) -> f64 {
            0.0
        }
        fn set_notice_seq_last(&self, _: f64) {}
    }

    fn settings_on(wine: &str, prefix: &str) -> GameSettingsView {
        serde_json::from_value(json!({
            "wineVersion": { "bin": wine, "name": "wine", "type": "crossover" },
            "wineCrossoverBottle": "GameLibSteamBridge-206060",
            "winePrefix": prefix,
            "enviromentOptions": [{ "key": "FROM_USER", "value": "1" }],
        }))
        .expect("settings decode")
    }

    fn drm_ready() -> DrmReady {
        DrmReady {
            cloud: crate::helper::cloud_sync::CloudVerdict::NOT_ASKED,
            settings: settings_on("/runner/CrossOver/bin/wine", "/runner/prefix"),
            anchor_line: "[bridge-drm] appId=206060".to_string(),
            trace_file: PathBuf::from("/app/steam-bridge/drm/trace/206060-77.log"),
            launch_id: 77,
            helper_win_path: "C:\\Program Files (x86)\\Steam\\steam.exe".to_string(),
            game_win_path: "C:\\Game\\game.exe".to_string(),
            mac_steam_client_dir: PathBuf::from("/mac/Steam/Contents/MacOS"),
            launch_form: "bin/wine+CX_BOTTLE".to_string(),
            steam_dir_host: PathBuf::from("/bottle/drive_c/Program Files (x86)/Steam"),
            windows_dll_dir: "/runner/lib/wine/x86_64-windows".to_string(),
            unix_dll_dir: "/runner/lib/wine/x86_64-unix".to_string(),
            crossover: "26.3.0.39832".to_string(),
            client: "1761084000".to_string(),
            overlay_tokens: vec![],
        }
    }

    fn env_of(settings: &GameSettingsView, key: &str) -> Option<String> {
        settings
            .environment_options
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value.clone())
    }

    /// 97.2-06 (RESEARCH Pitfall 2, delta 6): the DRM fire step hands the ready value's overlay tokens to the environment (the
    /// player's own entries stay first) and sets the overlay arm exactly when there are tokens (`overlayInjected`, wire
    /// `overlay: {shimLines: []}`); with none, the arm is off.
    #[test]
    fn drm_fire_carries_the_overlay_tokens_and_arm() {
        let notices = Lines::default();
        let mut ready = drm_ready();
        ready.overlay_tokens = vec![
            "DYLD_INSERT_LIBRARIES='/gamelib/overlay_shim.dylib'".to_string(),
            "SteamOverlayGameId=206060".to_string(),
        ];
        let fired = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &ready,
            settings_on("/runner/CrossOver/bin/wine", "/runner/prefix"),
            None,
        )
        .expect("the DRM environment builds");
        assert_eq!(fired.overlay, Some(Vec::new()), "the overlay arm is on");
        let cx_env = env_of(&fired.settings, "CX_ENV").expect("the tokens reach CX_ENV");
        assert!(
            cx_env.ends_with(
                "DYLD_INSERT_LIBRARIES='/gamelib/overlay_shim.dylib' SteamOverlayGameId=206060"
            ),
            "{cx_env}"
        );
        assert_eq!(
            env_of(&fired.settings, "FROM_USER").as_deref(),
            Some("1"),
            "the player's own entries stay"
        );

        let plain = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &drm_ready(),
            settings_on("/runner/CrossOver/bin/wine", "/runner/prefix"),
            None,
        )
        .expect("the DRM environment builds");
        assert_eq!(plain.overlay, None, "no tokens, no overlay arm");
        assert!(env_of(&plain.settings, "CX_ENV").is_none());
    }

    #[test]
    fn a_known_fix_that_swaps_the_runner_is_put_back_on_the_drm_runner() {
        let notices = Lines::default();
        let swapped = settings_on("/other/wine", "/other/prefix");
        let fired = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &drm_ready(),
            swapped,
            None,
        )
        .expect("the DRM environment builds");
        assert_eq!(
            fired.settings.wine_version.bin,
            "/runner/CrossOver/bin/wine"
        );
        assert_eq!(fired.settings.wine_prefix, "/runner/prefix");
        // The user's own entries stay, and the DRM ones are in.
        assert_eq!(env_of(&fired.settings, "FROM_USER").as_deref(), Some("1"));
        assert_eq!(
            env_of(&fired.settings, "SteamAppId").as_deref(),
            Some("206060")
        );
        assert!(locked(&notices.0)
            .iter()
            .any(|line| line.contains("restoring the DRM clone runner (D-11)")));
    }

    #[test]
    fn the_runner_a_fix_left_alone_is_not_rewritten_or_reported() {
        let notices = Lines::default();
        let same = settings_on("/runner/CrossOver/bin/wine", "/kept/prefix");
        let fired = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &drm_ready(),
            same,
            None,
        )
        .expect("builds");
        assert_eq!(fired.settings.wine_prefix, "/kept/prefix");
        assert!(!locked(&notices.0)
            .iter()
            .any(|line| line.contains("restoring")));
    }

    #[test]
    fn winedebug_comes_only_from_an_allowlisted_value() {
        let notices = Lines::default();
        let with = |value: Option<&str>| {
            drm_fire(
                &notices,
                Path::new("/app"),
                "206060",
                &drm_ready(),
                settings_on("/runner/CrossOver/bin/wine", ""),
                value,
            )
            .expect("builds")
        };
        let allowed = with(Some("+loaddll,err+all"));
        assert_eq!(
            env_of(&allowed.settings, "WINEDEBUG").as_deref(),
            Some("+loaddll,err+all")
        );
        for refused in ["$(reboot)", "+all;rm", "a b", ""] {
            assert_eq!(
                env_of(&with(Some(refused)).settings, "WINEDEBUG"),
                None,
                "{refused:?}"
            );
        }
        assert_eq!(env_of(&with(None).settings, "WINEDEBUG"), None);
    }

    #[test]
    fn the_wine_log_sits_beside_the_trace_file_with_its_stamp_and_the_lines_come_in_order() {
        let notices = Lines::default();
        let fired = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &drm_ready(),
            settings_on("/runner/CrossOver/bin/wine", ""),
            None,
        )
        .expect("builds");
        // Joined segment by segment, as the head joins it: a real trace root is a host path.
        let log = ["steam-bridge", "drm", "trace", "206060-77.wine.log"]
            .iter()
            .fold(PathBuf::from("/app"), |dir, part| dir.join(part));
        assert_eq!(fired.wine_log.as_deref(), log.to_str());
        assert_eq!(
            fired.command_parts,
            vec![
                "--dll=steamclient=n;steamclient64=n;lsteamclient=b".to_string(),
                "C:\\Program Files (x86)\\Steam\\steam.exe".to_string(),
                "C:\\Game\\game.exe".to_string(),
            ]
        );
        let lines = locked(&notices.0).clone();
        let anchor = lines
            .iter()
            .position(|l| l == "[bridge-drm] appId=206060")
            .expect("the anchor is logged");
        let launching = lines
            .iter()
            .position(|l| l.contains("in steamclient-layer DRM mode (helper="))
            .expect("the DRM launch line is logged");
        assert!(anchor < launching);
        // T-28-04: no line names a path of the user's machine but the anchor, which is the byte contract.
        assert!(lines
            .iter()
            .filter(|l| *l != "[bridge-drm] appId=206060")
            .all(|l| !l.contains("/app/") && !l.contains("/mac/")));
    }

    #[test]
    fn a_field_the_environment_refuses_is_the_typescripts_own_cause() {
        let notices = Lines::default();
        let mut ready = drm_ready();
        ready.trace_file = PathBuf::from("relative.log");
        let refused = drm_fire(
            &notices,
            Path::new("/app"),
            "206060",
            &ready,
            settings_on("/runner/CrossOver/bin/wine", ""),
            None,
        );
        assert_eq!(refused.err(), Some("invalid DRM launch input: traceFile"));
    }

    #[tokio::test]
    async fn a_run_dropped_before_it_settles_releases_its_app() {
        let table = InFlight::new();
        let Entered::Owner(slot) = table.enter("206060") else {
            panic!("the first entry owns the run");
        };
        let Entered::Joined(rx) = table.enter("206060") else {
            panic!("the second entry joins");
        };
        assert_eq!(table.len(), 1);
        drop(slot);
        assert!(table.is_empty());
        assert_eq!(wait_for(rx).await, HeadOutcome::NotStarted);
        // A later Play owns a fresh run.
        assert!(matches!(table.enter("206060"), Entered::Owner(_)));
    }
}
