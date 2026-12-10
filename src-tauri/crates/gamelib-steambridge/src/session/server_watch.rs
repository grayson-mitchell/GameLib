//! The dead-wineserver watch of a live bridged session (96.2-04, STM-04; the TypeScript is the `watchSessionServer`
//! half of `bottleProcessMonitor.ts` and `bridgeServerWatch.ts`).
//!
//! A bridged game talks to its bottle's wineserver for everything it does. When that server is killed or crashes
//! mid-session the game exe keeps running headless, so the process monitor never sees the game go, and GameLib shows
//! it as running (and Mac Steam keeps announcing "playing") until the user presses Stop. The watch ends the session
//! itself: the monitor counts ticks, and when a server it learned has been gone long enough it runs the watch's gone
//! action, which reaps the bottle.
//!
//! **The split.** The monitor owns the ticks and the debounce ([`ServerState`], driven from the poll loop) and
//! knows nothing of Wine; a [`ServerWatch`] owns what is Wine's: how the server's pid is learned and what ending the
//! session means. The test rig's watch is a scripted [`ServerWatch`]; the production one is [`BridgeServerWatch`].
//!
//! **What "gone" means.** Only a pid the watch positively learned is ever declared gone, and only by its absence from
//! the full process listing (every line's leading pid, parsed or not) on [`SERVER_GONE_CONFIRM_TICKS`] consecutive
//! ticks that each still matched a game process. A server it could not name, a failed lookup or a failed `ps` is
//! "nothing known", never "gone".

use std::collections::HashSet;

use gamelib_core::process::BoxFuture;

/// How many consecutive ticks a learned wineserver pid must be missing from the listing, with a game process still
/// matched on each of them, before the server counts as gone. At the 1.5 s cadence that is at least 4.5 s of absence:
/// past Wine's own ~3 s idle shutdown and the probe and stop windows the launch path owns, which a live session
/// never sees.
pub const SERVER_GONE_CONFIRM_TICKS: u32 = 4;

/// While the server's pid is not yet known, ask for it on the first tick of a match and then every this many ticks.
pub const SERVER_LOOKUP_EVERY_TICKS: u32 = 3;

/// Give up identifying the server after this many answers that named no single wineserver; the watch stays off.
pub const SERVER_LOOKUP_MAX_ATTEMPTS: u32 = 12;

/// A live session's wineserver watch. Both members are the caller's, so the monitor stays free of any bottle or
/// Wine knowledge: it only counts ticks.
pub trait ServerWatch: Send + Sync + 'static {
    /// The pid of the session's wineserver as `ps` prints it, or `None` when it cannot be named (no server among the
    /// bottle's processes, more than one). Asked while a game process is matched and the pid is not known yet. `Err`
    /// carries a fixed word (a failed lookup is warned and retried). A pid that is answered must be the live
    /// server's. At most one lookup is in flight per monitor.
    fn lookup(&self) -> BoxFuture<Result<Option<String>, String>>;

    /// Called at most once per monitor, when the pid [`ServerWatch::lookup`] answered has been absent from the
    /// listing for [`SERVER_GONE_CONFIRM_TICKS`] consecutive ticks while a game process was still matched. `Err`
    /// is logged (the app only) and does not touch the poll loop. It must return promptly: the poll loop calls it.
    fn on_gone(&self, server_pid: &str) -> Result<(), String>;
}

/// What one tick of the watch asks the monitor to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ServerStep {
    /// Nothing this tick.
    Idle,
    /// Start one lookup (the watch has marked it in flight).
    Lookup,
    /// The lookup attempts are spent; the watch is off for this session. Carries the number of lookups made.
    GaveUp(u32),
    /// The learned pid has been absent long enough: run the gone action, once. Carries the pid.
    Gone(String),
}

/// What the watch has learned so far: the monitor's per-session bookkeeping (`ServerWatchState`).
#[derive(Debug, Default)]
pub(super) struct ServerState {
    /// The server's pid once a lookup has named it.
    pid: Option<String>,
    lookup_in_flight: bool,
    lookups: u32,
    ticks_since_lookup: u32,
    /// Consecutive ticks the pid has been missing from the listing.
    absent_ticks: u32,
    /// Fired, or given up: nothing more to do.
    done: bool,
}

impl ServerState {
    /// One tick, taken only while a game process is matched on it. `listed` is every pid the listing showed.
    pub(super) fn tick(&mut self, listed: &HashSet<String>) -> ServerStep {
        if self.done {
            return ServerStep::Idle;
        }
        let Some(pid) = self.pid.as_deref() else {
            if self.lookup_in_flight {
                return ServerStep::Idle;
            }
            if self.lookups > 0 {
                self.ticks_since_lookup += 1;
                if self.ticks_since_lookup < SERVER_LOOKUP_EVERY_TICKS {
                    return ServerStep::Idle;
                }
            }
            if self.lookups >= SERVER_LOOKUP_MAX_ATTEMPTS {
                self.done = true;
                return ServerStep::GaveUp(self.lookups);
            }
            self.lookups += 1;
            self.ticks_since_lookup = 0;
            self.lookup_in_flight = true;
            return ServerStep::Lookup;
        };
        if listed.contains(pid) {
            self.absent_ticks = 0;
            return ServerStep::Idle;
        }
        self.absent_ticks += 1;
        if self.absent_ticks < SERVER_GONE_CONFIRM_TICKS {
            return ServerStep::Idle;
        }
        self.done = true;
        ServerStep::Gone(pid.to_string())
    }

    /// A lookup ended: it is no longer in flight, and a pid it named is the one to watch.
    pub(super) fn lookup_finished(&mut self, learned: Option<String>) {
        self.lookup_in_flight = false;
        if let Some(pid) = learned {
            self.pid = Some(pid);
            self.absent_ticks = 0;
        }
    }
}

/// Every pid a `ps` listing shows, whatever its command column looks like: a missing pid is read as "gone", so a line
/// the match parser would drop must still count as present (`/^\s*(\d+)\b/` of the TypeScript `matchedProcesses`).
pub(super) fn listed_pids(listing: &str) -> HashSet<String> {
    listing
        .split('\n')
        .filter_map(|line| {
            let rest = line.trim_start();
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            // `\b` after the digits: the next character must not be a word character.
            let next = rest.as_bytes().get(digits).copied();
            let word = next.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
            (!word).then(|| rest[..digits].to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(pids: &[&str]) -> HashSet<String> {
        pids.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn the_constants_are_the_typescript_ones() {
        assert_eq!(SERVER_GONE_CONFIRM_TICKS, 4);
        assert_eq!(SERVER_LOOKUP_EVERY_TICKS, 3);
        assert_eq!(SERVER_LOOKUP_MAX_ATTEMPTS, 12);
    }

    #[test]
    fn the_listing_pid_set_counts_every_line_whatever_its_command() {
        let text = "  100 /bin/a\n3000\n  4242 x y\n12ab foo\nnot a line\n\n 7\tz";
        assert_eq!(listed_pids(text), listed(&["100", "3000", "4242", "7"]));
    }

    #[test]
    fn a_pid_is_asked_for_on_the_first_tick_and_every_third_after_while_one_lookup_is_in_flight() {
        let mut s = ServerState::default();
        let none = listed(&[]);
        assert_eq!(s.tick(&none), ServerStep::Lookup);
        // In flight: nothing, and the spacing does not count.
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        s.lookup_finished(None);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Idle);
        assert_eq!(s.tick(&none), ServerStep::Lookup);
    }

    #[test]
    fn the_watch_gives_up_after_twelve_lookups_and_then_stays_off() {
        let mut s = ServerState::default();
        let none = listed(&[]);
        for _ in 0..SERVER_LOOKUP_MAX_ATTEMPTS {
            assert_eq!(s.tick(&none), ServerStep::Lookup);
            s.lookup_finished(None);
            assert_eq!(s.tick(&none), ServerStep::Idle);
            assert_eq!(s.tick(&none), ServerStep::Idle);
        }
        assert_eq!(s.tick(&none), ServerStep::GaveUp(12));
        for _ in 0..10 {
            assert_eq!(s.tick(&none), ServerStep::Idle);
        }
    }

    #[test]
    fn a_learned_pid_absent_for_four_ticks_is_gone_once_and_a_blip_resets() {
        let mut s = ServerState::default();
        assert_eq!(s.tick(&listed(&["3000"])), ServerStep::Lookup);
        s.lookup_finished(Some("3000".to_string()));
        let without = listed(&["4242"]);
        for _ in 0..3 {
            assert_eq!(s.tick(&without), ServerStep::Idle);
        }
        assert_eq!(s.tick(&listed(&["3000"])), ServerStep::Idle, "a blip");
        for _ in 0..3 {
            assert_eq!(s.tick(&without), ServerStep::Idle);
        }
        assert_eq!(s.tick(&without), ServerStep::Gone("3000".to_string()));
        assert_eq!(s.tick(&without), ServerStep::Idle, "only once");
    }
}
