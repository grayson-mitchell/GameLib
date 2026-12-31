//! The ports a bridged session's process monitor runs against (96.2-03).
//!
//! Three small seams, each answering one thing the TypeScript `bottleProcessMonitor.ts` reached through its deps:
//! the process listing ([`ProcessLister`], the `processListing` call), the window raiser ([`WindowRaiser`], the
//! boot-owned `windowRaiser.raise`) and the runs-for-me store's session record ([`PlaySessions`],
//! `recordPlaySession`). The frontend the monitor pushes its `gameStatusUpdate` frames through is the one the install
//! ops use, [`gamelib_steaminstall::ports::Frontend`].
//!
//! 96.2-05 adds the five ports a fired launch deadline's effects run against: [`SessionDeadline`] (the engine's
//! timer), [`BottleControl`] (the 96.1 stop and settle family), [`HelperControl`], [`SessionLibrary`] (the per-game
//! state a session reads and writes) and [`SessionDialogs`]. The ones that block (a kill, a helper stop, an engine
//! op) answer a future: the production port runs the work on a plain OS thread of its own (never `spawn_blocking`,
//! 96.1 CR-01), and a test port answers at once.
//!
//! 96.2-08 adds the launch's last two ports: [`RedistRun`] (the shared-redist pass, `redist::install_op` in production)
//! and [`WineLaunch`] (the wine child of the game, spawned from data and never awaited), with [`WineLaunchSpec`],
//! [`WineChild`] and [`WineExit`].
//!
//! Nothing here reads a path, spawns a process or derives `Debug` (T-28-04): a listing is every process's command line
//! on the machine, so it is handed to the monitor and dropped, never logged.
//!
//! The no-op defaults [`crate::session::SessionCtx::new`] builds with are private to the crate: a context nobody
//! filled has a lister that fails by name, so a monitor started on it gives up after
//! [`crate::session::monitor::MAX_CONSECUTIVE_LISTING_FAILURES`] polls instead of watching nothing silently.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steaminstall::ports::Frontend;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{Map, Value};

use super::registry::Generation;
use crate::bottle::stop::StopAnswer;
use crate::bottle::BottleFacts;
use crate::helper::cloud_sync::CloudVerdict;
use crate::helper::ready::ReadyStatus;
use crate::helper::secret::Secret;
use crate::ports::BridgeEngine;

/// The failure word a listing answers when `ps` and the `pgrep` fallback both failed. The detail of the failure is the
/// port's to log (a word, never a command line).
pub const LISTING_UNAVAILABLE: &str = "listing-unavailable";

/// One poll's process listing.
pub trait ProcessLister: Send + Sync + 'static {
    /// The text of `ps -axo pid=,command=`, or the `pgrep -lf .` fallback's when `ps` cannot run (it prints the same
    /// `pid command` lines), one process per line. `Err` carries a fixed word when both failed; the monitor counts it
    /// as one failed poll.
    fn list(&self) -> BoxFuture<Result<String, &'static str>>;
}

/// The game's processes as one poll of the monitor matched them.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct GameProcesses {
    /// The matched pids, as `ps` printed them.
    pub pids: Vec<String>,
    /// The distinct `.exe` names of the matched commands, in order of first appearance.
    pub process_names: Vec<String>,
}

/// Answers the processes the monitor matched on its latest poll, `None` once the monitor is over. Called from any
/// thread; quick, never blocking.
pub type LatestProcesses = Arc<dyn Fn() -> Option<GameProcesses> + Send + Sync>;

/// What the monitor hands the window raiser for a game it has just seen start.
#[derive(Clone)]
pub struct RaiseTarget {
    /// `bridge:<appId>` (`bottled-steam:<appId>` for a bottled session): the raiser's log context.
    pub context: String,
    /// The matched pids, as `ps` printed them.
    pub pids: Vec<String>,
    /// The distinct `.exe` names of the matched commands, in order of first appearance.
    pub process_names: Vec<String>,
    /// The game's processes now. The first match can be a stub that never owns a window (Unreal's `<Game>.exe` starts
    /// `<Game>-Win64-Shipping.exe` a second later), so a raiser that tries again reads this first (quick 261230-i41).
    pub latest: LatestProcesses,
}

/// Brings the game's window to the front (quick/261024-g3m). Best effort: it never fails and never blocks the monitor.
pub trait WindowRaiser: Send + Sync + 'static {
    /// Fire and forget: an implementation that waits for a window starts its own task and ends it on the shutdown
    /// token. It calls `raised` once, at the first window it raised, and never when it raised none.
    fn raise(&self, app_id: &str, target: &RaiseTarget, raised: RaisedSink);
}

/// What a [`WindowRaiser`] calls at the first window it raised (quick 261224-e7i). Called from any thread; quick, never
/// blocking.
pub type RaisedSink = Arc<dyn Fn() + Send + Sync>;

/// The runs-for-me session record (quick 261029-mkz, U-2).
pub trait PlaySessions: Send + Sync + 'static {
    /// A session of `duration_ms` (first match to the game's exit) ended with the game gone. The monitor calls it only
    /// for a session of at least [`crate::session::monitor::RUNS_FOR_ME_AUTO_THRESHOLD_MS`]; whether the game's record
    /// changes (only an unset game becomes `auto`) is the implementation's, and it pushes `runsForMeChanged` itself.
    fn record(&self, app_id: &str, duration_ms: u64);
}

/// The launch scripts of a Steam game GameLib starts itself (quick 261229-txd): the "Before launch" and "After exit"
/// settings. One run of a game owes at most one after script: `before` and `owe` note it, the first `after` runs it. What is
/// owed when GameLib quits is settled at the next start.
pub trait GameScripts: Send + Sync + 'static {
    /// Runs `app_id`'s before script to its exit, waiting first (bounded) for a previous run's after script. `prefix` is
    /// the bottle a bridged game runs in. `true` when the launch goes on: the after script is then owed. `false` when
    /// the script could not be started: nothing is owed, and the user has been told when the script is missing.
    fn before(&self, app_id: &str, prefix: Option<PathBuf>) -> BoxFuture<bool>;
    /// Notes the after script of a game that was started before this GameLib was (a session picked up at boot).
    fn owe(&self, app_id: &str, prefix: Option<PathBuf>);
    /// The game GameLib started itself runs as process `pid` (`stamp`: its start time) from `install_path`, by which the next
    /// start knows whether it is still open. Not called for a bridged game: its bottle answers that.
    fn started(&self, _app_id: &str, _pid: u32, _stamp: Option<u64>, _install_path: &str) {}
    /// The game is over, or never started: runs the owed after script in the background. A no-op when none is owed.
    fn after(&self, app_id: &str);
}

/// The engine's launch deadline timer, as a session arms and cancels it (96.2-05). One deadline per appId (the engine
/// key): arming again supersedes the earlier one.
pub trait SessionDeadline: Send + Sync + 'static {
    /// Arms the deadline of `app_id` for the engine's 180 s. `effect` runs once, when the timer fires and its
    /// generation claim wins; never after a cancel, a supersede or the quit. It must not block: it hands its work to
    /// the session runtime and returns ([`crate::session::effects::deadline_effect`]). `Err` carries a fixed word
    /// (the engine refused: not an engine key, not shared, no runtime); the launch goes on without a deadline.
    fn arm(&self, app_id: &str, effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String>;
    /// Cancels the deadline of `app_id` (`cancelLaunchDeadline`); `true` when one was armed.
    fn cancel(&self, app_id: &str, reason: CancelReason) -> bool;
    /// Stands the deadline down because no process monitor started (59-REVIEW CR-01), cancelling it with
    /// [`CancelReason::MonitorUnavailable`]; `true` when one was armed.
    fn stand_down(&self, app_id: &str) -> bool;
}

/// The 96.1 stop and settle family at its channel boundary (`steambridge_bottle_stop`, `steambridge_bottle_settle`).
pub trait BottleControl: Send + Sync + 'static {
    /// The deadline kill (`wineserver -k` of the app's own bottle, then the reap), bounded by `timeout_ms`, with the
    /// facts the session record kept. `true` only when a `wineserver -k` ran to its end. Never fails.
    fn kill(&self, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> BoxFuture<bool>;
    /// Stop: ends the app's bottle, answering what happened.
    fn stop(&self, app_id: &str, facts: &BottleFacts) -> BoxFuture<StopAnswer>;
    /// Schedules the exit settle of `bottle`; `false` when nothing was scheduled.
    fn settle_schedule(&self, app_id: &str, bottle: &str) -> bool;
    /// Cancels the pending settle and waits for a running one (bounded); `true` when none is left running.
    fn settle_cancel(&self, app_id: &str) -> BoxFuture<bool>;
}

/// What the helper's ensure answers a launch (96.2-07): the TypeScript `helperReady` reduced to the three arms the
/// launch tells apart. It derives no formatting trait: the ready arm holds the launch secret.
pub enum EnsureAnswer {
    /// The helper is ready (`ready` or `fallback-identity`): its port, and the per-spawn secret the cfg writer
    /// puts beside the exe. The secret goes to the cfg writer and nowhere else (T-96-34).
    Ready {
        status: ReadyStatus,
        port: u16,
        secret: Secret,
        /// The Steam Cloud verdict the helper was spawned under (261230-vn4), for the head's notice.
        cloud: CloudVerdict,
    },
    /// The helper answered, and it is not ready: the status word of the answer (`unreachable`, `not-inited`,
    /// `steam-not-running`, ...).
    NotReady { status: String },
    /// The ensure was rejected (a quit racing the Play, a `helper:*` spawn word, the context not installed): a fixed
    /// word that says nothing about this game's bridge.
    Rejected(&'static str),
}

/// The native helper's lifecycle, as a session reaches it.
pub trait HelperControl: Send + Sync + 'static {
    /// Makes sure the helper of `app_id` is up and ready for a launch (`steambridge_helper_ensure`). The production
    /// port runs the readiness machine on a plain OS thread of its own (it waits, up to 60 s for Steam); a test port
    /// answers at once.
    /// `game_running`: a game process of the appId's last launch is alive, the one case in which a live helper with
    /// cloud on may be reused (261230-vn4).
    fn ensure(&self, app_id: &str, offline: bool, game_running: bool) -> BoxFuture<EnsureAnswer>;

    /// Stops `app_id`'s helper only when it serves Steam Cloud ([`crate::helper::registry::Registry::stop_if_cloud_ready`]):
    /// for a session that ends without the game having been ended.
    fn stop_cloud(&self, app_id: &str) -> BoxFuture<bool>;
    /// Stops the helper `app_id`'s session uses; `true` when one was stopped. A failure reads as `false`.
    fn stop(&self, app_id: &str) -> BoxFuture<bool>;
}

/// The game processes a bottled Stop ends (96.3-06, OD-B): the stamped pids the monitor recorded as the game's own, and
/// nothing else.
///
/// The production port runs `gamelib_proc::kill_tree::terminate_stamped_pids` on a plain OS thread of its own (it waits up
/// to a grace), ending at the shutdown token; a test port records the pids it is handed. Each pid is signalled alone, and
/// only while its start-time stamp is the recorded one: a pid reused by another process is not signalled.
pub trait GameKiller: Send + Sync + 'static {
    /// Ends exactly `pids`, politely and then by force for what is still ours after the grace. Answers how many were
    /// signalled (a pid already gone, reused or refused is not).
    fn terminate(&self, pids: Vec<StampedPid>) -> BoxFuture<usize>;
}

/// What a quit runs to end one bridged session's whole per-game bottle (D-964-07, gap 96.4-09-G1): the wineserver the
/// user's Stop would choose for that session, the environment it runs with and the bottle's directory. Resolved while
/// the launch runs ([`crate::bottle::stop::quit_kill_for`]) and kept on the session's record, because an exit drain
/// may make no engine op. It derives no formatting trait (T-28-04): it holds paths.
#[derive(Clone)]
pub struct QuitKill {
    /// The wineserver binary, absolute.
    pub wineserver: String,
    /// The environment the Stop's chooser pairs with that wineserver (`CX_ROOT` or `USER`).
    pub env: Vec<(String, String)>,
    /// The per-game bottle's directory: the `WINEPREFIX` the kill runs in.
    pub prefix: PathBuf,
}

/// The quit's per-bottle `wineserver -k` (D-964-07, superseding 96.2's "the quit drain spawns nothing" for per-game
/// bridge bottles only).
///
/// Called only from the exit drain's own thread, synchronous. The production port (96.4-16) runs `<wineserver> -k` with
/// `WINEPREFIX` set to the kill's `prefix` for every kill concurrently through `gamelib_proc::spawn::run_exit_helpers`
/// inside `bound`. It is never an engine op and never the session runtime: the drain runs after the shutdown token is
/// cancelled and may make neither.
pub trait QuitWineserver: Send + Sync + 'static {
    /// Runs every kill inside `bound` and answers how many ran to an exit.
    fn kill_all(&self, kills: Vec<QuitKill>, bound: Duration) -> usize;
}

/// The quit wineserver of a context nobody filled: runs nothing.
pub(crate) struct NoQuitWineserver;

impl QuitWineserver for NoQuitWineserver {
    fn kill_all(&self, _kills: Vec<QuitKill>, _bound: Duration) -> usize {
        0
    }
}

/// The per-game state a session reads and writes: the bridge-running flag, the game's title, the engine selection
/// and the bridge-failed mark.
pub trait SessionLibrary: Send + Sync + 'static {
    /// Marks `app_id`'s bridge as failed for this session (`steamlib_bridge_failed`, `markBridgeFailedThisSession`):
    /// the next Play does not try the bridge again until the mark is cleared.
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()>;
    /// Sets or clears the bridge-running flag of `app_id` (the owner's bridge-session set).
    fn set_running(&self, app_id: &str, running: bool);
    /// The game's title, for a dialog's `{{title}}`. The appId when it is not known.
    fn title(&self, app_id: &str) -> String;
    /// The log label of the engine selection `app_id`'s launch holds now (`engine=crossover build=25.0.0 ...`), `None`
    /// once it is cleared. A label names no path.
    fn selection_label(&self, app_id: &str) -> Option<String>;
    /// Drops the engine selection of `app_id` (`engine_selection_clear`), through the engine.
    fn clear_selection(&self, app_id: &str) -> BoxFuture<()>;
}

/// The dialog and notification a session shows.
pub trait SessionDialogs: Send + Sync + 'static {
    /// Shows the engine dialog `kind` (the `[engine-notice]` tag, e.g. `didnt-start`) with the catalogue copy
    /// `title_key` and `body_key` rendered with `params`, and notifies the OS. Best effort; never blocks.
    fn show(
        &self,
        app_id: &str,
        kind: &str,
        title_key: &str,
        body_key: &str,
        params: &Map<String, Value>,
    );

    /// Shows the engine dialog `kind` whose title is `title` as plain text (the game's own title, the TypeScript's
    /// `steamGame.getGameInfo().title`) and whose body is the catalogue copy `body_key`, rendered with `params` plus a
    /// `reason` parameter that is the catalogue copy `reason_key` rendered first (96.3-03: the CrossOver-required
    /// dialog, `gamelib:steam.engine.reason.*` inside `gamelib:steam.engine.crossoverRequired.bottled`). Best effort;
    /// never blocks. A port that shows no titled dialog keeps the default, which shows nothing.
    fn show_titled(
        &self,
        app_id: &str,
        kind: &str,
        title: &str,
        body_key: &str,
        reason_key: &str,
        params: &Map<String, Value>,
    ) {
        let _ = (app_id, kind, title, body_key, reason_key, params);
    }
}

/// One launch's call of [`SaveSync::before_game`].
pub struct SaveSyncStart {
    pub app_id: String,
    /// The game's title, for the question to the player.
    pub title: String,
    pub generation: Generation,
    /// Steam's download finished, so its folder holds the latest saves. Nothing is copied without it.
    pub cloud_ready: bool,
    /// The game of the last launch is still running: its files are not touched.
    pub game_running: bool,
    /// `false` once a Stop or a newer launch took the session.
    pub still_current: Arc<dyn Fn() -> bool + Send + Sync>,
}

/// What [`SaveSync::before_game`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSyncOutcome {
    /// The game has no save folder to copy, or none may be copied now.
    Nothing,
    /// Both copies are in step; the game's changes go out after play.
    Synced,
    /// The player chose to play without syncing, or the launch ended meanwhile.
    Declined,
    /// The copy failed, and the session goes on without it.
    Failed,
}

/// The save folders Steam syncs itself, copied between Mac Steam and the bottle (quick 261231-ia7).
pub trait SaveSync: Send + Sync + 'static {
    /// Before the game starts and after Steam's download. It can wait for the player's answer.
    fn before_game(&self, start: SaveSyncStart) -> BoxFuture<SaveSyncOutcome>;
    /// After the game ended and before its helper stops, which is when Steam uploads. `true` when a copy ran, which
    /// can take a while. Does nothing for a session [`SaveSync::before_game`] did not answer `Synced` for.
    fn after_game(&self, app_id: &str, generation: Generation) -> BoxFuture<bool>;
}

/// The shared-redist pass as the launch runs it (96.1 carry-forward c, 96.2-08): the op's arguments in, its reply out. The
/// production port is `redist::install_op` wrapped to take JSON. It is synchronous and may run for minutes (it
/// downloads), so the launch calls it on a plain OS thread of its own and never on a runtime thread.
pub trait RedistRun: Send + Sync + 'static {
    /// Runs the pass for `args` (`{ appId, bottleSettings, allowLogon, wineserverBinDir? }`). `Err` carries the op's own
    /// fixed word; the launch goes on whatever it answers.
    fn run(&self, args: &Value) -> Result<Value, String>;
}

/// Which spawn class a wine launcher is started in (96.3-03, D-07, PD-02).
///
/// `Helper` (the bridged launcher) is a child GameLib runs for its own purposes: its own process group, a `ChildSet`
/// entry and a reaper, so it stops with GameLib. `Game` is for what must outlive GameLib. The bottled launcher
/// (`-applaunch`, which starts the bottle's `steam.exe` or hands the request to one already running, and through it the
/// game) is `Game` on PD-02, decided 2026-12-12 in 96.4-02 by operator preference: a game outlives the launcher that
/// started it under every other launcher, so a bottled game started from GameLib survives a GameLib quit. The decision
/// is not TypeScript parity (the OD-D quit observation of the TS build was blocked, and its code default was `Helper`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WineSpawnClass {
    /// Stops with GameLib (the bridged launcher, D-07).
    Helper,
    /// Outlives GameLib (the bottled launcher, PD-02).
    Game,
}

/// What the wine launcher is started with: the game's `runWineCommand` call, as data (D-06). It derives no formatting
/// trait (T-28-04): it holds paths and a command.
pub struct WineLaunchSpec {
    /// The appId the child belongs to.
    pub app_id: String,
    /// The session the child belongs to.
    pub generation: Generation,
    /// The final launch settings the TypeScript head produced.
    pub settings: GameSettingsView,
    /// The wine command's parts, exactly the input's: the only argv the launch builds from.
    pub command_parts: Vec<String>,
    /// The folder the child starts in.
    pub start_folder: String,
    /// `false`: the launch never waits for the game (RESEARCH Pattern 2).
    pub wait: bool,
    /// The proton verb the command runs with (`run`).
    pub proton_verb: &'static str,
    /// The prefix check is skipped: the bottle is the app's own per-game bottle.
    pub skip_prefix_check: bool,
    /// The wine log the child's output is appended to (the overlay arm), `None` for no sink.
    pub wine_log: Option<String>,
    /// The child's output is forwarded to the launch log as cleaned shim-trace lines (the overlay arm).
    pub forward_shim_trace: bool,
    /// Told the launcher's pid, stamped, as soon as the child has started (96.2-13). The spawn answers before the
    /// child exists in production (it starts on a task), so the pid arrives here and nowhere else; the launch's own sink
    /// records it on the session as [`super::registry::PidKind::WineChild`], which is what lets a quit end exactly this
    /// process.
    pub pid_sink: PidSink,
    /// Told, at most once, that the launcher's output carried Wine's crash line (quick 261224-e7i). The launch's own sink
    /// notes it on the session, so a quick end of a game that crashed is still reported; a bottled spawn's records nothing.
    pub crash_sink: CrashSink,
    /// The spawn class the launcher is started in: `Helper` for a bridged game (D-07, stops with GameLib), `Game` for
    /// the bottled launcher (PD-02, decided 2026-12-12 in 96.4-02: a bottled game outlives a GameLib quit).
    pub spawn_class: WineSpawnClass,
}

/// What a [`WineLaunchSpec`] hands the launcher's stamped pid to ([`WineLaunchSpec::pid_sink`]). Called from any thread;
/// quick, never blocking.
pub type PidSink = Arc<dyn Fn(StampedPid) + Send + Sync>;

/// What a [`WineLaunchSpec`] tells that Wine printed its crash line ([`WineLaunchSpec::crash_sink`]). Called from any
/// thread; quick, never blocking.
pub type CrashSink = Arc<dyn Fn() + Send + Sync>;

/// How the wine child ended. The launch hands it to the session's exit reactions (96.2-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WineExit {
    /// The exit code. `None` when a signal ended the child or it never ran.
    pub code: Option<i32>,
    /// A fixed word when the child could not be waited for (never a path or a command).
    pub error: Option<String>,
}

/// The spawned wine launcher.
pub struct WineChild {
    /// Resolves when the child has ended. `'static`, so the launch can hand it to a session-runtime task; it holds
    /// nothing of the spawn's arguments.
    pub exit: BoxFuture<WineExit>,
}

/// Spawns the wine child of a bridged game. Spawns from data only: no shell, no argv built from anything but
/// [`WineLaunchSpec::command_parts`] (T-96.2-16). The production port goes through `gamelib-wine`'s command prepare and
/// `gamelib-proc`; a test port records the spec.
pub trait WineLaunch: Send + Sync + 'static {
    /// Starts the child and answers at once: it never waits for the game. `Err` carries a fixed word.
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String>;
}

/// The frontend of a context nobody filled: drops every frame.
pub(crate) struct NoFrontend;

impl Frontend for NoFrontend {
    fn emit(&self, _channel: &str, _payload: Value) {}
    fn bus(&self, _event: &str, _payload: Value) {}
}

/// The lister of a context nobody filled: every poll fails by name.
pub(crate) struct NoLister;

impl ProcessLister for NoLister {
    fn list(&self) -> BoxFuture<Result<String, &'static str>> {
        Box::pin(async { Err(LISTING_UNAVAILABLE) })
    }
}

/// The raiser of a context nobody filled.
pub(crate) struct NoRaiser;

impl WindowRaiser for NoRaiser {
    fn raise(&self, _app_id: &str, _target: &RaiseTarget, _raised: RaisedSink) {}
}

/// The play-session record of a context nobody filled.
pub(crate) struct NoPlaySessions;

impl PlaySessions for NoPlaySessions {
    fn record(&self, _app_id: &str, _duration_ms: u64) {}
}

/// The deadline of a context nobody filled: every arm is refused by name, so a launch runs with no deadline.
pub(crate) struct NoDeadline;

impl SessionDeadline for NoDeadline {
    fn arm(&self, _app_id: &str, _effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
        Err("no-deadline-port".to_string())
    }
    fn cancel(&self, _app_id: &str, _reason: CancelReason) -> bool {
        false
    }
    fn stand_down(&self, _app_id: &str) -> bool {
        false
    }
}

/// The bottle control of a context nobody filled: kills nothing.
pub(crate) struct NoBottleControl;

impl BottleControl for NoBottleControl {
    fn kill(&self, _app_id: &str, _facts: &BottleFacts, _timeout_ms: u64) -> BoxFuture<bool> {
        Box::pin(async { false })
    }
    fn stop(&self, _app_id: &str, _facts: &BottleFacts) -> BoxFuture<StopAnswer> {
        Box::pin(async { StopAnswer::Absent })
    }
    fn settle_schedule(&self, _app_id: &str, _bottle: &str) -> bool {
        false
    }
    fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { true })
    }
}

/// The helper control of a context nobody filled.
pub(crate) struct NoHelperControl;

impl HelperControl for NoHelperControl {
    fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
    }

    fn ensure(&self, _app_id: &str, _offline: bool, _running: bool) -> BoxFuture<EnsureAnswer> {
        Box::pin(async { EnsureAnswer::Rejected(crate::ops::NOT_READY) })
    }
    fn stop(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
    }
}

/// The game killer of a context nobody filled: signals nothing.
pub(crate) struct NoGameKiller;

impl GameKiller for NoGameKiller {
    fn terminate(&self, _pids: Vec<StampedPid>) -> BoxFuture<usize> {
        Box::pin(async { 0 })
    }
}

/// The library of a context nobody filled.
pub(crate) struct NoSessionLibrary;

impl SessionLibrary for NoSessionLibrary {
    fn mark_failed(&self, _app_id: &str) -> BoxFuture<()> {
        Box::pin(async {})
    }
    fn set_running(&self, _app_id: &str, _running: bool) {}
    fn title(&self, app_id: &str) -> String {
        app_id.to_string()
    }
    fn selection_label(&self, _app_id: &str) -> Option<String> {
        None
    }
    fn clear_selection(&self, _app_id: &str) -> BoxFuture<()> {
        Box::pin(async {})
    }
}

/// The save copy of a context nobody filled: nothing to copy.
pub(crate) struct NoSaveSync;

impl SaveSync for NoSaveSync {
    fn before_game(&self, _start: SaveSyncStart) -> BoxFuture<SaveSyncOutcome> {
        Box::pin(async { SaveSyncOutcome::Nothing })
    }
    fn after_game(&self, _app_id: &str, _generation: Generation) -> BoxFuture<bool> {
        Box::pin(async { false })
    }
}

/// The dialogs of a context nobody filled.
pub(crate) struct NoDialogs;

impl SessionDialogs for NoDialogs {
    fn show(&self, _: &str, _: &str, _: &str, _: &str, _: &Map<String, Value>) {}
}

/// The engine of a context nobody filled: every op is refused by name.
pub(crate) struct NoEngine;

impl BridgeEngine for NoEngine {
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Err("no-engine-port".to_string())
    }
}

/// The shared-redist pass of a context nobody filled: refused by name, so a launch goes on without it.
pub(crate) struct NoRedistRun;

impl RedistRun for NoRedistRun {
    fn run(&self, _args: &Value) -> Result<Value, String> {
        Err("no-redist-port".to_string())
    }
}

/// The wine launcher of a context nobody filled: refused by name, so nothing is ever started.
pub(crate) struct NoWineLaunch;

/// A [`GameScripts`] that records what a session asks of it.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct RecordingScripts(pub std::sync::Mutex<Vec<String>>);

#[cfg(test)]
impl RecordingScripts {
    fn note(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
    pub(crate) fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl GameScripts for RecordingScripts {
    fn before(&self, app_id: &str, _prefix: Option<PathBuf>) -> BoxFuture<bool> {
        self.note(format!("before {app_id}"));
        Box::pin(async { true })
    }
    fn owe(&self, app_id: &str, prefix: Option<PathBuf>) {
        let bottle = prefix.and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
        self.note(format!("owe {app_id} {}", bottle.unwrap_or_default()));
    }
    fn after(&self, app_id: &str) {
        self.note(format!("after {app_id}"));
    }
}

/// [`GameScripts`] of a context nobody filled: no script, and every launch goes on.
pub struct NoGameScripts;

impl GameScripts for NoGameScripts {
    fn before(&self, _app_id: &str, _prefix: Option<PathBuf>) -> BoxFuture<bool> {
        Box::pin(async { true })
    }
    fn owe(&self, _app_id: &str, _prefix: Option<PathBuf>) {}
    fn after(&self, _app_id: &str) {}
}

impl WineLaunch for NoWineLaunch {
    fn spawn(&self, _spec: WineLaunchSpec) -> Result<WineChild, String> {
        Err("no-wine-port".to_string())
    }
}
