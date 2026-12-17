//! The stall watchdog around one install or update run (the TS `installStallWatchdog.ts`).
//!
//! A run fails once [`INSTALL_NO_PROGRESS_TIMEOUT`] passes with no observed advance: a `percent`
//! above the last one seen, or a `bytes` string that differs from the last one seen. An event's
//! arrival re-arms nothing, so a runner that keeps reporting the same numbers (Steam's one-second
//! heartbeat) cannot keep a dead download alive (D-07). The window is the same for every runner
//! (D-06). While an install step waits on the user there is no deadline at all.
//!
//! [`Watchdog`] is the state machine and takes the time as an argument. [`with_stall_timeout`]
//! drives one over a run. It spawns nothing and owns no handle beyond its own future, so dropping
//! it ends the watchdog.

use std::future::Future;
use std::time::Duration;

use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::{sleep_until, Instant};

use crate::ports::Runner;

/// How long a run may go without an observed advance. One window for every runner (D-06).
pub const INSTALL_NO_PROGRESS_TIMEOUT: Duration = Duration::from_secs(8 * 60);

/// What a run's surroundings tell its watchdog. Both kinds name their app, and a watchdog ignores
/// an event for any other app.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchdogEvent {
    /// A progress update, with the TS `GameStatus` object (its `progress` holds `percent` and
    /// `bytes`).
    Progress { app_name: String, status: Value },
    /// A wait on the user (a UAC prompt, a setup question) began (`true`) or ended (`false`).
    AwaitingUser { app_name: String, awaiting: bool },
}

/// What one begin or end of a wait on the user did to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwaitingChange {
    /// Nothing: a nested begin, an end with a wait still open, or an end with no wait open.
    Unchanged,
    /// The first wait began, so the window is suspended.
    Paused,
    /// The last wait ended after `waited`, so a full window is armed.
    Rearmed { waited: Duration },
}

/// A window that elapsed with no observed advance: the TS `StallError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trip {
    /// Time since the window was last armed, at the moment of the trip.
    pub since_progress: Duration,
}

impl Trip {
    /// The failure text, under the caller's `label`.
    pub fn message(&self, label: &str) -> String {
        format!(
            "{label}: no progress observed for {}s (no-progress bound {}s)",
            whole_seconds(self.since_progress),
            whole_seconds(INSTALL_NO_PROGRESS_TIMEOUT)
        )
    }
}

/// The TS `Math.round(ms / 1000)`.
fn whole_seconds(duration: Duration) -> u128 {
    (duration.as_millis() + 500) / 1000
}

/// The window of one run. Make a new one per run: the last percent and bytes belong to that run,
/// and a resumed download may open below where the paused one stopped.
#[derive(Debug)]
pub struct Watchdog {
    last_percent: f64,
    last_bytes: Option<String>,
    armed_at: Instant,
    /// How many waits on the user are open.
    awaiting_depth: u32,
    /// When the outermost open wait began.
    paused_at: Instant,
}

impl Watchdog {
    /// A watchdog for a run that starts at `now`, with a full window armed. A run that never
    /// reports progress therefore gets a fixed ceiling.
    pub fn new(now: Instant) -> Watchdog {
        Watchdog {
            last_percent: -1.0,
            last_bytes: None,
            armed_at: now,
            awaiting_depth: 0,
            paused_at: now,
        }
    }

    /// Takes one `GameStatus` object. Only an advance changes anything: it records the payload's
    /// percent (also a lower one, when the bytes are what advanced) and bytes, and re-arms the
    /// window unless a wait on the user is open.
    pub fn on_progress(&mut self, status: &Value, now: Instant) {
        let Some(progress) = status.get("progress") else {
            return;
        };
        // Anything but a finite number counts as absent (T-93-11).
        let percent = progress
            .get("percent")
            .and_then(Value::as_f64)
            .filter(|percent| percent.is_finite());
        let bytes = progress.get("bytes").and_then(Value::as_str);
        let advanced = percent.is_some_and(|percent| percent > self.last_percent)
            || bytes.is_some_and(|bytes| Some(bytes) != self.last_bytes.as_deref());
        if !advanced {
            return;
        }
        if let Some(percent) = percent {
            self.last_percent = percent;
        }
        if let Some(bytes) = bytes {
            self.last_bytes = Some(bytes.to_owned());
        }
        if self.awaiting_depth == 0 {
            self.armed_at = now;
        }
    }

    /// Takes the begin (`true`) or end (`false`) of a wait on the user.
    pub fn on_awaiting(&mut self, awaiting: bool, now: Instant) -> AwaitingChange {
        if awaiting {
            self.awaiting_depth += 1;
            if self.awaiting_depth != 1 {
                return AwaitingChange::Unchanged;
            }
            self.paused_at = now;
            return AwaitingChange::Paused;
        }
        if self.awaiting_depth == 0 {
            return AwaitingChange::Unchanged;
        }
        self.awaiting_depth -= 1;
        if self.awaiting_depth != 0 {
            return AwaitingChange::Unchanged;
        }
        self.armed_at = now;
        AwaitingChange::Rearmed {
            waited: now.duration_since(self.paused_at),
        }
    }

    /// When the window runs out, or `None` while the run waits on the user.
    pub fn deadline(&self) -> Option<Instant> {
        (self.awaiting_depth == 0).then(|| self.armed_at + INSTALL_NO_PROGRESS_TIMEOUT)
    }

    /// The trip of a window that ran out at `now`.
    pub fn trip(&self, now: Instant) -> Trip {
        Trip {
            since_progress: now.duration_since(self.armed_at),
        }
    }
}

/// Runs `run_future` under a new [`Watchdog`] for `app`, fed by `events`.
///
/// `Ok` is the run's own output, when it ends first. `Err` is a stall: by then the abort
/// registered for `element`'s app has been signalled through `runner`, or the log says that none
/// was registered (D-05). `events` is dropped on return, so a late sender sees a closed channel.
///
/// A trip does not wait for the run to unwind. A caller that wants the run to go on to its own end
/// after a trip passes `&mut run` and keeps the future; a future passed by value is dropped.
pub async fn with_stall_timeout<F: Future>(
    app: &str,
    run_future: F,
    mut events: mpsc::Receiver<WatchdogEvent>,
    runner: &dyn Runner,
    element: &Json,
    log: &(dyn Fn(Level, &str) + Send + Sync),
) -> Result<F::Output, Trip> {
    let mut watchdog = Watchdog::new(Instant::now());
    let mut events_open = true;
    tokio::pin!(run_future);
    loop {
        let deadline = watchdog.deadline();
        tokio::select! {
            // In this order: a run that has ended is not a stall, and an advance that is already
            // queued when the window runs out re-arms it.
            biased;
            output = &mut run_future => return Ok(output),
            event = events.recv(), if events_open => match event {
                None => events_open = false,
                Some(event) => apply(&mut watchdog, app, event, log),
            },
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                let trip = watchdog.trip(Instant::now());
                // The abort is the cancellation and the returned trip is only its report, so the
                // abort comes first.
                if runner.abortable(element) {
                    log(
                        Level::Info,
                        &format!(
                            "Stall watchdog aborting in-flight download for {app} after a trip (no progress for {}s)",
                            whole_seconds(trip.since_progress)
                        ),
                    );
                    runner.abort(element);
                } else {
                    log(
                        Level::Warning,
                        &format!(
                            "Stall watchdog tripped for {app} but no abort controller is registered — nothing could be signalled"
                        ),
                    );
                }
                return Err(trip);
            }
        }
    }
}

fn apply(
    watchdog: &mut Watchdog,
    app: &str,
    event: WatchdogEvent,
    log: &(dyn Fn(Level, &str) + Send + Sync),
) {
    let now = Instant::now();
    match event {
        WatchdogEvent::Progress { app_name, status } if app_name == app => {
            watchdog.on_progress(&status, now);
        }
        WatchdogEvent::AwaitingUser { app_name, awaiting } if app_name == app => {
            match watchdog.on_awaiting(awaiting, now) {
                AwaitingChange::Unchanged => {}
                AwaitingChange::Paused => log(
                    Level::Info,
                    &format!("Stall watchdog paused for {app}: the install is waiting on the user"),
                ),
                AwaitingChange::Rearmed { waited } => log(
                    Level::Info,
                    &format!(
                        "Stall watchdog re-armed for {app} after {}s waiting on the user",
                        whole_seconds(waited)
                    ),
                ),
            }
        }
        WatchdogEvent::Progress { .. } | WatchdogEvent::AwaitingUser { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WINDOW: Duration = INSTALL_NO_PROGRESS_TIMEOUT;
    const MINUTE: Duration = Duration::from_secs(60);

    fn status(percent: f64, bytes: &str) -> Value {
        json!({ "progress": { "percent": percent, "bytes": bytes } })
    }

    #[tokio::test(start_paused = true)]
    async fn heartbeat_never_rearms() {
        let start = Instant::now();
        let mut watchdog = Watchdog::new(start);
        let first = start + MINUTE;
        watchdog.on_progress(&status(10.0, "1 MiB"), first);
        assert_eq!(watchdog.deadline(), Some(first + WINDOW));
        // 50 heartbeats over 7 min 59 s, each the same percent and bytes as the first report.
        let span = Duration::from_secs(7 * 60 + 59);
        for beat in 1..=50 {
            watchdog.on_progress(&status(10.0, "1 MiB"), first + span * beat / 50);
            assert_eq!(watchdog.deadline(), Some(first + WINDOW), "beat {beat}");
        }
        let late = first + span + Duration::from_secs(2);
        watchdog.on_progress(&status(10.0, "1 MiB"), late);
        assert!(watchdog.deadline().unwrap() < late);
    }

    #[test]
    fn unmatched_awaiting_end_ignored() {
        let start = Instant::now();
        let mut watchdog = Watchdog::new(start);
        let change = watchdog.on_awaiting(false, start + 5 * MINUTE);
        assert_eq!(change, AwaitingChange::Unchanged);
        assert_eq!(watchdog.deadline(), Some(start + WINDOW));
        // It left no negative depth behind: the next begin still suspends the window.
        let change = watchdog.on_awaiting(true, start + 6 * MINUTE);
        assert_eq!(change, AwaitingChange::Paused);
        assert_eq!(watchdog.deadline(), None);
    }

    #[test]
    fn nested_awaiting_rearms_once() {
        let start = Instant::now();
        let mut watchdog = Watchdog::new(start);
        let at = |minutes: u32| start + minutes * MINUTE;
        assert_eq!(watchdog.on_awaiting(true, at(0)), AwaitingChange::Paused);
        assert_eq!(
            watchdog.on_awaiting(true, at(10)),
            AwaitingChange::Unchanged
        );
        assert_eq!(
            watchdog.on_awaiting(false, at(20)),
            AwaitingChange::Unchanged
        );
        assert_eq!(watchdog.deadline(), None);
        assert_eq!(
            watchdog.on_awaiting(false, at(30)),
            AwaitingChange::Rearmed {
                waited: 30 * MINUTE
            }
        );
        assert_eq!(watchdog.deadline(), Some(at(30) + WINDOW));
    }

    #[test]
    fn a_percent_that_is_not_a_number_counts_as_absent() {
        let start = Instant::now();
        let mut watchdog = Watchdog::new(start);
        for percent in [
            json!("99"),
            json!(null),
            json!(true),
            json!([99]),
            json!({}),
        ] {
            let status = json!({ "progress": { "percent": percent } });
            watchdog.on_progress(&status, start + MINUTE);
            assert_eq!(watchdog.deadline(), Some(start + WINDOW), "{status}");
        }
        // The bytes rule still applies beside it.
        let status = json!({ "progress": { "percent": "99", "bytes": "2 MiB" } });
        watchdog.on_progress(&status, start + MINUTE);
        assert_eq!(watchdog.deadline(), Some(start + MINUTE + WINDOW));
    }
}
