//! The bridge arm of the bottle process monitor, in Rust (96.2-03, STM-04; the TypeScript is
//! `bottleProcessMonitor.ts`, `kind: 'bridge'`).
//!
//! A monitor polls the process listing for the game's own processes and reports three things: the game started
//! (`playing`, one window raise), the game is gone (`done`, [`MonitorEvents::on_stopped`]), or the listing is
//! unavailable. It has no deadline on the first match (LD-4: a Steam block the user waits out still resolves); the
//! launch deadline lives in the engine (96.2-05). The bottled-Steam arm is the same monitor (96.3-02) plus one thing a
//! bridged monitor never does: with [`MonitorSpec::waiting`] set, a monitor that has matched no game after 20 s reads the
//! bottle's Steam logs on a blocking thread and sends the `steamBottleLaunchWaiting` frame ([`crate::bottled::waiting`],
//! 96.3-06).
//!
//! **Matching is the TypeScript rule, not `gamelib_engine::launch::watch::matches`** (RESEARCH Pitfall 6): a
//! lowercased command is the game's when it STARTS with the Windows `C:\<path under drive_c>\` form of the install
//! path (what CrossOver's wrapper prints) or with the host install path (what a plain Wine engine prints), and does not
//! end in a Steam client binary name. The engine's matcher also accepts a prefix after whitespace, a quote or `=`, and
//! derives more forms; the recordings (`sibling-bottle-process-never-matches`, `windows-path-form-matches-case-
//! insensitively`, `steam-client-binary-never-matches`) pin the narrower rule. The `ps` line parse itself is the
//! engine's [`parse_ps_line`], which the TypeScript `parsePsLine` is the twin of.
//!
//! **One state, claimed under one lock.** The TypeScript could rely on one thread between awaits; a session task here
//! runs beside the launcher-exit check and Stop, so every transition (first match, game gone, launcher exited before a
//! match, give-up, Stop, supersede) is a claim on [`Stage`] made under the state lock, and only the claim's winner sends
//! anything. That is what makes "exactly one terminal `done` per monitor" and "`onStopped` at most once" hold under
//! concurrency, and it keeps a late event of an ended monitor from speaking. The lock is never held across an await, a
//! callback, a frame or a port call.
//!
//! **No effect after the quit began (Pitfall 3).** Each monitor's [`CancellationToken`] is a child of the app-wide
//! shutdown token, so a quit ends the poll loop at its next wait; an in-flight listing that finishes after the cancel is
//! found by an explicit `is_cancelled` check on the shutdown token before every frame, callback, raise and record, so a
//! monitor sends nothing while the app is quitting. A monitor holds no [`gamelib_core::shutdown::Registrant`] of its
//! own: polling is not work that must finish, and the session record holds the one `steambridge-session` registrant.
//!
//! **Matched pids carry start-time stamps.** Each newly matched game pid is recorded on the session as a
//! [`PidKind::Game`] [`SessionPid`] stamped with [`gamelib_proc::probe::start_time`], so the no-spawn quit stop
//! (96.2-13) signals only a process that is still the one the monitor saw. A pid with no stamp (it ended before it was
//! read) is not recorded.
//!
//! Secret hygiene (T-28-04): a command line is a path and arguments, so a log line here names an appId, a count or a
//! word, never a command. Nothing derives `Debug`.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_engine::launch::process_listing::parse_ps_line;
use gamelib_proc::kill_tree::StampedPid;
use serde_json::json;
use tokio::time::{timeout, Instant};
use tokio_util::sync::CancellationToken;

use super::ports::{GameProcesses, LatestProcesses, RaiseTarget, RaisedSink};
use super::registry::{Generation, Kind, Phase, PidKind, SessionPid};
use super::server_watch::{listed_pids, ServerState, ServerStep, ServerWatch};
use super::{runtime, SessionCtx};
use crate::bottled::waiting::{self, WaitingSpec};

/// How often the monitor polls (`DEFAULT_POLL_INTERVAL_MS`).
pub const POLL_INTERVAL_MS: u64 = 1500;

/// After this much time with no match the poll slows to [`NO_MATCH_BACKOFF_INTERVAL_MS`], to cut `ps` churn during a
/// long Steam block the user has walked away from. LD-4: it only slows the loop, it never gives up on the first match.
pub const NO_MATCH_BACKOFF_AFTER_MS: u64 = 10 * 60 * 1000;

/// The poll interval once the no-match backoff has begun.
pub const NO_MATCH_BACKOFF_INTERVAL_MS: u64 = 10 * 1000;

/// The bounded-cost guard: this many failed listings in a row end the monitor with [`StopReason::PsUnavailable`]
/// (`MAX_CONSECUTIVE_SPAWN_FAILURES`). A listing that fails counts once whether `ps`, `pgrep` or both failed.
pub const MAX_CONSECUTIVE_LISTING_FAILURES: u32 = 20;

/// A session of at least this long (first match to the game's exit) is handed to
/// [`super::ports::PlaySessions::record`]: it can mark an unset game "Runs for me" (`RUNS_FOR_ME_AUTO_THRESHOLD_MS`).
pub const RUNS_FOR_ME_AUTO_THRESHOLD_MS: u64 = 60_000;

/// Steam's own client binaries: a command ending in one is never the game, even under the install path. Belt and
/// braces (they live outside `steamapps\common`), kept as the TypeScript has it. Compared lowercased.
pub const STEAM_CLIENT_PROCESS_NAMES: [&str; 4] = [
    "steam.exe",
    "steamwebhelper.exe",
    "SteamSetup.exe",
    "GameOverlayUI.exe",
];

/// The channel of the status frames the monitor pushes.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// Why a monitor stopped on its own (261206-cqj).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// A matched game process was seen and then every one of them disappeared.
    GameGone,
    /// The launcher exited and no game process was ever matched.
    LauncherExitedBeforeMatch,
    /// The monitor gave up listing processes.
    PsUnavailable,
}

impl StopReason {
    /// The TypeScript word of the reason (`BottleMonitorStopReason`).
    pub fn as_str(self) -> &'static str {
        match self {
            StopReason::GameGone => "game-gone",
            StopReason::LauncherExitedBeforeMatch => "launcher-exited-before-match",
            StopReason::PsUnavailable => "ps-unavailable",
        }
    }
}

/// What a monitor reports to its session. A panicking callback is caught and logged, so it can never stop the
/// monitor's own cleanup.
pub trait MonitorEvents: Send + Sync + 'static {
    /// The first time a process of the game is seen. At most once, and never after the monitor was cancelled or the
    /// quit began.
    fn on_first_match(&self);
    /// The monitor gave up listing processes. The game may well be running, so a caller holding a launch deadline
    /// must stand it down; [`MonitorEvents::on_stopped`] follows with [`StopReason::PsUnavailable`].
    fn on_unavailable(&self);
    /// The monitor ended on its own, once. Never for a [`MonitorHandle::cancel`], a [`MonitorHandle::stop`], a
    /// superseding start or [`stop_all_monitors`].
    fn on_stopped(&self, reason: StopReason);
}

/// What a monitor watches.
pub struct MonitorSpec {
    /// The appId.
    pub app_id: String,
    /// The session this monitor belongs to: its phase and pids are recorded on that generation only.
    pub generation: Generation,
    /// The game's install directory, inside the bottle's `drive_c`.
    pub install_path: PathBuf,
    /// The per-game bottle directory.
    pub bottle_dir: PathBuf,
    /// The dead-wineserver watch, `None` for a session that has none (a bottle that is not the app's own per-game
    /// one). The monitor counts the ticks; the watch learns the server and ends the session.
    pub server_watch: Option<Arc<dyn ServerWatch>>,
    /// The poll cadence in milliseconds, `None` for [`POLL_INTERVAL_MS`] (the TypeScript's `pollIntervalMs`). Only a
    /// replay that pins a boundary sets it.
    pub poll_interval_ms: Option<u64>,
    /// The waiting-for-Steam check of a bottled session, `None` for every bridged one (96.3-06): the monitor then never
    /// reads a log.
    pub waiting: Option<WaitingSpec>,
}

/// Where a monitor is. The one state every claim is made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Live, no game process matched yet.
    Starting,
    /// Live, a game process has matched.
    Running,
    /// Over, for any reason. Nothing sends anything after this is claimed.
    Ended,
}

struct State {
    stage: Stage,
    /// A game process has ever matched (the no-match backoff reads it).
    ever_matched: bool,
    matched_at: Option<Instant>,
    /// The one terminal `done` status has been sent.
    terminal_sent: bool,
    /// `on_stopped` has been called (or skipped for good).
    stopped_fired: bool,
    /// The pids already recorded on the session, so a repeated tick does not stamp them again.
    recorded_pids: HashSet<String>,
    /// The game's processes on the latest poll that matched any, for the window raise.
    latest: GameProcesses,
    /// What the dead-wineserver watch has learned.
    server: ServerState,
}

/// One live monitor. Built by [`start_monitor`]; held by [`ActiveMonitors`] and the tasks that serve it.
pub struct Shared {
    app_id: String,
    generation: Generation,
    /// A child of the shutdown token: cancelled when the monitor ends, is stopped or superseded, or the app quits.
    cancel: CancellationToken,
    events: Arc<dyn MonitorEvents>,
    /// The two lowercased prefixes a command must start with.
    prefixes: Vec<String>,
    server_watch: Option<Arc<dyn ServerWatch>>,
    /// The cadence of the poll before the no-match backoff.
    poll_interval: Duration,
    /// The bottle's directory, which the waiting check reads the Steam logs of.
    bottle_dir: PathBuf,
    /// The waiting-for-Steam check, for a bottled session.
    waiting: Option<WaitingSpec>,
    /// A waiting check is reading the logs or classifying them right now.
    check_in_flight: AtomicBool,
    state: Mutex<State>,
}

/// The live monitors, one per appId. Shared by every clone of the [`SessionCtx`].
pub type ActiveMonitors = Mutex<HashMap<String, Arc<Shared>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `true` while the app is quitting: no effect fires (Pitfall 3).
fn quitting(ctx: &SessionCtx) -> bool {
    ctx.shutdown.token().is_cancelled()
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Alive: not ended, not cancelled, not superseded and the app is not quitting.
    fn is_live(&self) -> bool {
        !self.cancel.is_cancelled() && self.state().stage != Stage::Ended
    }

    fn ever_matched(&self) -> bool {
        self.state().ever_matched
    }

    fn phase(&self) -> Option<Phase> {
        if self.cancel.is_cancelled() {
            return None;
        }
        match self.state().stage {
            Stage::Starting => Some(Phase::Starting),
            Stage::Running => Some(Phase::Running),
            Stage::Ended => None,
        }
    }

    /// Starting -> Running. `true` only for the one caller that made the move.
    fn claim_first_match(&self) -> bool {
        let mut st = self.state();
        if st.stage != Stage::Starting {
            return false;
        }
        st.stage = Stage::Running;
        st.ever_matched = true;
        st.matched_at = Some(Instant::now());
        true
    }

    /// Starting -> Ended: the launcher exited before any match.
    fn claim_end_before_match(&self) -> bool {
        let mut st = self.state();
        if st.stage != Stage::Starting {
            return false;
        }
        st.stage = Stage::Ended;
        true
    }

    /// Running -> Ended: the game is gone. The session's length, first match to now.
    fn claim_game_gone(&self) -> Option<Duration> {
        let mut st = self.state();
        if st.stage != Stage::Running {
            return None;
        }
        st.stage = Stage::Ended;
        Some(st.matched_at.map_or(Duration::ZERO, |at| at.elapsed()))
    }

    /// Live -> Ended, for the give-up and for a Stop or a cancel. `true` when it was live.
    fn claim_end(&self) -> bool {
        let mut st = self.state();
        if st.stage == Stage::Ended {
            return false;
        }
        st.stage = Stage::Ended;
        true
    }

    fn claim_terminal_done(&self) -> bool {
        let mut st = self.state();
        !std::mem::replace(&mut st.terminal_sent, true)
    }

    fn claim_stopped(&self) -> bool {
        let mut st = self.state();
        !std::mem::replace(&mut st.stopped_fired, true)
    }

    /// Ends the monitor's waits and takes it out of the active map (when it is still the one there).
    fn finish(self: &Arc<Self>, ctx: &SessionCtx) {
        self.cancel.cancel();
        let mut active = lock(&ctx.monitors);
        if active
            .get(&self.app_id)
            .is_some_and(|current| Arc::ptr_eq(current, self))
        {
            active.remove(&self.app_id);
        }
    }

    /// The one terminal `done` status, at most once, and not while the app is quitting.
    fn send_terminal_done_once(&self, ctx: &SessionCtx) {
        if !self.claim_terminal_done() || quitting(ctx) {
            return;
        }
        send_status(ctx, &self.app_id, "done");
    }

    /// `on_stopped`, at most once. A panicking callback is logged and swallowed.
    fn fire_stopped_once(&self, ctx: &SessionCtx, reason: StopReason) {
        if !self.claim_stopped() || quitting(ctx) {
            return;
        }
        guarded(&self.app_id, "onStopped", || self.events.on_stopped(reason));
    }
}

/// Calls `f`, logging (and swallowing) a panic: a callback must never abort the monitor's own cleanup.
fn guarded(app_id: &str, callback: &str, f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        log::warn!("session monitor [{app_id}]: the {callback} callback panicked");
    }
}

/// How long a sync of the saves runs before the game's status says so: most have nothing to copy and end at once.
const SYNCING_SHOWN_AFTER: Duration = Duration::from_millis(500);

/// Waits for `work` on the game's saves. The status says "syncing saves" once it takes a while and `ours` still holds;
/// `true` when it was sent, and the caller sends what comes next.
pub(super) async fn while_syncing<T>(
    ctx: &SessionCtx,
    app_id: &str,
    ours: impl Fn() -> bool,
    mut work: BoxFuture<T>,
) -> (T, bool) {
    if let Ok(done) = tokio::time::timeout(SYNCING_SHOWN_AFTER, &mut work).await {
        return (done, false);
    }
    let shown = ours();
    if shown {
        send_status(ctx, app_id, "syncing-saves");
    }
    (work.await, shown)
}

pub(super) fn send_status(ctx: &SessionCtx, app_id: &str, status: &str) {
    ctx.frontend.emit(
        STATUS_CHANNEL,
        json!([{ "appName": app_id, "runner": "steam", "status": status }]),
    );
}

// ---------------------------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------------------------

/// A lexically normalised copy of an absolute `path`: `.` dropped, `..` resolving its parent. No I/O.
fn normalise(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The `C:\<path under drive_c>\` form of `install_path`, or `None` when it does not live strictly inside
/// `<bottle_dir>/drive_c` (`deriveWindowsPrefix`). The trailing backslash is load-bearing: without it `Avernum 4`
/// would match a process under the sibling `Avernum 4 Remaster`. A `..x` folder is inside; a `..` segment refuses.
fn derive_windows_prefix(bottle_dir: &Path, install_path: &Path) -> Option<String> {
    let drive_c = normalise(&bottle_dir.join("drive_c"));
    let install = normalise(install_path);
    let rel = install.strip_prefix(&drive_c).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| match c {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    if parts.is_empty() {
        return None;
    }
    Some(format!("C:\\{}\\", parts.join("\\")))
}

/// The two lowercased prefixes a game command starts with: the Windows form and the host install path (59-UAT G8:
/// CrossOver's wrapper prints `C:\...`, a plain Wine engine keeps the host path it was launched with).
pub fn derive_prefixes(bottle_dir: &Path, install_path: &Path) -> Option<Vec<String>> {
    let windows = derive_windows_prefix(bottle_dir, install_path)?;
    let host = install_path.to_string_lossy();
    // `/` whatever the host: this is matched against a macOS `ps` listing (99-24).
    let host = format!("{}/", host.trim_end_matches(['/', '\\']));
    Some(vec![windows.to_lowercase(), host.to_lowercase()])
}

/// One matched process: the pid and command as `ps` printed them.
pub(super) struct Matched {
    pub(super) pid: String,
    command: String,
}

/// The processes of a `ps` listing that belong to the game: a lowercased command that starts with one of
/// `prefixes` and does not end in a Steam client binary name.
pub(super) fn matched_processes(listing: &str, prefixes: &[String]) -> Vec<Matched> {
    listing
        .split('\n')
        .filter_map(parse_ps_line)
        .filter(|(_, command)| {
            let lower = command.to_lowercase();
            prefixes
                .iter()
                .any(|prefix| lower.starts_with(prefix.as_str()))
                && !STEAM_CLIENT_PROCESS_NAMES
                    .iter()
                    .any(|name| lower.ends_with(&name.to_lowercase()))
        })
        .map(|(pid, command)| Matched { pid, command })
        .collect()
}

/// `C:\Games\X\X.exe -arg` -> `X.exe`; `None` when no `.exe` ends the program path. The twin of the TypeScript
/// `windowsExeNameFromCommand` (and of `gamelib_launch::raise::windows_exe_name_from_command`, which this crate does
/// not depend on): the program path ends at the first `.exe` followed by a space or the end, and the name follows the
/// last separator before it.
fn windows_exe_name_from_command(command: &str) -> Option<String> {
    let bytes = command.as_bytes();
    let at = (0..bytes.len().saturating_sub(3)).find(|&i| {
        bytes[i..i + 4].eq_ignore_ascii_case(b".exe")
            && matches!(bytes.get(i + 4), None | Some(b' '))
    })?;
    let up_to_exe = &command[..at + 4];
    let name = match up_to_exe.rfind(['\\', '/']) {
        Some(sep) => &up_to_exe[sep + 1..],
        None => up_to_exe,
    };
    (!name.is_empty()).then(|| name.to_string())
}

// ---------------------------------------------------------------------------------------------
// Start and the handle
// ---------------------------------------------------------------------------------------------

/// A started monitor. Clones share one monitor.
#[derive(Clone)]
pub struct MonitorHandle {
    ctx: Arc<SessionCtx>,
    shared: Arc<Shared>,
    tasks: tokio::runtime::Handle,
}

impl MonitorHandle {
    /// The appId.
    pub fn app_id(&self) -> &str {
        &self.shared.app_id
    }

    /// The session generation the monitor belongs to.
    pub fn generation(&self) -> Generation {
        self.shared.generation
    }

    /// The lowercased command prefixes the monitor matches a game process by: what [`derive_prefixes`] made of the
    /// bottle directory and the install path it was started with. A launch replay holds them to the recorded start.
    pub fn prefixes(&self) -> &[String] {
        &self.shared.prefixes
    }

    /// `true` when the monitor was started with a dead-wineserver watch.
    pub fn has_server_watch(&self) -> bool {
        self.shared.server_watch.is_some()
    }

    /// `true` while a waiting-for-Steam check is reading the logs or classifying them: a replay on a paused clock waits
    /// for it to finish before it reads what the monitor sent.
    pub fn waiting_check_in_flight(&self) -> bool {
        self.shared.check_in_flight.load(Ordering::SeqCst)
    }

    /// `Starting` while live with no game process matched, `Running` once one has, `None` once the monitor is over
    /// (ended, stopped, cancelled, superseded, or the app is quitting).
    pub fn phase(&self) -> Option<Phase> {
        self.shared.phase()
    }

    /// The launch wrapper process has exited, cleanly or not. With a game process already matched this does nothing.
    /// Otherwise one immediate listing is taken: a game process found is the first match; none (or a failed listing)
    /// stops the monitor with [`StopReason::LauncherExitedBeforeMatch`], one `done` and one `on_stopped`.
    pub fn launcher_exited(&self) {
        if !self.shared.is_live() || self.shared.ever_matched() {
            return;
        }
        let (ctx, shared) = (self.ctx.clone(), self.shared.clone());
        self.tasks.spawn(launcher_exit_check(ctx, shared));
    }

    /// Ends the monitor silently: no `on_stopped` and no `done` (a superseding start, `stop_all_monitors`).
    pub fn cancel(&self) {
        self.shared.claim_end();
        self.shared.finish(&self.ctx);
    }

    /// Stop: ends the monitor and sends the one terminal `done` that clears the `launching` hold, but never
    /// `on_stopped`. A no-op once the monitor is over.
    pub fn stop(&self) {
        if self.shared.claim_end() {
            self.shared.send_terminal_done_once(&self.ctx);
        }
        self.shared.finish(&self.ctx);
    }
}

/// Starts polling for `spec`'s game. `None`, with nothing started and nothing sent, off macOS, when the install path
/// does not live inside the bottle's `drive_c`, when no runtime could be built, or while the app is quitting. A monitor
/// already live for the appId is cancelled silently first (a superseding launch). Sends the `launching` frame at once,
/// which holds the renderer's status until the monitor ends, as the TypeScript monitor did before the launch IPC
/// resolved. Never blocks: the poll runs on [`SessionCtx::task_handle`] or the session runtime.
pub fn start_monitor(
    ctx: &Arc<SessionCtx>,
    spec: MonitorSpec,
    events: Arc<dyn MonitorEvents>,
) -> Option<MonitorHandle> {
    start(ctx, spec, events, None)
}

/// [`start_monitor`] for a game found already running (`matches`, not empty) after GameLib restarted (quick 261229-o4a): the
/// session is `Running` at once, the first frame is `playing` and never `launching`, and the game's window is not raised
/// over whatever the player is doing. From there on it is any monitor. Its run is timed from now.
pub(super) fn adopt_monitor(
    ctx: &Arc<SessionCtx>,
    spec: MonitorSpec,
    events: Arc<dyn MonitorEvents>,
    matches: &[Matched],
) -> Option<MonitorHandle> {
    start(ctx, spec, events, Some(matches))
}

fn start(
    ctx: &Arc<SessionCtx>,
    spec: MonitorSpec,
    events: Arc<dyn MonitorEvents>,
    running: Option<&[Matched]>,
) -> Option<MonitorHandle> {
    if ctx.platform != "darwin" {
        return None;
    }
    let Some(prefixes) = derive_prefixes(&spec.bottle_dir, &spec.install_path) else {
        log::warn!(
            "session monitor [{}]: the install path is not inside the bottle's drive_c, no process monitor started",
            spec.app_id
        );
        return None;
    };
    let tasks = match &ctx.task_handle {
        Some(handle) => handle.clone(),
        None => match runtime::runtime() {
            Ok(rt) => rt.handle().clone(),
            Err(_) => {
                log::warn!(
                    "session monitor [{}]: the session runtime is unavailable, no process monitor started",
                    spec.app_id
                );
                return None;
            }
        },
    };
    if quitting(ctx) {
        return None;
    }
    cancel_monitor(ctx, &spec.app_id);

    let shared = Arc::new(Shared {
        app_id: spec.app_id,
        generation: spec.generation,
        cancel: ctx.shutdown.token().child_token(),
        events,
        prefixes,
        server_watch: spec.server_watch,
        poll_interval: Duration::from_millis(spec.poll_interval_ms.unwrap_or(POLL_INTERVAL_MS)),
        bottle_dir: spec.bottle_dir,
        waiting: spec.waiting,
        check_in_flight: AtomicBool::new(false),
        state: Mutex::new(State {
            stage: Stage::Starting,
            ever_matched: false,
            matched_at: None,
            terminal_sent: false,
            stopped_fired: false,
            recorded_pids: HashSet::new(),
            latest: GameProcesses::default(),
            server: ServerState::default(),
        }),
    });
    lock(&ctx.monitors).insert(shared.app_id.clone(), shared.clone());
    match running {
        Some(matches) => {
            mark_running(ctx, &shared, matches);
        }
        None => {
            ctx.registry
                .set_phase(&shared.app_id, shared.generation, Phase::Starting);
            send_status(ctx, &shared.app_id, "launching");
        }
    }
    tasks.spawn(poll_loop(ctx.clone(), shared.clone()));
    Some(MonitorHandle {
        ctx: ctx.clone(),
        shared,
        tasks,
    })
}

/// Silently ends the monitor of `app_id` (a superseding launch). No-op when none is live.
pub fn cancel_monitor(ctx: &SessionCtx, app_id: &str) {
    let found = lock(&ctx.monitors).get(app_id).cloned();
    if let Some(shared) = found {
        shared.claim_end();
        shared.finish(ctx);
    }
}

/// Stops the monitor of `app_id`: one terminal `done`, no `on_stopped` (`stopBottleProcessMonitor`). No-op when none
/// is live.
pub fn stop_monitor(ctx: &SessionCtx, app_id: &str) {
    let found = lock(&ctx.monitors).get(app_id).cloned();
    if let Some(shared) = found {
        if shared.claim_end() {
            shared.send_terminal_done_once(ctx);
        }
        shared.finish(ctx);
    }
}

/// Silently ends every live monitor: no `done` and no `on_stopped`.
pub fn stop_all_monitors(ctx: &SessionCtx) {
    let all: Vec<Arc<Shared>> = lock(&ctx.monitors).values().cloned().collect();
    for shared in all {
        shared.claim_end();
        shared.finish(ctx);
    }
}

/// The phase of the live monitor of `app_id` (`getBottleProcessMonitorPhase`): `None` with none live.
pub fn monitor_phase(ctx: &SessionCtx, app_id: &str) -> Option<Phase> {
    let found = lock(&ctx.monitors).get(app_id).cloned();
    found.and_then(|shared| shared.phase())
}

// ---------------------------------------------------------------------------------------------
// The poll loop
// ---------------------------------------------------------------------------------------------

async fn poll_loop(ctx: Arc<SessionCtx>, shared: Arc<Shared>) {
    let started_at = Instant::now();
    let mut failures: u32 = 0;
    // The waiting-for-Steam check's own bookkeeping (D-51-16): when it last ran, and what it last found. `None` for the
    // cause means "never checked", which is not the same as "checked and found nothing": the FIRST check always sends.
    let mut waiting = WaitingProgress::default();
    loop {
        if !shared.is_live() {
            return;
        }
        // Past the backoff the cadence slows; it never gives up (LD-4). `started_at` is the monitor's start, so a game
        // that starts after ten idle minutes is still matched, on the slower cadence.
        let backed_off = !shared.ever_matched()
            && started_at.elapsed() > Duration::from_millis(NO_MATCH_BACKOFF_AFTER_MS);
        let interval = if backed_off {
            Duration::from_millis(NO_MATCH_BACKOFF_INTERVAL_MS)
        } else {
            shared.poll_interval
        };
        // A cancel (Stop, supersede, the quit) ends the wait at once; the interval elapsing is the poll.
        if timeout(interval, shared.cancel.cancelled()).await.is_ok() {
            return;
        }
        if !shared.is_live() {
            return;
        }

        let listing = ctx.lister.list().await;
        // An end during the listing (Stop, supersede, the quit): the late answer is never read.
        if !shared.is_live() {
            return;
        }
        let text = match listing {
            Ok(text) => {
                failures = 0;
                text
            }
            Err(word) => {
                failures += 1;
                log::warn!(
                    "session monitor [{}]: process listing failed ({word}, {failures}/{MAX_CONSECUTIVE_LISTING_FAILURES})",
                    shared.app_id
                );
                if failures >= MAX_CONSECUTIVE_LISTING_FAILURES {
                    give_up(&ctx, &shared);
                    return;
                }
                continue;
            }
        };

        let matches = matched_processes(&text, &shared.prefixes);
        if !matches.is_empty() {
            if !shared.ever_matched() {
                first_match(&ctx, &shared, &matches);
            } else {
                // A pid that appeared after the first poll (a launcher handing off to the game, a child the game
                // spawned) or whose stamp could not be read then is recorded now, so the quit stop reaches it. The
                // `recorded_pids` set keeps a settled tick from stamping anything twice (96.2 WR-03).
                record_pids(&ctx, &shared, &matches);
                shared.state().latest = game_processes(&matches);
            }
        } else if shared.ever_matched() {
            game_gone(&ctx, &shared);
            return;
        }
        // The waiting-for-Steam state: never once a game has matched (the first match above is the same tick's).
        if shared.waiting.is_some() && !shared.ever_matched() {
            let alive = check_waiting(&ctx, &shared, started_at, &mut waiting).await;
            if !alive {
                return;
            }
        }
        // Only while a game process is matched on this very tick, so a server that is missing because the game is
        // ending is never counted.
        if !matches.is_empty() && shared.server_watch.is_some() && shared.ever_matched() {
            watch_session_server(&ctx, &shared, &listed_pids(&text));
        }
    }
}

/// What the waiting check remembers between ticks.
#[derive(Default)]
struct WaitingProgress {
    /// When the logs were last read.
    last_check: Option<Instant>,
    /// The cause the last check found (`Some(None)`: it found none); `None` before the first check.
    last_cause: Option<Option<waiting::WaitingCause>>,
}

/// One tick of the waiting-for-Steam check (`runPollLoop`, D-51-16): due once [`waiting::WAITING_FOR_STEAM_GRACE_MS`] has
/// passed since the monitor started and at most every [`waiting::WAITING_RECHECK_MS`] after. The three logs are read on a
/// blocking thread, a bounded tail each, and classified; a frame is sent once per CHANGE of cause, the first check
/// included even when it finds none. `false` when the monitor ended while the logs were read: the loop stops, and nothing
/// is sent for an ended monitor or while the app is quitting.
async fn check_waiting(
    ctx: &Arc<SessionCtx>,
    shared: &Arc<Shared>,
    started_at: Instant,
    progress: &mut WaitingProgress,
) -> bool {
    let Some(spec) = shared.waiting.clone() else {
        return true;
    };
    let due = started_at.elapsed() >= Duration::from_millis(waiting::WAITING_FOR_STEAM_GRACE_MS)
        && progress
            .last_check
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(waiting::WAITING_RECHECK_MS));
    if !due {
        return true;
    }
    progress.last_check = Some(Instant::now());
    let _in_flight = InFlight::enter(&shared.check_in_flight);
    let paths = waiting::log_paths(&shared.bottle_dir);
    let read = tokio::task::spawn_blocking(move || waiting::LogTails {
        bootstrap: waiting::read_tail(&paths.bootstrap, waiting::MAX_TAIL_BYTES),
        console: waiting::read_tail(&paths.console, waiting::MAX_TAIL_BYTES),
        login: waiting::read_tail(&paths.login, waiting::MAX_TAIL_BYTES),
    })
    .await;
    // An end during the read (Stop, supersede, the quit): the late answer is never read.
    let live = shared.is_live() && !quitting(ctx);
    let tails = match read {
        Ok(tails) if live => tails,
        _ => return shared.is_live(),
    };
    let cause = waiting::classify(
        &tails,
        &shared.app_id,
        spec.launch_started_ms,
        spec.zone.as_ref(),
    );
    if progress.last_cause != Some(cause) {
        progress.last_cause = Some(cause);
        log::info!(
            "session monitor [{}]: [bottle-waiting] cause={}",
            shared.app_id,
            cause.map_or("none", waiting::WaitingCause::as_str)
        );
        ctx.frontend.emit(
            waiting::WAITING_CHANNEL,
            json!([{ "appName": shared.app_id, "detectedCause": cause.map(waiting::WaitingCause::as_str) }]),
        );
    }
    true
}

/// A flag held up for as long as the value lives, so a check that is dropped mid-read (its runtime ended) does not leave
/// [`MonitorHandle::waiting_check_in_flight`] true for ever.
struct InFlight<'a>(&'a AtomicBool);

impl<'a> InFlight<'a> {
    fn enter(flag: &'a AtomicBool) -> InFlight<'a> {
        flag.store(true, Ordering::SeqCst);
        InFlight(flag)
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// One tick of a live session's wineserver watch. The one lookup it may start runs on its own task and is ignored when
/// the monitor ended meanwhile, so the poll loop is never held up by it. Nothing runs once the quit began.
fn watch_session_server(ctx: &Arc<SessionCtx>, shared: &Arc<Shared>, listed: &HashSet<String>) {
    let Some(watch) = shared.server_watch.clone() else {
        return;
    };
    if quitting(ctx) {
        return;
    }
    let step = shared.state().server.tick(listed);
    match step {
        ServerStep::Idle => {}
        ServerStep::GaveUp(lookups) => log::info!(
            "session monitor [{}]: could not identify the bottle's wineserver after {lookups} lookups, the dead-server watch stays off for this session",
            shared.app_id
        ),
        ServerStep::Lookup => {
            let shared = shared.clone();
            tokio::spawn(async move {
                let answer = watch.lookup().await;
                finish_lookup(&shared, answer);
            });
        }
        ServerStep::Gone(pid) => {
            let mut failed = false;
            guarded(&shared.app_id, "onServerGone", || {
                failed = watch.on_gone(&pid).is_err();
            });
            if failed {
                log::warn!(
                    "session monitor [{}]: the onServerGone callback failed",
                    shared.app_id
                );
            }
        }
    }
}

/// A lookup answered. A monitor that ended meanwhile is never polled again, so its late answer is not read.
fn finish_lookup(shared: &Shared, answer: Result<Option<String>, String>) {
    let live = shared.is_live();
    let learned = match answer {
        Ok(pid) if live => pid,
        Ok(_) => None,
        Err(_) => {
            log::warn!(
                "session monitor [{}]: the wineserver lookup failed",
                shared.app_id
            );
            None
        }
    };
    let named = learned.is_some();
    shared.state().server.lookup_finished(learned);
    if named {
        log::info!(
            "session monitor [{}]: watching the bottle's wineserver while the game runs",
            shared.app_id
        );
    }
}

/// Claims the first match: the session's `Running` phase, the matched pids with their stamps, the event and `playing`.
/// `false` when another path won the claim, or once the quit began.
fn mark_running(ctx: &Arc<SessionCtx>, shared: &Arc<Shared>, matches: &[Matched]) -> bool {
    if !shared.claim_first_match() {
        return false;
    }
    ctx.registry
        .set_phase(&shared.app_id, shared.generation, Phase::Running);
    if quitting(ctx) {
        return false;
    }
    record_pids(ctx, shared, matches);
    guarded(&shared.app_id, "onFirstMatch", || {
        shared.events.on_first_match()
    });
    log::info!(
        "session monitor [{}]: {} matched process(es), the game started",
        shared.app_id,
        matches.len()
    );
    send_status(ctx, &shared.app_id, "playing");
    true
}

/// The first sighting of the game, from the poll loop or the launcher-exit check: [`mark_running`], then one window raise.
fn first_match(ctx: &Arc<SessionCtx>, shared: &Arc<Shared>, matches: &[Matched]) {
    if !mark_running(ctx, shared, matches) {
        return;
    }

    let found = game_processes(matches);
    shared.state().latest = found.clone();
    // The raiser's log context names the kind of session (96.3-02): the bottled recording's is `bottled-steam:<appId>`.
    let label = match ctx.registry.kind_of(&shared.app_id) {
        Some(Kind::Bottled) => "bottled-steam",
        _ => "bridge",
    };
    ctx.raiser.raise(
        &shared.app_id,
        &RaiseTarget {
            context: format!("{label}:{}", shared.app_id),
            pids: found.pids,
            process_names: found.process_names,
            latest: latest_processes(shared),
        },
        raised_sink(ctx, shared),
    );
}

/// The pids and the distinct exe names of one poll's matches.
fn game_processes(matches: &[Matched]) -> GameProcesses {
    let mut process_names: Vec<String> = Vec::new();
    for name in matches
        .iter()
        .filter_map(|m| windows_exe_name_from_command(&m.command))
    {
        if !process_names.contains(&name) {
            process_names.push(name);
        }
    }
    GameProcesses {
        pids: matches.iter().map(|m| m.pid.clone()).collect(),
        process_names,
    }
}

/// What the raiser reads before it tries again. It holds the monitor weakly, so the raise task does not keep the session
/// alive.
fn latest_processes(shared: &Arc<Shared>) -> LatestProcesses {
    let shared = Arc::downgrade(shared);
    Arc::new(move || {
        let shared = shared.upgrade()?;
        shared.is_live().then(|| shared.state().latest.clone())
    })
}

/// What the raiser calls when it raised a window: the game had one, so its quick exit is not by itself a failed start
/// (quick 261224-e7i). Holds the registry, the app id and the generation only, never the context, so the raise task does
/// not keep the session alive.
fn raised_sink(ctx: &SessionCtx, shared: &Shared) -> RaisedSink {
    let registry = ctx.registry.clone();
    let app_id = shared.app_id.clone();
    let generation = shared.generation;
    Arc::new(move || registry.note_window_seen(&app_id, generation))
}

/// Records each newly matched pid on the session with its start-time stamp (T-96.2-05). A pid that is not a number or
/// has no stamp (it is already gone) is skipped, and retried on a later tick: the poll loop calls this on every tick that
/// has matches, after the first match as well (96.2 WR-03).
fn record_pids(ctx: &SessionCtx, shared: &Shared, matches: &[Matched]) {
    for matched in matches {
        let Ok(pid) = matched.pid.parse::<u32>() else {
            continue;
        };
        if shared.state().recorded_pids.contains(&matched.pid) {
            continue;
        }
        let Some(stamp) = gamelib_proc::probe::start_time(pid) else {
            continue;
        };
        let session_pid = SessionPid {
            kind: PidKind::Game,
            pid: StampedPid { pid, stamp },
        };
        if ctx
            .registry
            .record_pid(&shared.app_id, shared.generation, session_pid)
        {
            shared.state().recorded_pids.insert(matched.pid.clone());
        }
    }
}

/// Every matched process is gone: the runs-for-me record of a long session, the one `done`, `on_stopped(GameGone)`.
fn game_gone(ctx: &Arc<SessionCtx>, shared: &Arc<Shared>) {
    let Some(elapsed) = shared.claim_game_gone() else {
        return;
    };
    if !quitting(ctx) {
        log::info!(
            "session monitor [{}]: the game's processes are gone after {}s of play",
            shared.app_id,
            (elapsed.as_secs_f64()).round()
        );
        let elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        if elapsed_ms >= RUNS_FOR_ME_AUTO_THRESHOLD_MS {
            guarded(&shared.app_id, "play-session record", || {
                ctx.plays.record(&shared.app_id, elapsed_ms)
            });
        }
        shared.send_terminal_done_once(ctx);
        shared.fire_stopped_once(ctx, StopReason::GameGone);
    }
    shared.finish(ctx);
}

/// The listing failed [`MAX_CONSECUTIVE_LISTING_FAILURES`] times in a row: the `done`, `on_unavailable`, then
/// `on_stopped(PsUnavailable)`, so the session still ends its helper (review WR-05).
fn give_up(ctx: &Arc<SessionCtx>, shared: &Arc<Shared>) {
    if shared.claim_end() && !quitting(ctx) {
        log::warn!(
            "session monitor [{}]: giving up after {MAX_CONSECUTIVE_LISTING_FAILURES} consecutive listing failures",
            shared.app_id
        );
        shared.send_terminal_done_once(ctx);
        guarded(&shared.app_id, "onUnavailable", || {
            shared.events.on_unavailable()
        });
        shared.fire_stopped_once(ctx, StopReason::PsUnavailable);
    }
    shared.finish(ctx);
}

/// The launcher-exit check: one listing (a failed one counts as no match), then the first match or the stop.
async fn launcher_exit_check(ctx: Arc<SessionCtx>, shared: Arc<Shared>) {
    let matches = match ctx.lister.list().await {
        Ok(text) => matched_processes(&text, &shared.prefixes),
        Err(_) => Vec::new(),
    };
    if !shared.is_live() || shared.ever_matched() {
        return;
    }
    if !matches.is_empty() {
        first_match(&ctx, &shared, &matches);
        return;
    }
    if !shared.claim_end_before_match() {
        return;
    }
    if !quitting(&ctx) {
        log::info!(
            "session monitor [{}]: the launcher exited before any game process matched, stopping",
            shared.app_id
        );
        shared.send_terminal_done_once(&ctx);
        shared.fire_stopped_once(&ctx, StopReason::LauncherExitedBeforeMatch);
    }
    shared.finish(&ctx);
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use serde_json::Value;

    use super::*;
    use crate::bottle::BottleFacts;
    use crate::bottled::waiting::WaitingSpec;
    use crate::session::ports::{PlaySessions, ProcessLister, WindowRaiser};

    const APP: &str = "206060";

    fn bottle() -> PathBuf {
        PathBuf::from("/h/Bottles/GameLibSteamBridge-206060")
    }

    fn install() -> PathBuf {
        bottle().join("drive_c/Program Files (x86)/Steam/steamapps/common/Game")
    }

    #[test]
    fn the_windows_prefix_is_the_path_under_drive_c_with_a_trailing_backslash() {
        assert_eq!(
            derive_windows_prefix(&bottle(), &install()).as_deref(),
            Some("C:\\Program Files (x86)\\Steam\\steamapps\\common\\Game\\")
        );
        let with_slash = PathBuf::from(format!("{}/", install().display()));
        assert_eq!(
            derive_windows_prefix(&bottle(), &with_slash),
            derive_windows_prefix(&bottle(), &install())
        );
        // A `..x` folder is inside the bottle; a `..` segment that leaves it is not.
        assert!(derive_windows_prefix(&bottle(), &bottle().join("drive_c/..x/G")).is_some());
        assert!(derive_windows_prefix(&bottle(), &bottle().join("drive_c/../G")).is_none());
        assert!(derive_windows_prefix(&bottle(), &bottle().join("drive_c")).is_none());
        assert!(derive_windows_prefix(&bottle(), Path::new("/h/Elsewhere/Game")).is_none());
        // A `..` that comes back inside resolves, as `path.relative` did.
        assert!(derive_windows_prefix(&bottle(), &bottle().join("drive_c/a/../b")).is_some());
    }

    #[test]
    fn the_host_prefix_is_the_install_path_with_exactly_one_separator() {
        let prefixes = derive_prefixes(&bottle(), &install()).expect("inside");
        assert_eq!(prefixes.len(), 2);
        assert!(prefixes[1].ends_with("/game/"), "{prefixes:?}");
        assert!(!prefixes[1].ends_with("//"));
        assert_eq!(prefixes[0], prefixes[0].to_lowercase());
    }

    #[test]
    fn a_command_matches_by_its_start_and_never_by_a_sibling_or_a_steam_client() {
        let prefixes = derive_prefixes(&bottle(), &install()).expect("inside");
        let host = install().display().to_string();
        let listing = [
            format!("  1 {host}/Game.exe"),
            format!("  2 {host} Remaster/Game.exe"),
            "  3 C:\\PROGRAM FILES (X86)\\STEAM\\STEAMAPPS\\COMMON\\GAME\\GAME.EXE -windowed"
                .to_string(),
            "  4 C:\\Program Files (x86)\\Steam\\steamapps\\common\\Game\\steam.exe".to_string(),
            format!("  5 /usr/bin/env {host}/Game.exe"),
            "  6 \"C:\\Program Files (x86)\\Steam\\steamapps\\common\\Game\\Quoted.exe\""
                .to_string(),
            "garbage".to_string(),
        ]
        .join("\n");
        let pids: Vec<String> = matched_processes(&listing, &prefixes)
            .into_iter()
            .map(|m| m.pid)
            .collect();
        assert_eq!(pids, ["1", "3", "6"]);
    }

    #[test]
    fn the_exe_name_is_the_program_after_its_last_separator() {
        assert_eq!(
            windows_exe_name_from_command("C:\\G\\X.exe -arg").as_deref(),
            Some("X.exe")
        );
        assert_eq!(
            windows_exe_name_from_command("/h/G/X.EXE").as_deref(),
            Some("X.EXE")
        );
        assert_eq!(windows_exe_name_from_command("b.exe.bak"), None);
        assert_eq!(windows_exe_name_from_command("no program"), None);
    }

    #[test]
    fn the_constants_are_the_typescript_ones() {
        assert_eq!(POLL_INTERVAL_MS, 1500);
        assert_eq!(NO_MATCH_BACKOFF_AFTER_MS, 600_000);
        assert_eq!(NO_MATCH_BACKOFF_INTERVAL_MS, 10_000);
        assert_eq!(MAX_CONSECUTIVE_LISTING_FAILURES, 20);
        assert_eq!(RUNS_FOR_ME_AUTO_THRESHOLD_MS, 60_000);
        assert_eq!(StopReason::GameGone.as_str(), "game-gone");
        assert_eq!(
            StopReason::LauncherExitedBeforeMatch.as_str(),
            "launcher-exited-before-match"
        );
        assert_eq!(StopReason::PsUnavailable.as_str(), "ps-unavailable");
    }

    // ---- a small recording rig for the tests below ----

    /// Everything the monitor sent, in order, as short words.
    #[derive(Default)]
    struct Sent(Mutex<Vec<String>>);

    impl Sent {
        fn push(&self, line: impl Into<String>) {
            lock(&self.0).push(line.into());
        }
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *lock(&self.0))
        }
    }

    struct Rec(Arc<Sent>);

    impl Frontend for Rec {
        fn emit(&self, channel: &str, payload: Value) {
            if channel == waiting::WAITING_CHANNEL {
                self.0
                    .push(format!("waiting {}", payload[0]["detectedCause"]));
                return;
            }
            self.0.push(format!(
                "frame {}",
                payload[0]["status"].as_str().unwrap_or("?")
            ));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl WindowRaiser for Rec {
        fn raise(&self, _app_id: &str, _target: &RaiseTarget, _raised: RaisedSink) {
            self.0.push("raise");
        }
    }

    impl PlaySessions for Rec {
        fn record(&self, _app_id: &str, _duration_ms: u64) {
            self.0.push("record");
        }
    }

    impl MonitorEvents for Rec {
        fn on_first_match(&self) {
            self.0.push("onFirstMatch");
        }
        fn on_unavailable(&self) {
            self.0.push("onUnavailable");
        }
        fn on_stopped(&self, reason: StopReason) {
            self.0.push(format!("onStopped {}", reason.as_str()));
        }
    }

    /// A lister that answers its queue in order, and may run a hook while a listing is in flight.
    struct Script {
        answers: Mutex<VecDeque<Result<String, &'static str>>>,
        during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl Script {
        fn new(answers: Vec<Result<String, &'static str>>) -> Arc<Script> {
            Arc::new(Script {
                answers: Mutex::new(answers.into()),
                during: Mutex::new(None),
            })
        }
    }

    impl ProcessLister for Script {
        fn list(&self) -> BoxFuture<Result<String, &'static str>> {
            if let Some(hook) = lock(&self.during).take() {
                hook();
            }
            let next = lock(&self.answers).pop_front().unwrap_or(Err("unscripted"));
            Box::pin(async move { next })
        }
    }

    /// A context on the test's own runtime, with `lister`, over a fresh shutdown.
    fn rig(lister: Arc<Script>) -> (Arc<SessionCtx>, Arc<Sent>, Arc<Rec>) {
        let sent = Arc::new(Sent::default());
        let rec = Arc::new(Rec(sent.clone()));
        let ctx = SessionCtx::new(Shutdown::new())
            .with_platform("darwin")
            .with_frontend(rec.clone())
            .with_raiser(rec.clone())
            .with_plays(rec.clone())
            .with_lister(lister)
            .with_task_handle(tokio::runtime::Handle::current());
        (Arc::new(ctx), sent, rec)
    }

    fn begin(ctx: &SessionCtx) -> Generation {
        ctx.registry
            .begin(
                &ctx.shutdown,
                APP,
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation
    }

    fn spec(generation: Generation) -> MonitorSpec {
        MonitorSpec {
            app_id: APP.to_string(),
            generation,
            install_path: install(),
            bottle_dir: bottle(),
            server_watch: None,
            poll_interval_ms: None,
            waiting: None,
        }
    }

    /// Lets the monitor's tasks run: a few yields, no clock move.
    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    async fn tick(ms: u64) {
        tokio::time::advance(Duration::from_millis(ms)).await;
        settle().await;
    }

    /// A listing line for the test process's own pid, as the game: only a pid that exists has a start-time stamp.
    fn own_game_line() -> String {
        format!("  {} {}/Game.exe", std::process::id(), install().display())
    }

    #[tokio::test(start_paused = true)]
    async fn a_matched_game_pid_is_recorded_on_the_session_with_its_start_time_stamp() {
        let (ctx, sent, rec) = rig(Script::new(vec![Ok(own_game_line()), Ok(own_game_line())]));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, spec(generation), rec).expect("started");
        settle().await;
        tick(POLL_INTERVAL_MS).await;

        assert_eq!(handle.phase(), Some(Phase::Running));
        assert_eq!(ctx.registry.phase(APP), Some(Phase::Running));
        let targets = ctx.registry.exit_targets();
        assert_eq!(targets.len(), 1, "the one matched pid");
        assert_eq!(targets[0].pid, std::process::id());
        assert_eq!(
            Some(targets[0].stamp),
            gamelib_proc::probe::start_time(std::process::id()),
            "stamped with the process's own start time"
        );
        assert_eq!(
            sent.take(),
            ["frame launching", "onFirstMatch", "frame playing", "raise"]
        );

        // A second tick records nothing twice.
        tick(POLL_INTERVAL_MS).await;
        assert_eq!(ctx.registry.exit_targets().len(), 1);
        assert!(sent.take().is_empty());
        handle.cancel();
    }

    /// 96.2 WR-03: a process that matches only on a later tick (a launcher handing off to the game, a child the game
    /// spawned) is recorded too, so the quit stop can reach it; a pid already recorded is not recorded twice.
    #[tokio::test(start_paused = true)]
    async fn a_pid_that_matches_only_on_a_later_tick_is_recorded_too() {
        let child = crate::session::stand_in::StandIn::spawn("monitor-test-child");
        let later = format!("  {} {}/Child.exe", child.pid, install().display());
        let both = format!("{}\n{later}", own_game_line());
        let (ctx, _sent, rec) = rig(Script::new(vec![
            Ok(own_game_line()),
            Ok(both.clone()),
            Ok(both),
        ]));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, spec(generation), rec).expect("started");
        settle().await;
        tick(POLL_INTERVAL_MS).await;
        assert_eq!(
            ctx.registry.exit_targets().len(),
            1,
            "the first poll saw one pid"
        );

        tick(POLL_INTERVAL_MS).await;
        let mut pids: Vec<u32> = ctx.registry.exit_targets().iter().map(|t| t.pid).collect();
        pids.sort_unstable();
        let mut want = vec![std::process::id(), child.pid];
        want.sort_unstable();
        assert_eq!(pids, want, "the later pid is recorded");

        tick(POLL_INTERVAL_MS).await;
        assert_eq!(
            ctx.registry.exit_targets().len(),
            2,
            "a settled tick records nothing twice"
        );
        handle.cancel();
        drop(child);
    }

    /// quick 261230-i41 (Ranch Simulator): the first poll sees only the Unreal stub, and the child that owns the window
    /// starts later. The raiser is handed the stub, and reads the child from the next poll on.
    #[tokio::test(start_paused = true)]
    async fn the_raiser_can_read_a_game_process_that_started_after_the_first_match() {
        #[derive(Default)]
        struct Keep(Mutex<Option<RaiseTarget>>);
        impl WindowRaiser for Keep {
            fn raise(&self, _app_id: &str, target: &RaiseTarget, _raised: RaisedSink) {
                *lock(&self.0) = Some(target.clone());
            }
        }
        let stub = format!("  41 {}/Ranch.exe", install().display());
        let child = format!(
            "  42 {}/Ranch/Binaries/Win64/Ranch-Win64-Shipping.exe",
            install().display()
        );
        let sent = Arc::new(Sent::default());
        let keep = Arc::new(Keep::default());
        let ctx = Arc::new(
            SessionCtx::new(Shutdown::new())
                .with_platform("darwin")
                .with_raiser(keep.clone())
                .with_lister(Script::new(vec![
                    Ok(stub.clone()),
                    Ok(format!("{stub}\n{child}")),
                ]))
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, spec(generation), Arc::new(Rec(sent))).expect("started");
        settle().await;
        tick(POLL_INTERVAL_MS).await;
        let target = lock(&keep.0).take().expect("raised at the first match");
        assert_eq!(target.pids, ["41"]);
        let now = (target.latest)().expect("live");
        assert_eq!(now.pids, ["41"]);

        tick(POLL_INTERVAL_MS).await;
        let now = (target.latest)().expect("live");
        assert_eq!(now.pids, ["41", "42"]);
        assert_eq!(now.process_names, ["Ranch.exe", "Ranch-Win64-Shipping.exe"]);

        handle.cancel();
        assert!((target.latest)().is_none(), "an ended monitor answers none");
    }

    /// Pitfall 3: a listing in flight when the quit begins finds the game, and the monitor says nothing.
    #[tokio::test(start_paused = true)]
    async fn a_listing_that_ends_after_the_quit_began_sends_nothing() {
        let script = Script::new(vec![Ok(own_game_line())]);
        let (ctx, sent, rec) = rig(script.clone());
        let generation = begin(&ctx);
        let shutdown = ctx.shutdown.clone();
        *lock(&script.during) = Some(Box::new(move || shutdown.token().cancel()));
        let handle = start_monitor(&ctx, spec(generation), rec).expect("started");
        settle().await;
        assert_eq!(sent.take(), ["frame launching"]);

        tick(POLL_INTERVAL_MS).await;
        assert!(
            sent.take().is_empty(),
            "no frame, callback or raise after the cancel"
        );
        assert!(
            ctx.registry.exit_targets().is_empty(),
            "no pid recorded either"
        );
        assert_eq!(handle.phase(), None);
        assert_eq!(monitor_phase(&ctx, APP), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_monitor_cancelled_or_stopped_after_the_quit_began_records_nothing() {
        let (ctx, sent, rec) = rig(Script::new(vec![]));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, spec(generation), rec.clone()).expect("started");
        settle().await;
        sent.take();
        ctx.shutdown.token().cancel();
        handle.stop();
        handle.cancel();
        stop_monitor(&ctx, APP);
        stop_all_monitors(&ctx);
        handle.launcher_exited();
        settle().await;
        assert!(
            sent.take().is_empty(),
            "no `done` while the app is quitting"
        );
        assert!(lock(&ctx.monitors).is_empty());

        // And nothing starts once the quit began.
        assert!(start_monitor(&ctx, spec(generation), rec).is_none());
        assert!(sent.take().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_stop_sends_the_one_done_and_a_second_stop_sends_nothing() {
        let (ctx, sent, rec) = rig(Script::new(vec![]));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, spec(generation), rec).expect("started");
        settle().await;
        handle.stop();
        handle.stop();
        stop_monitor(&ctx, APP);
        assert_eq!(sent.take(), ["frame launching", "frame done"]);
        assert_eq!(handle.phase(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_non_macos_host_or_a_path_outside_the_bottle_starts_nothing() {
        let (ctx, sent, rec) = rig(Script::new(vec![]));
        let generation = begin(&ctx);
        let linux = Arc::new((*ctx).clone().with_platform("linux"));
        assert!(start_monitor(&linux, spec(generation), rec.clone()).is_none());
        let mut outside = spec(generation);
        outside.install_path = PathBuf::from("/h/Elsewhere/Game");
        assert!(start_monitor(&ctx, outside, rec).is_none());
        assert!(sent.take().is_empty());
        assert!(lock(&ctx.monitors).is_empty());
    }
    // ---- the waiting-for-Steam state (96.3-06) ----

    /// A bottle on disk with the Steam logs directory, and an install path inside it.
    struct LogBottle {
        _dir: tempfile::TempDir,
        bottle: PathBuf,
    }

    impl LogBottle {
        fn new() -> LogBottle {
            let dir = tempfile::tempdir().expect("tempdir");
            let bottle = dir.path().join("GameLibSteam");
            std::fs::create_dir_all(bottle.join("drive_c/Program Files (x86)/Steam/logs"))
                .expect("logs directory");
            LogBottle { _dir: dir, bottle }
        }

        fn write(&self, file: &str, text: &str) {
            let path = self
                .bottle
                .join("drive_c/Program Files (x86)/Steam/logs")
                .join(file);
            std::fs::write(path, text).expect("write a log");
        }

        fn install(&self) -> PathBuf {
            self.bottle
                .join("drive_c/Program Files (x86)/Steam/steamapps/common/Game")
        }

        fn spec(&self, generation: Generation, waiting: bool) -> MonitorSpec {
            MonitorSpec {
                app_id: APP.to_string(),
                generation,
                install_path: self.install(),
                bottle_dir: self.bottle.clone(),
                server_watch: None,
                poll_interval_ms: None,
                waiting: waiting.then(|| WaitingSpec {
                    launch_started_ms: LAUNCH_MS,
                    zone: Arc::new(crate::bottled::waiting::NoLocalZone),
                }),
            }
        }
    }

    /// 2026-11-29 12:00:00 UTC.
    const LAUNCH_MS: i64 = 1_795_953_600_000;

    const KICKING: &str = "[2026-11-29 12:00:20] GameAction [AppID 206060, ActionID 1] : LaunchApp waiting for user response to KickingOtherSession \"Game\"\n";

    /// Moves the clock one poll at a time, waiting (in real time) for a waiting check that reads the logs on its blocking
    /// thread, so the clock never moves under it.
    async fn tick_over_checks(handle: &MonitorHandle, polls: u32) {
        for _ in 0..polls {
            tokio::time::advance(Duration::from_millis(POLL_INTERVAL_MS)).await;
            settle().await;
            while handle.waiting_check_in_flight() {
                std::thread::sleep(Duration::from_millis(1));
                settle().await;
            }
        }
    }

    fn quiet_listings(count: usize) -> Arc<Script> {
        Script::new((0..count).map(|_| Ok(String::new())).collect())
    }

    #[tokio::test(start_paused = true)]
    async fn the_waiting_frame_comes_at_the_first_poll_past_twenty_seconds_once_per_change_and_never_for_a_bridged_monitor(
    ) {
        let logs = LogBottle::new();
        logs.write("console_log.txt", KICKING);
        let (ctx, sent, rec) = rig(quiet_listings(60));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, logs.spec(generation, true), rec).expect("started");
        settle().await;
        assert_eq!(sent.take(), ["frame launching"]);

        // 13 polls: 19,500 ms. Nothing yet.
        tick_over_checks(&handle, 13).await;
        assert!(sent.take().is_empty(), "no waiting frame before the grace");
        // The 14th poll, at 21,000 ms, is the first at or after 20,000 ms.
        tick_over_checks(&handle, 1).await;
        assert_eq!(sent.take(), ["waiting \"other-session\""]);
        // The same cause at the re-check (36,000 ms) sends nothing.
        tick_over_checks(&handle, 10).await;
        assert!(sent.take().is_empty(), "the same cause is not sent again");
        // A changed cause is sent at the next re-check, 15 s later and no sooner.
        logs.write("console_log.txt", "");
        tick_over_checks(&handle, 9).await;
        assert!(sent.take().is_empty(), "the re-check is at most every 15 s");
        tick_over_checks(&handle, 1).await;
        assert_eq!(sent.take(), ["waiting null"]);
        handle.cancel();

        // A bridged monitor over the same bottle (no waiting spec) never reads a log.
        logs.write("console_log.txt", KICKING);
        let (ctx, sent, rec) = rig(quiet_listings(30));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, logs.spec(generation, false), rec).expect("started");
        settle().await;
        sent.take();
        tick_over_checks(&handle, 30).await;
        assert!(
            sent.take().is_empty(),
            "a bridged monitor sends no waiting frame"
        );
        assert!(!handle.waiting_check_in_flight());
        handle.cancel();
    }

    #[tokio::test(start_paused = true)]
    async fn a_game_that_matches_in_the_tick_the_grace_ends_sends_no_waiting_frame() {
        let logs = LogBottle::new();
        logs.write("console_log.txt", KICKING);
        let game = format!("  4242 {}/Game.exe", logs.install().display());
        let mut answers: Vec<Result<String, &'static str>> =
            (0..13).map(|_| Ok(String::new())).collect();
        answers.push(Ok(game.clone()));
        answers.push(Ok(game));
        let (ctx, sent, rec) = rig(Script::new(answers));
        let generation = begin(&ctx);
        let handle = start_monitor(&ctx, logs.spec(generation, true), rec).expect("started");
        settle().await;
        sent.take();
        // The 14th poll matches the game, in the same tick the grace is over: no waiting frame at all.
        tick_over_checks(&handle, 14).await;
        let seen = sent.take();
        assert!(
            seen.iter().all(|line| !line.starts_with("waiting")),
            "{seen:?}"
        );
        assert_eq!(handle.phase(), Some(Phase::Running));
        handle.cancel();
    }
}
