//! The `legendary.log` and `nile.log` runner logs (quick 261229-c3i): [`RunnerLogSink`] wraps a run's output sink and
//! writes each run's command line, the per-game log's name when the run has one, and how the run ended.
//!
//! **No output of a CLI is written.** Every legendary and nile command that prints more than its version signs in first,
//! and so can print a request error with the account id in its URL (or a reply with tokens, the display name or an
//! e-mail address), or prints local paths. With no output there is no line shape to get wrong. The lines arrive through
//! [`OutputSink::log_line`] in `gamelib.log`'s form, with its redactions and reductions.
//!
//! GOG does not go through this: comet runs under GOG's name and has a sink of its own, and `gog.log` holds the games
//! list. The sink spawns nothing and holds no task, timer or buffer; it hands batches to the log writer's channel, so it
//! takes no `Shutdown` registrant. The boot owns the rotation ([`claim_rotation`]), so every line here is
//! `rotate: false`.

use std::sync::{Arc, Mutex};

use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_core::process::Pipe;
use gamelib_engine::config::global_settings_merged;
use gamelib_engine::jsutil::js_truthy;
use gamelib_log::frame::target_of;
use gamelib_log::sanitize::escape_line_breaks;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};

use super::call_runner::RunnerCallArgs;
use super::lock;
use super::stream::{LaunchLogSink, LogHandOff, OutputSink};
use crate::ctx::LaunchCtx;

/// Whether the stored global `disableLogs` is set.
fn logs_disabled(launch: &LaunchCtx) -> bool {
    global_settings_merged(&launch.engine, &launch.engine.settings_facts)
        .get("disableLogs")
        .is_some_and(js_truthy)
}

/// The line that names a call's enabled game log, built from the resolved target and never from the raw hand-off (a
/// refused name never reaches it). `None` for a disabled hand-off and for any other target.
fn output_line(hand_off: &LogHandOff) -> Option<String> {
    if hand_off.disabled {
        return None;
    }
    match target_of(hand_off.target.clone()).ok()? {
        LogTarget::Game {
            app_name,
            runner,
            kind,
        } => Some(format!(
            "Output: games/{app_name}_{}/{}.log",
            runner.as_str(),
            kind.as_str()
        )),
        _ => None,
    }
}

/// An [`OutputSink`] that keeps one run's lines in its runner's log and passes everything on unchanged.
pub struct RunnerLogSink {
    log: Arc<dyn LaunchLogSink>,
    runner: LogRunner,
    /// The `Output:` lines, owed after the run's first line.
    owed: Mutex<Vec<String>>,
    inner: Arc<dyn OutputSink>,
}

impl OutputSink for RunnerLogSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        self.inner.chunk(pipe, text);
    }

    fn spawned(&self, pid: u32) {
        self.inner.spawned(pid);
    }

    fn helper_spawned(&self, pid: u32) {
        self.inner.helper_spawned(pid);
    }

    fn log_line(&self, level: Level, line: &str) {
        self.inner.log_line(level, line);
        let (ts, tz) = self.log.stamp();
        let entries = std::iter::once((level, line.to_string()))
            .chain(
                std::mem::take(&mut *lock(&self.owed))
                    .into_iter()
                    .map(|owed| (Level::Info, owed)),
            )
            .map(|(level, msg)| Entry::Line {
                ts,
                tz,
                level,
                prefix: Prefix::General,
                msg: escape_line_breaks(&msg),
            })
            .collect();
        self.log.submit(vec![TargetBatch {
            target: LogTarget::Runner(self.runner),
            rotate: false,
            entries,
        }]);
    }
}

/// The sink for the run `args` describes, a [`RunnerLogSink`] around `inner`; `inner` itself when logs are disabled.
pub fn over(
    launch: &Arc<LaunchCtx>,
    args: &RunnerCallArgs,
    inner: Arc<dyn OutputSink>,
) -> Arc<dyn OutputSink> {
    let Some(runner) = LogRunner::from_str(args.runner.name.as_str()) else {
        return inner;
    };
    if logs_disabled(launch) {
        return inner;
    }
    Arc::new(RunnerLogSink {
        log: Arc::clone(&launch.log_sink),
        runner,
        owed: Mutex::new(args.log_targets.iter().filter_map(output_line).collect()),
        inner,
    })
}

/// The boot's claim on a runner log's rotation: the previous session's `<runner>.log` moves to `.old` once per boot,
/// before the boot's first run writes to it. An entry-less batch (the log writer rotates on it and creates no file), and
/// nothing with logs disabled, so a disabled log keeps its last file.
pub fn claim_rotation(launch: &LaunchCtx, runner: LogRunner) {
    if logs_disabled(launch) {
        return;
    }
    launch.log_sink.submit(vec![TargetBatch {
        target: LogTarget::Runner(runner),
        rotate: true,
        entries: Vec::new(),
    }]);
}
