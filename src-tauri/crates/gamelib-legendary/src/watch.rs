//! The `installed.json` watcher (91.1-15, D-17, RESEARCH Pattern 6): a bounded mtime-and-size poll that keeps the
//! Rust library state following legendary's own writes (installs, uninstalls, CLI use), ported from
//! `installedJsonWatcher.ts`.
//!
//! # Poll, not `notify`
//!
//! 91-RESEARCH chose a poll over the `notify` crate: no new lock entry, and a stat of one file a second is nothing.
//! [`INSTALLED_JSON_POLL`] is one second: legendary rewrites the file only when an install, update or uninstall
//! finishes, and a second is below what a person notices between a finished install and the Library catching up.
//!
//! # Debounce
//!
//! The TS debounced 500 ms because legendary writes the file in pieces (T-35-41: a truncated document reached
//! `JSON.parse`). Here a changed state (mtime, size) must be seen on one tick and still hold on a later tick at least
//! [`INSTALLED_JSON_DEBOUNCE`] after the first sighting before the refresh runs; a state that moves again restarts the
//! window, and one that moves back to the last refreshed state cancels it. A document that still does not parse after the
//! window keeps the installed set and the mirror as they were ([`library::refresh_installed_keeping_on_failure`], T-91.1-34,
//! `golden/library/deltas.json` `watcher-keeps-installed-on-corrupt`): the state is committed all the same, so a file that stays
//! truncated is looked at once, and the write that completes it is a new state that runs the refresh.
//!
//! # The absent-at-boot quirk, fixed
//!
//! The TS armed `fs.watch` only when `installed.json` existed at boot, so the first install after a fresh sign-in was
//! seen only after a restart. A poll has no such precondition: an absent file is a state like any other, and the
//! file appearing is a change (`golden/library/deltas.json`, `watcher-absent-at-boot`).
//!
//! # Shutdown (the Rust shutdown contract)
//!
//! [`start`] takes the `legendary-installed-watch` registrant before it spawns, so an exit that begins at once still
//! waits for the task. Every sleep races the shutdown token, and the task ends (dropping the registrant) the moment it
//! is cancelled. Each refresh is a bounded read of two small files, so no tick holds the exit for long. The
//! task owns no child process and no thread of its own.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gamelib_core::shutdown::Shutdown;
use serde_json::json;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::ctx::LegendaryCtx;
use crate::library;

/// How often the file is looked at.
pub const INSTALLED_JSON_POLL: Duration = Duration::from_secs(1);

/// How long a changed state must hold before the refresh runs (`INSTALLED_JSON_REFRESH_DEBOUNCE_MS`).
pub const INSTALLED_JSON_DEBOUNCE: Duration = Duration::from_millis(500);

/// The registrant the task holds while it is armed.
const REGISTRANT_NAME: &str = "legendary-installed-watch";

/// The two durations a watcher runs on. [`WatchTiming::default`] is the pair above; a test passes shorter ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchTiming {
    pub poll: Duration,
    pub debounce: Duration,
}

impl Default for WatchTiming {
    fn default() -> Self {
        WatchTiming {
            poll: INSTALLED_JSON_POLL,
            debounce: INSTALLED_JSON_DEBOUNCE,
        }
    }
}

/// What a stat of the file says: `None` when it is absent (or cannot be read), else its mtime and length.
type FileState = Option<(Option<SystemTime>, u64)>;

fn stat_state(path: &Path) -> FileState {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

/// The debounce state machine, separate from the clock and the file so it is plain to test: it is fed each tick's
/// state and the time, and answers whether the refresh is due.
struct Debounce {
    /// The state the last refresh (or the boot) saw.
    committed: FileState,
    /// A changed state first seen at the instant.
    pending: Option<(FileState, Instant)>,
    window: Duration,
}

impl Debounce {
    fn new(committed: FileState, window: Duration) -> Debounce {
        Debounce {
            committed,
            pending: None,
            window,
        }
    }

    /// Feeds one tick. True when the changed state has held for the window and the refresh should run now.
    fn tick(&mut self, now: Instant, state: FileState) -> bool {
        if state == self.committed {
            // Nothing changed, or it changed and came back: nothing to do.
            self.pending = None;
            return false;
        }
        match self.pending {
            Some((seen, since)) if seen == state => {
                if now.saturating_duration_since(since) >= self.window {
                    self.committed = state;
                    self.pending = None;
                    return true;
                }
            }
            // A new change, or a change that moved again: the window starts over.
            _ => self.pending = Some((state, now)),
        }
        false
    }
}

/// Starts the watcher on the current tokio runtime with the standard timing. See [`start_with`].
pub fn start(ctx: Arc<LegendaryCtx>, shutdown: Shutdown) -> JoinHandle<()> {
    start_with(ctx, shutdown, WatchTiming::default())
}

/// Starts the watcher: the file is stat-ed once now (the boot's `init` has just read it, so that is the state the
/// task starts from), then every [`WatchTiming::poll`]. A change that holds for [`WatchTiming::debounce`] runs
/// [`library::refresh_installed_keeping_on_failure`] (which sends the mirror frame, and nothing when the content did not move, and
/// keeps the old state when the file will not parse) and then pushes `refreshLibrary` `legendary` to the renderer, as the TS did. Must be called inside a tokio runtime.
///
/// The task ends when `shutdown`'s token is cancelled. The registrant is taken here, before the spawn.
pub fn start_with(
    ctx: Arc<LegendaryCtx>,
    shutdown: Shutdown,
    timing: WatchTiming,
) -> JoinHandle<()> {
    let registrant = shutdown.register(REGISTRANT_NAME);
    let token = shutdown.token();
    let path = ctx.paths.installed_json.clone();
    let mut debounce = Debounce::new(stat_state(&path), timing.debounce);
    tokio::spawn(async move {
        // Held for the task's life; dropped on every way out.
        let _registrant = registrant;
        loop {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = tokio::time::sleep(timing.poll) => {}
            }
            if token.is_cancelled() {
                break;
            }
            if debounce.tick(Instant::now(), stat_state(&path))
                && library::refresh_installed_keeping_on_failure(&ctx)
            {
                ctx.launch
                    .engine
                    .emitter
                    .emit("refreshLibrary", vec![json!("legendary")]);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(len: u64) -> FileState {
        Some((None, len))
    }

    #[test]
    fn a_state_that_holds_for_the_window_is_due_once() {
        let t0 = Instant::now();
        let mut d = Debounce::new(None, Duration::from_millis(500));
        assert!(
            !d.tick(t0, state(1)),
            "first sighting only starts the window"
        );
        assert!(!d.tick(t0 + Duration::from_millis(400), state(1)));
        assert!(d.tick(t0 + Duration::from_millis(500), state(1)));
        assert!(
            !d.tick(t0 + Duration::from_secs(5), state(1)),
            "committed now"
        );
    }

    #[test]
    fn a_state_that_moves_again_restarts_the_window() {
        let t0 = Instant::now();
        let mut d = Debounce::new(None, Duration::from_millis(500));
        assert!(!d.tick(t0, state(1)));
        assert!(!d.tick(t0 + Duration::from_millis(400), state(2)));
        assert!(!d.tick(t0 + Duration::from_millis(800), state(2)));
        assert!(d.tick(t0 + Duration::from_millis(900), state(2)));
    }

    #[test]
    fn a_change_that_comes_back_is_not_due() {
        let t0 = Instant::now();
        let mut d = Debounce::new(state(1), Duration::from_millis(500));
        assert!(!d.tick(t0, state(2)));
        assert!(!d.tick(t0 + Duration::from_millis(100), state(1)));
        assert!(!d.tick(t0 + Duration::from_secs(2), state(1)));
    }
}
