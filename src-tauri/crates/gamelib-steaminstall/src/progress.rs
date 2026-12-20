//! Progress frames (90.1-11): the Rust port of `depotRust/progressBridge.ts` (`createProgressBridge`)
//! and the helpers it used from `depotRust/progress.ts`.
//!
//! A [`ProgressMapper`] turns the depot job's [`JobEvent`]s into what the renderer saw from the TS
//! bridge: a `gameStatusUpdate` on `planned` (repair or update only) and on `stage`, and a throttled
//! `progressUpdate` with the rolling rate, the ETA and a percent capped at 100. Every `progressUpdate`
//! is followed by exactly one bus event `progressUpdate-<appName>` with the same payload: the sidecar
//! frame that keeps the TS install stall watchdog alive (Pitfall 1). Without it a long install is
//! aborted at 8 minutes. The TS also mirrored each `gameStatusUpdate` onto the bus; nothing consumes
//! that mirror (90.1-RESEARCH A4), so it is not sent.
//!
//! No timers: the depot job's own heartbeat arrives as progress events, and an event with unchanged
//! counters re-sends the payload once the throttle window has passed.
//!
//! Numbers are written the way `JSON.stringify` writes them (an integral value as an integer), so the
//! payload the renderer gets is byte-for-byte the one the TS sent.
//!
//! Logs (T-90.1-27): `warning` and `hostSummary` events only log. The warning text is the depot crate's
//! own, which is never a token, key or URL query; a host summary names host labels and counts only.

use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_depot::job::{HostStat, JobEventBody};
use gamelib_depot::JobEvent;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ports::Frontend;

pub use gamelib_steampoll::progress::{format_eta, rolling_rate_mib_s};
pub use gamelib_steampoll::update::format_file_size;

/// `PROGRESS_THROTTLE_MS`: a progress payload goes out at most this often unless the percent moved.
pub const PROGRESS_THROTTLE_MS: f64 = 500.0;
/// `PROGRESS_THROTTLE_PERCENT`: a move of this many percent sends a payload inside the time window.
pub const PROGRESS_THROTTLE_PERCENT: f64 = 1.0;

/// `STEAM_UPDATE_PLANNING_CONTEXT`: the status context of the delta plan phase (Phase 74, D-10).
pub const STEAM_UPDATE_PLANNING_CONTEXT: &str = "steam-update-planning";
/// `STEAM_UPDATE_COMMITTING_CONTEXT`: the status context of the delta commit phase.
pub const STEAM_UPDATE_COMMITTING_CONTEXT: &str = "steam-update-committing";

/// The renderer channel a progress payload goes out on.
pub const PROGRESS_CHANNEL: &str = "progressUpdate";
/// The renderer channel a status change goes out on.
pub const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// The bus event that feeds the TS stall watchdog for `app_name`.
pub fn progress_bus_event(app_name: &str) -> String {
    format!("{PROGRESS_CHANNEL}-{app_name}")
}

/// The bridge's `opts`. `repair` wins over `update`: a bridge Verify reads `repairing`, never
/// `installing` or `updating` (quick 261120-p2j).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ProgressOpts {
    pub update: bool,
    pub repair: bool,
}

/// The level a log-only event logs at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warning,
}

/// The log line a `warning` or `hostSummary` event writes, or `None` for any other event. Pure, so a
/// replay can compare it with the line the TS logged.
pub fn log_line(body: &JobEventBody) -> Option<(LogLevel, String)> {
    match body {
        JobEventBody::Warning { message, count } => {
            let times = if *count > 1 {
                format!(" (x{count})")
            } else {
                String::new()
            };
            Some((LogLevel::Warning, format!("[depot-rust] {message}{times}")))
        }
        JobEventBody::HostSummary { hosts } => Some((LogLevel::Info, host_summary_line(hosts))),
        _ => None,
    }
}

/// The three hosts with the most failures (a stable sort, as `Array.prototype.sort`), each as
/// `host:<chunks>ok/<failures>fail`.
fn host_summary_line(hosts: &[HostStat]) -> String {
    let mut sorted: Vec<&HostStat> = hosts.iter().collect();
    sorted.sort_by_key(|h| std::cmp::Reverse(h.failures));
    let worst = sorted
        .iter()
        .take(3)
        .map(|h| format!("{}:{}ok/{}fail", h.host, h.chunks, h.failures))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "[Timing] chunk-stream stats: hosts={} worstHosts=[{worst}]",
        hosts.len()
    )
}

/// How `JSON.stringify` writes a number: an integral value as an integer, a non-finite one as `null`.
pub fn js_number(n: f64) -> Value {
    if !n.is_finite() {
        Value::Null
    } else if n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        if n >= 0.0 {
            json!(n as u64)
        } else {
            json!(n as i64)
        }
    } else {
        json!(n)
    }
}

/// JS `Math.round`: half rounds toward +infinity.
fn js_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// The Rust `createProgressBridge`: one per job run, fed every event the job sends.
pub struct ProgressMapper {
    app_name: String,
    runner: String,
    opts: ProgressOpts,
    frontend: Arc<dyn Frontend>,
    clock: Arc<dyn Clock>,
    // The TS bridge's closure state. JS numbers are doubles, so the counters are too: bytes that go
    // backwards give a negative delta, never an underflow.
    total_bytes: f64,
    t_start: f64,
    run_start_bytes: f64,
    last_emit_bytes: f64,
    last_emit_net_bytes: f64,
    last_emit_time: f64,
    last_down_speed: f64,
    last_disk_speed: f64,
    started: bool,
}

impl ProgressMapper {
    /// A mapper for `app_name` (the TS `appName`) on `runner` (`steam`).
    pub fn new(
        app_name: impl Into<String>,
        runner: impl Into<String>,
        opts: ProgressOpts,
        frontend: Arc<dyn Frontend>,
        clock: Arc<dyn Clock>,
    ) -> ProgressMapper {
        ProgressMapper {
            app_name: app_name.into(),
            runner: runner.into(),
            opts,
            frontend,
            clock,
            total_bytes: 0.0,
            t_start: 0.0,
            run_start_bytes: 0.0,
            last_emit_bytes: 0.0,
            last_emit_net_bytes: 0.0,
            last_emit_time: 0.0,
            last_down_speed: 0.0,
            last_disk_speed: 0.0,
            started: false,
        }
    }

    /// `onEvent`, branch for branch.
    pub fn on_event(&mut self, ev: &JobEvent) {
        match &ev.body {
            JobEventBody::Planned { total_bytes, .. } => {
                self.total_bytes = *total_bytes as f64;
                if self.opts.repair {
                    self.status("repairing", None);
                } else if self.opts.update {
                    self.status("updating", None);
                }
            }
            JobEventBody::Stage { stage } => {
                // The card keeps the status its job kind already set: a repair stays on `repairing`
                // and a plain install on `installing`, neither with a delta context. Only an update
                // job shows `updating`, with the planning or committing context. (The recorded
                // TypeScript sent `updating` for every stage; 90.5-01.)
                if self.opts.repair {
                    self.status("repairing", None);
                } else if self.opts.update {
                    let context = if stage == "delta_planning" {
                        STEAM_UPDATE_PLANNING_CONTEXT
                    } else {
                        STEAM_UPDATE_COMMITTING_CONTEXT
                    };
                    self.status("updating", Some(context));
                } else {
                    self.status("installing", None);
                }
            }
            body @ (JobEventBody::Warning { .. } | JobEventBody::HostSummary { .. }) => {
                match log_line(body) {
                    Some((LogLevel::Warning, line)) => log::warn!("{line}"),
                    Some((LogLevel::Info, line)) => log::info!("{line}"),
                    None => {}
                }
            }
            JobEventBody::Progress {
                done_bytes,
                net_bytes,
                total_bytes,
                ..
            } => self.on_progress(*done_bytes as f64, *net_bytes as f64, *total_bytes as f64),
        }
    }

    fn on_progress(&mut self, done_bytes: f64, net_bytes: f64, total_bytes: f64) {
        let t = self.clock.now_ms() as f64;
        if !self.started {
            self.started = true;
            self.t_start = t;
            self.last_emit_time = t;
            self.run_start_bytes = done_bytes;
            self.last_emit_bytes = done_bytes;
            self.last_emit_net_bytes = net_bytes;
        }
        if total_bytes > 0.0 {
            self.total_bytes = total_bytes;
        }
        let percent_delta = if self.total_bytes > 0.0 {
            ((done_bytes - self.last_emit_bytes) / self.total_bytes) * 100.0
        } else {
            0.0
        };
        let time_delta = t - self.last_emit_time;
        // D-18 (copied): every event in the first emit's millisecond bypasses both throttles.
        if percent_delta < PROGRESS_THROTTLE_PERCENT
            && time_delta < PROGRESS_THROTTLE_MS
            && t != self.t_start
        {
            return;
        }
        self.last_down_speed = rolling_rate_mib_s(
            net_bytes - self.last_emit_net_bytes,
            time_delta,
            self.last_down_speed,
        );
        self.last_disk_speed = rolling_rate_mib_s(
            done_bytes - self.last_emit_bytes,
            time_delta,
            self.last_disk_speed,
        );
        self.last_emit_bytes = done_bytes;
        self.last_emit_net_bytes = net_bytes;
        self.last_emit_time = t;

        let elapsed_sec = (t - self.t_start) / 1000.0;
        let avg_bytes_per_sec = if elapsed_sec > 0.0 {
            (done_bytes - self.run_start_bytes) / elapsed_sec
        } else {
            0.0
        };
        let remaining = (self.total_bytes - done_bytes).max(0.0);
        let eta_sec = if avg_bytes_per_sec > 0.0 {
            remaining / avg_bytes_per_sec
        } else {
            0.0
        };
        let percent = if self.total_bytes > 0.0 {
            js_round((done_bytes / self.total_bytes) * 100.0).min(100.0)
        } else {
            0.0
        };
        let eta = if eta_sec.is_finite() && eta_sec > 0.0 {
            format_eta(eta_sec)
        } else {
            String::new()
        };
        let status = if self.opts.repair {
            "repairing"
        } else {
            "installing"
        };
        let payload = json!({
            "appName": self.app_name,
            "runner": self.runner,
            "status": status,
            "progress": {
                "percent": js_number(percent),
                "bytes": format_file_size(done_bytes),
                "downSpeed": js_number(self.last_down_speed),
                "diskSpeed": js_number(self.last_disk_speed),
                "eta": eta,
            },
        });
        self.frontend.emit(PROGRESS_CHANNEL, payload.clone());
        self.frontend
            .bus(&progress_bus_event(&self.app_name), payload);
    }

    /// `sendGameStatusUpdate` to the renderer (the bus mirror has no consumer, A4).
    fn status(&self, status: &str, context: Option<&str>) {
        let mut payload = Map::new();
        payload.insert("appName".into(), json!(self.app_name));
        payload.insert("runner".into(), json!(self.runner));
        payload.insert("status".into(), json!(status));
        if let Some(context) = context {
            payload.insert("context".into(), json!(context));
        }
        self.frontend.emit(STATUS_CHANNEL, Value::Object(payload));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_number_writes_integral_values_as_integers() {
        assert_eq!(js_number(4.0), json!(4));
        assert_eq!(js_number(4.5), json!(4.5));
        assert_eq!(js_number(f64::NAN), Value::Null);
    }

    #[test]
    fn js_round_rounds_half_up() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(2.4999), 2.0);
        assert_eq!(js_round(99.5), 100.0);
    }

    #[test]
    fn helpers_match_the_ts() {
        assert_eq!(format_eta(3725.0), "01:02:05");
        assert_eq!(rolling_rate_mib_s(1_048_576.0, 1000.0, 7.0), 1.0);
        assert_eq!(rolling_rate_mib_s(1_048_576.0, 10.0, 7.0), 7.0);
        assert_eq!(rolling_rate_mib_s(-5.0, 1000.0, 7.0), 0.0);
    }
}
