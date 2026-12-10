//! The ports a bridged session's process monitor runs against (96.2-03).
//!
//! Three small seams, each answering one thing the TypeScript `bottleProcessMonitor.ts` reached through its deps:
//! the process listing ([`ProcessLister`], the `processListing` call), the window raiser ([`WindowRaiser`], the
//! boot-owned `windowRaiser.raise`) and the runs-for-me store's session record ([`PlaySessions`],
//! `recordPlaySession`). The frontend the monitor pushes its `gameStatusUpdate` frames through is the one the install
//! ops use, [`gamelib_steaminstall::ports::Frontend`].
//!
//! Nothing here reads a path, spawns a process or derives `Debug` (T-28-04): a listing is every process's command line
//! on the machine, so it is handed to the monitor and dropped, never logged.
//!
//! The no-op defaults [`crate::session::SessionCtx::new`] builds with are private to the crate: a context nobody
//! filled has a lister that fails by name, so a monitor started on it gives up after
//! [`crate::session::monitor::MAX_CONSECUTIVE_LISTING_FAILURES`] polls instead of watching nothing silently.

use gamelib_core::process::BoxFuture;
use gamelib_steaminstall::ports::Frontend;
use serde_json::Value;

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
