//! The per-game launch log the legendary launch writes through (`LogWriter` built by `gameLogWriterFromHandOff`,
//! `logger/index.ts` and `targetWriter.ts`).
//!
//! The Rust funnel owns the game's log and hands the manager a hand-off: the typed target, the writer's switch and
//! whether the funnel still owes the file's rotation. The writer built from it keeps the rules the TS facade keeps:
//!
//! - a disabled writer sends nothing, and never rotates;
//! - the first accepted entry carries the rotation (`rotate: true`), claimed before the entry is built, and the
//!   writer remembers it claimed (`rotationClaimed`): the funnel is told, so the file is rotated once between them;
//! - handing the writer to a runner call (`handOff()`) claims the rotation the same way, because the runner's own
//!   first line then carries it;
//! - a target the log writer would refuse sends nothing at all.
//!
//! Every line is the launch's own fixed text (or the user's own launch log, which may name the install folder); a path
//! never goes to `gamelib.log` through here.

use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::paths::LogTarget;
use gamelib_launch::funnel::log::stringify_log_value;
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff};
use gamelib_log::frame::target_of;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use serde_json::{json, Value};

struct State {
    disabled: bool,
    rotate_pending: bool,
    claimed: bool,
}

/// One game's launch log, as the manager's `launch()` writes it. Cloning shares the same writer (a launcher step and
/// the launch write through one rotation).
#[derive(Clone)]
pub struct GameLogWriter {
    sink: Arc<dyn LaunchLogSink>,
    hand_off: LogHandOff,
    /// `None` for a target the log writer would refuse: the writer sends nothing at all.
    resolved: Option<LogTarget>,
    state: Arc<Mutex<State>>,
}

fn locked(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl GameLogWriter {
    /// `gameLogWriterFromHandOff(log)`: the target and the switch are the funnel's, and the rotation is owed exactly
    /// when the hand-off says so.
    pub fn from_hand_off(sink: Arc<dyn LaunchLogSink>, hand_off: &LogHandOff) -> GameLogWriter {
        let resolved = target_of(hand_off.target.clone()).ok();
        GameLogWriter {
            sink,
            hand_off: hand_off.clone(),
            resolved,
            state: Arc::new(Mutex::new(State {
                disabled: hand_off.disabled,
                rotate_pending: hand_off.rotate,
                claimed: false,
            })),
        }
    }

    /// The `LogFrameTarget` wire shape of the writer's target (`{ kind, appName, runner, type }`): what a launcher
    /// step is told the log is.
    pub fn target_value(&self) -> Value {
        let target = &self.hand_off.target;
        json!({
            "kind": target.kind,
            "appName": target.app_name,
            "runner": target.runner,
            "type": target.log_type,
        })
    }

    /// `rotationClaimed`: whether this writer took the rotation (its first entry, or a hand-off to a run).
    pub fn rotation_claimed(&self) -> bool {
        locked(&self.state).claimed
    }

    fn claim_rotate(state: &mut State) -> bool {
        let rotate = std::mem::take(&mut state.rotate_pending);
        if rotate {
            state.claimed = true;
        }
        rotate
    }

    /// `handOff()`: the writer as a runner call takes it. A disabled writer is handed over disabled and never owes the
    /// rotation; an enabled one hands over the rotation it still owed (claiming it, as its first entry would). `None`
    /// for a writer the log writer would refuse.
    pub fn hand_off(&self) -> Option<LogHandOff> {
        self.resolved.as_ref()?;
        let mut state = locked(&self.state);
        let disabled = state.disabled;
        let rotate = if disabled {
            false
        } else {
            Self::claim_rotate(&mut state)
        };
        Some(LogHandOff {
            target: self.hand_off.target.clone(),
            disabled,
            rotate,
        })
    }

    fn write(&self, level: Level, text: &str) {
        let Some(target) = &self.resolved else {
            return;
        };
        let rotate = {
            let mut state = locked(&self.state);
            if state.disabled {
                return;
            }
            Self::claim_rotate(&mut state)
        };
        let (ts, tz) = self.sink.stamp();
        self.sink.submit(vec![TargetBatch {
            target: target.clone(),
            rotate,
            entries: vec![Entry::Line {
                ts,
                tz,
                level,
                prefix: Prefix::General,
                msg: text.to_string(),
            }],
        }]);
    }

    /// `logWriter.logInfo(text)`.
    pub fn info(&self, text: &str) {
        self.write(Level::Info, text);
    }

    /// `logWriter.logError(text)`.
    pub fn error(&self, text: &str) {
        self.write(Level::Error, text);
    }

    /// One entry of a prepare step's log (`writeLaunchLog`): the writer method named by `level`, called with the
    /// entry's first part, which is the only argument the TS passed on.
    pub fn write_entry(&self, level: &str, parts: &[Value]) {
        let level = match level {
            "warning" => Level::Warning,
            "error" => Level::Error,
            "debug" => Level::Debug,
            _ => Level::Info,
        };
        let text = parts
            .first()
            .map_or_else(|| "undefined".to_string(), stringify_log_value);
        self.write(level, &text);
    }
}

#[cfg(test)]
mod tests {
    use gamelib_log::frame::FrameTarget;

    use super::*;

    #[derive(Default)]
    struct Sink {
        batches: Mutex<Vec<TargetBatch>>,
    }

    impl LaunchLogSink for Sink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, batches: Vec<TargetBatch>) {
            self.batches.lock().unwrap().extend(batches);
        }
        fn general(&self, _prefix: Prefix, _level: Level, _msg: &str) {}
    }

    fn hand_off(disabled: bool, rotate: bool) -> LogHandOff {
        LogHandOff {
            target: FrameTarget {
                kind: "game".to_string(),
                app_name: Some("alpha".to_string()),
                runner: Some("legendary".to_string()),
                log_type: Some("launch".to_string()),
            },
            disabled,
            rotate,
        }
    }

    #[test]
    fn the_first_line_claims_the_rotation_and_the_writer_remembers() {
        let sink = Arc::new(Sink::default());
        let writer = GameLogWriter::from_hand_off(sink.clone(), &hand_off(false, true));
        assert!(!writer.rotation_claimed());
        writer.error("one");
        writer.error("two");
        let batches = sink.batches.lock().unwrap();
        assert!(batches[0].rotate && !batches[1].rotate);
        assert!(writer.rotation_claimed());
    }

    #[test]
    fn a_hand_off_with_no_rotation_owed_never_claims() {
        let sink = Arc::new(Sink::default());
        let writer = GameLogWriter::from_hand_off(sink.clone(), &hand_off(false, false));
        writer.info("line");
        assert!(!sink.batches.lock().unwrap()[0].rotate);
        assert!(!writer.rotation_claimed());
    }

    #[test]
    fn a_disabled_writer_sends_nothing_and_never_rotates() {
        let sink = Arc::new(Sink::default());
        let writer = GameLogWriter::from_hand_off(sink.clone(), &hand_off(true, false));
        writer.error("quiet");
        assert!(sink.batches.lock().unwrap().is_empty());
        let handed = writer.hand_off().expect("a resolvable target");
        assert!(handed.disabled && !handed.rotate);
        assert!(!writer.rotation_claimed());
    }

    #[test]
    fn handing_the_writer_to_a_run_claims_the_rotation_it_owed() {
        let sink = Arc::new(Sink::default());
        let writer = GameLogWriter::from_hand_off(sink.clone(), &hand_off(false, true));
        let handed = writer.hand_off().expect("a resolvable target");
        assert!(handed.rotate);
        assert!(writer.rotation_claimed());
        writer.info("after");
        assert!(
            !sink.batches.lock().unwrap()[0].rotate,
            "the run carries the rotation, not a later line"
        );
    }

    #[test]
    fn a_refused_target_sends_nothing_and_is_not_handed_off() {
        let sink = Arc::new(Sink::default());
        let mut refused = hand_off(false, true);
        refused.target.app_name = Some("../escape".to_string());
        let writer = GameLogWriter::from_hand_off(sink.clone(), &refused);
        writer.error("nothing");
        assert!(sink.batches.lock().unwrap().is_empty());
        assert!(writer.hand_off().is_none());
    }
}
