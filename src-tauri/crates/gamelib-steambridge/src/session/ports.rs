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
//! Nothing here reads a path, spawns a process or derives `Debug` (T-28-04): a listing is every process's command line
//! on the machine, so it is handed to the monitor and dropped, never logged.
//!
//! The no-op defaults [`crate::session::SessionCtx::new`] builds with are private to the crate: a context nobody
//! filled has a lister that fails by name, so a monitor started on it gives up after
//! [`crate::session::monitor::MAX_CONSECUTIVE_LISTING_FAILURES`] polls instead of watching nothing silently.

use gamelib_core::process::BoxFuture;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{Map, Value};

use crate::bottle::stop::StopAnswer;
use crate::bottle::BottleFacts;
use crate::helper::ready::ReadyStatus;
use crate::helper::secret::Secret;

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

/// What the monitor hands the window raiser for a game it has just seen start.
#[derive(Clone, PartialEq, Eq)]
pub struct RaiseTarget {
    /// `bridge:<appId>`: the raiser's log context.
    pub context: String,
    /// The matched pids, as `ps` printed them.
    pub pids: Vec<String>,
    /// The distinct `.exe` names of the matched commands, in order of first appearance.
    pub process_names: Vec<String>,
}

/// Brings the game's window to the front (quick/261024-g3m). Best effort: it never fails and never blocks the monitor.
pub trait WindowRaiser: Send + Sync + 'static {
    /// Fire and forget: an implementation that waits for a window starts its own task and ends it on the shutdown
    /// token.
    fn raise(&self, app_id: &str, target: &RaiseTarget);
}

/// The runs-for-me session record (quick 261029-mkz, U-2).
pub trait PlaySessions: Send + Sync + 'static {
    /// A session of `duration_ms` (first match to the game's exit) ended with the game gone. The monitor calls it only
    /// for a session of at least [`crate::session::monitor::RUNS_FOR_ME_AUTO_THRESHOLD_MS`]; whether the game's record
    /// changes (only an unset game becomes `auto`) is the implementation's, and it pushes `runsForMeChanged` itself.
    fn record(&self, app_id: &str, duration_ms: u64);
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
    fn ensure(&self, app_id: &str, offline: bool) -> BoxFuture<EnsureAnswer>;
    /// Stops the helper `app_id`'s session uses; `true` when one was stopped. A failure reads as `false`.
    fn stop(&self, app_id: &str) -> BoxFuture<bool>;
}

/// The per-game state a session reads and writes: the bridge-running flag, the game's title, the engine selection
/// and the bridge-failed mark.
pub trait SessionLibrary: Send + Sync + 'static {
    /// Marks `app_id`'s bridge as failed for this session (`steamlib_bridge_failed`, `markBridgeFailedThisSession`):
    /// the next Play does not try the bridge again until the mark is cleared.
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()>;
    /// Sets or clears the bridge-running flag of `app_id` (`steamlib_bridge_running`).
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
    fn raise(&self, _app_id: &str, _target: &RaiseTarget) {}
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
    fn ensure(&self, _app_id: &str, _offline: bool) -> BoxFuture<EnsureAnswer> {
        Box::pin(async { EnsureAnswer::Rejected(crate::ops::NOT_READY) })
    }
    fn stop(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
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

/// The dialogs of a context nobody filled.
pub(crate) struct NoDialogs;

impl SessionDialogs for NoDialogs {
    fn show(&self, _: &str, _: &str, _: &str, _: &str, _: &Map<String, Value>) {}
}
