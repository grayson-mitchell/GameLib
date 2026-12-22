//! The connectivity monitor's decisions (98-04), ported from `src/backend/online_monitor.ts`.
//!
//! [`Monitor`] is a pure function of events to effects. It has no clock, no network and no IPC: the shell starts a probe
//! round when it sees [`Effect::StartRound`], arms a one-second timer on [`Effect::ScheduleRetryTick`], runs the fresh
//! offline check on [`Effect::StartFreshCheck`], and feeds every outcome back as an [`Event`]. Elapsed milliseconds arrive
//! in the event, never read here, so a replay is deterministic.
//!
//! Every behaviour is pinned to goldens recorded from the real `createOnlineMonitor` (the TS recorder is
//! `src/backend/testUtils/onlineMonitorOracle`), replayed by `tests/golden_connectivity.rs`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The first retry wait in seconds, and the step each failed round adds to the next wait (5, 10, 15, ...).
pub const DEFAULT_RETRY_SECONDS: u64 = 5;

/// One countdown tick.
pub const RETRY_TICK_MS: u64 = 1_000;

/// How often the shell re-checks, on its own, that an `online` status is still true. The shell arms an interval of this
/// period at start and sends [`Event::WatchTick`] on every beat.
pub const OFFLINE_WATCH_INTERVAL_MS: u64 = 15_000;

/// The four public URLs one probe round races (any answer from any one of them counts, whatever its HTTP status). The
/// shell sends a failed round's failures in this order, which is the order the TS lists them in its log line.
pub const PROBE_URLS: [&str; 4] = [
    "https://github.com",
    "https://store.epicgames.com",
    "https://gog.com",
    "https://cloudflare-dns.com/",
];

/// The source text of a status the renderer asked for (the TS `'from renderer'`).
pub const SOURCE_RENDERER: &str = "from renderer";

/// The three-state connectivity status. `check-online` is "unknown, probing".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectivityStatus {
    Online,
    Offline,
    CheckOnline,
}

impl ConnectivityStatus {
    /// The wire spelling, as the TS status string and the log line use it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::CheckOnline => "check-online",
        }
    }
}

impl fmt::Display for ConnectivityStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What the renderer is sent on `connectivity-changed` and answered on `get-connectivity-status`. `epoch` names this
/// process and `seq` counts every publish, so the renderer can tell a stale snapshot from a newer one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityPush {
    pub status: ConnectivityStatus,
    pub retry_in: u64,
    pub epoch: String,
    pub seq: u64,
}

/// One probe request that failed in a round: the host, the reason word (an error code or message) and how long it took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeFailure {
    pub host: String,
    pub reason: String,
    pub elapsed_ms: u64,
}

/// What the shell tells the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The monitor starts: the first status is always `check-online` and the first round decides. Every other event is
    /// ignored until this one has run (the TS registers its listeners in `start()`), and a second `Start` is ignored.
    Start,
    /// A status move: the renderer's `connectivity-changed` or `set-connectivity-online`. `source` is the log suffix.
    SetStatus {
        status: ConnectivityStatus,
        source: Option<String>,
    },
    /// A probe round got an answer (any HTTP status) from `host`. `round` is the id [`Effect::StartRound`] named.
    RoundAnswered {
        round: u64,
        host: String,
        status_code: u16,
        elapsed_ms: u64,
    },
    /// Every host of a probe round failed, in [`PROBE_URLS`] order.
    RoundFailed {
        round: u64,
        failures: Vec<ProbeFailure>,
    },
    /// The countdown timer [`Effect::ScheduleRetryTick`] named has fired.
    RetryTick { timer: u64 },
    /// The offline watch interval beat.
    WatchTick,
    /// The fresh offline check [`Effect::StartFreshCheck`] asked for answered.
    FreshCheckDone { offline: bool },
    /// The fresh offline check failed; `error` is its text (the TS logs the error's stack).
    FreshCheckFailed { error: String },
    /// A backend caller found a fresh offline reading at `reason` (for example `launch`) and names the `finding`.
    Recheck { reason: String, finding: String },
}

/// Log severity: the TS `logInfo` and `logError`. Every line carries the `Connection` prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Error,
}

/// What the machine asks the shell to do, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Send this to the renderer on `connectivity-changed`.
    Publish(ConnectivityPush),
    /// Start a probe round named `round`: race [`PROBE_URLS`] and answer with [`Event::RoundAnswered`] or
    /// [`Event::RoundFailed`].
    StartRound { round: u64 },
    /// Abort probe round `round`; whatever it later reports is ignored.
    CancelRound { round: u64 },
    /// Fire [`Event::RetryTick`] for `timer` after `after_ms`.
    ScheduleRetryTick { timer: u64, after_ms: u64 },
    /// Cancel the countdown timer `timer`.
    CancelRetryTick { timer: u64 },
    /// Run the fresh offline check and answer with [`Event::FreshCheckDone`] or [`Event::FreshCheckFailed`].
    StartFreshCheck,
    /// The status moved: tell the backend listeners (the TS connectivity emitter).
    StatusChanged(ConnectivityStatus),
    /// Write one log line.
    Log { level: LogLevel, line: String },
}

/// The connectivity state machine.
#[derive(Debug, Clone)]
pub struct Monitor {
    epoch: String,
    seq: u64,
    status: ConnectivityStatus,
    retry_in: u64,
    time_between_retries: u64,
    started: bool,
    /// The probe round in flight, if any. At most one is ever in flight.
    round: Option<u64>,
    last_round: u64,
    /// The pending countdown timer, if any.
    retry_timer: Option<u64>,
    last_timer: u64,
    /// True while a fresh offline check from the watch is running: ticks that land meanwhile are skipped.
    watch_in_flight: bool,
}

impl Monitor {
    /// A monitor that has not started: `check-online`, nothing published, `seq` 0. `epoch` identifies this process.
    pub fn new(epoch: String) -> Self {
        Self {
            epoch,
            seq: 0,
            status: ConnectivityStatus::CheckOnline,
            retry_in: 0,
            time_between_retries: DEFAULT_RETRY_SECONDS,
            started: false,
            round: None,
            last_round: 0,
            retry_timer: None,
            last_timer: 0,
            watch_in_flight: false,
        }
    }

    /// The current state, as the renderer pulls it on `get-connectivity-status`: always equal to the last publish.
    pub fn snapshot(&self) -> ConnectivityPush {
        ConnectivityPush {
            status: self.status,
            retry_in: self.retry_in,
            epoch: self.epoch.clone(),
            seq: self.seq,
        }
    }

    /// The current status.
    pub fn status(&self) -> ConnectivityStatus {
        self.status
    }

    /// Feeds one event and returns what the shell must do, in order.
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let mut out = Vec::new();
        if !self.started && !matches!(event, Event::Start) {
            return out;
        }
        match event {
            Event::Start => {
                if !self.started {
                    self.started = true;
                    self.set_status(ConnectivityStatus::CheckOnline, None, &mut out);
                }
            }
            Event::SetStatus { status, source } => {
                self.set_status(status, source.as_deref(), &mut out);
            }
            Event::RoundAnswered {
                round,
                host,
                status_code,
                elapsed_ms,
            } => {
                // A cancelled or replaced round's answer is not this round's news to report.
                if self.round != Some(round) {
                    return out;
                }
                self.round = None;
                out.push(info(format!(
                    "Connectivity probe answered by {host} (HTTP {status_code}, {elapsed_ms}ms)"
                )));
                self.set_status(ConnectivityStatus::Online, None, &mut out);
            }
            Event::RoundFailed { round, failures } => {
                // An aborted round rejects every request with a cancel error, which is the opposite of "the network is
                // down": a cancelled or replaced round's failure is ignored.
                if self.round != Some(round) {
                    return out;
                }
                self.round = None;
                let failures: Vec<String> = failures
                    .iter()
                    .map(|f| format!("{}: {} after {}ms", f.host, f.reason, f.elapsed_ms))
                    .collect();
                out.push(info(format!(
                    "Connectivity probe failed on every host ({})",
                    failures.join("; ")
                )));
                let wait = self.time_between_retries;
                self.time_between_retries += DEFAULT_RETRY_SECONDS;
                self.retry(wait, &mut out);
            }
            Event::RetryTick { timer } => {
                // Only the countdown the machine armed counts: a timer cancelled by a status move is stale.
                if self.retry_timer != Some(timer) {
                    return out;
                }
                self.retry_timer = None;
                self.retry(self.retry_in.saturating_sub(1), &mut out);
            }
            Event::WatchTick => {
                if self.status != ConnectivityStatus::Online || self.watch_in_flight {
                    return out;
                }
                self.watch_in_flight = true;
                out.push(Effect::StartFreshCheck);
            }
            Event::FreshCheckDone { offline } => {
                if !self.watch_in_flight {
                    return out;
                }
                self.watch_in_flight = false;
                // The status may have moved while the check ran: only an `online` one is ours to flip.
                if offline && self.status == ConnectivityStatus::Online {
                    self.set_status(
                        ConnectivityStatus::CheckOnline,
                        Some("periodic check found offline"),
                        &mut out,
                    );
                }
            }
            Event::FreshCheckFailed { error } => {
                if !self.watch_in_flight {
                    return out;
                }
                self.watch_in_flight = false;
                // Fail open: a broken check must never read as offline.
                out.push(Effect::Log {
                    level: LogLevel::Error,
                    line: format!("Connectivity: periodic check failed: {error}"),
                });
            }
            Event::Recheck { reason, finding } => {
                // Never set `offline` directly: nothing would ever leave it. Hand the decision back to the probe loop.
                if self.status != ConnectivityStatus::Online {
                    return out;
                }
                self.set_status(
                    ConnectivityStatus::CheckOnline,
                    Some(&format!("fresh check at {reason} found {finding}")),
                    &mut out,
                );
            }
        }
        out
    }

    fn publish(&mut self, out: &mut Vec<Effect>) {
        self.seq += 1;
        out.push(Effect::Publish(self.snapshot()));
    }

    /// Whatever was probing or counting down belongs to the previous status.
    fn cancel_probing(&mut self, out: &mut Vec<Effect>) {
        if let Some(round) = self.round.take() {
            out.push(Effect::CancelRound { round });
        }
        if let Some(timer) = self.retry_timer.take() {
            out.push(Effect::CancelRetryTick { timer });
        }
    }

    fn set_status(
        &mut self,
        status: ConnectivityStatus,
        source: Option<&str>,
        out: &mut Vec<Effect>,
    ) {
        let suffix = source.map(|s| format!(" ({s})")).unwrap_or_default();
        out.push(info(format!("Connectivity: {status}{suffix}")));

        self.status = status;
        self.cancel_probing(out);
        self.retry_in = 0;
        if status != ConnectivityStatus::CheckOnline {
            self.time_between_retries = DEFAULT_RETRY_SECONDS;
        }

        self.publish(out);
        out.push(Effect::StatusChanged(status));

        if status == ConnectivityStatus::CheckOnline {
            self.ping_sites(out);
        }
    }

    /// Runs only while the status is `check-online`: reached from the failure of a round that was not cancelled, or from
    /// its own timer, and a status move clears both.
    fn retry(&mut self, seconds: u64, out: &mut Vec<Effect>) {
        self.retry_in = seconds;
        // The countdown reaches the renderer.
        self.publish(out);

        if seconds > 0 {
            // Still counting down: repeat.
            if let Some(timer) = self.retry_timer.take() {
                out.push(Effect::CancelRetryTick { timer });
            }
            self.last_timer += 1;
            let timer = self.last_timer;
            self.retry_timer = Some(timer);
            out.push(Effect::ScheduleRetryTick {
                timer,
                after_ms: RETRY_TICK_MS,
            });
        } else {
            // Retry the probe.
            self.retry_timer = None;
            self.ping_sites(out);
        }
    }

    fn ping_sites(&mut self, out: &mut Vec<Effect>) {
        // Always called with nothing in flight: a status move cancels whatever was running before it starts a round,
        // and the countdown only reaches here after its own round has settled.
        self.last_round += 1;
        let round = self.last_round;
        self.round = Some(round);
        out.push(info("Pinging external endpoints".to_string()));
        out.push(Effect::StartRound { round });
    }
}

fn info(line: String) -> Effect {
    Effect::Log {
        level: LogLevel::Info,
        line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_happens_before_start() {
        let mut monitor = Monitor::new("e".to_string());
        let effects = monitor.handle(Event::SetStatus {
            status: ConnectivityStatus::Online,
            source: Some(SOURCE_RENDERER.to_string()),
        });
        assert!(effects.is_empty());
        let snapshot = monitor.snapshot();
        assert_eq!(snapshot.status, ConnectivityStatus::CheckOnline);
        assert_eq!(snapshot.seq, 0);
    }

    #[test]
    fn a_second_start_is_ignored() {
        let mut monitor = Monitor::new("e".to_string());
        assert!(!monitor.handle(Event::Start).is_empty());
        assert!(monitor.handle(Event::Start).is_empty());
        assert_eq!(monitor.snapshot().seq, 1);
    }

    #[test]
    fn a_stale_timer_or_check_answer_does_nothing() {
        let mut monitor = Monitor::new("e".to_string());
        monitor.handle(Event::Start);
        // No countdown is armed, and no fresh check was asked for.
        assert!(monitor.handle(Event::RetryTick { timer: 1 }).is_empty());
        assert!(monitor
            .handle(Event::FreshCheckDone { offline: true })
            .is_empty());
        assert!(monitor
            .handle(Event::FreshCheckFailed {
                error: "late".to_string()
            })
            .is_empty());
        assert_eq!(monitor.snapshot().seq, 1);
    }

    #[test]
    fn the_probe_urls_are_the_four_the_ts_races() {
        assert_eq!(PROBE_URLS.len(), 4);
        assert!(PROBE_URLS.iter().all(|url| url.starts_with("https://")));
    }

    #[test]
    fn the_wire_spelling_of_a_status_is_kebab_case() {
        for status in [
            ConnectivityStatus::Online,
            ConnectivityStatus::Offline,
            ConnectivityStatus::CheckOnline,
        ] {
            assert_eq!(serde_json::to_value(status).unwrap(), status.as_str());
        }
        assert!(serde_json::from_value::<ConnectivityStatus>(serde_json::json!("banana")).is_err());
    }
}
