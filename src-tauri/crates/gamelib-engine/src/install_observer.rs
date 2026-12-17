//! The in-process tap on a running install or update (Phase 93, D-05..D-07): every progress update a runner crate
//! sends and every wait on the user a setup step begins or ends, for the download queue's stall watchdog.
//!
//! The runner crates call [`progress`] and [`awaiting_user`] beside the sidecar frames they already send, and outside
//! any `if let Some(ui)`: `EngineUi::send_to_sidecar` drops a frame when the engine has no UI, so a tap built on frame
//! delivery would go blind. The observer is process-wide and set once by the shell; until it is set both calls do
//! nothing.

use serde_json::Value;
use std::sync::{Arc, OnceLock};

/// What the runner crates tell the process's one observer.
///
/// Both methods are called inline, from a runner's output loop or from a guard's `drop`, so an implementation must
/// not block, wait or panic: it hands the event to a channel and returns (T-93-06).
pub trait InstallObserver: Send + Sync {
    /// One progress update of `app_name`. `payload` is the `GameStatus` object the renderer's `progressUpdate`
    /// message and the runner's sidecar frame carry. An update is not an advance: a runner may repeat its figures.
    fn progress(&self, app_name: &str, payload: &Value);

    /// A wait on the user (a permission prompt, a setup question) for `app_name` began (`true`) or ended (`false`).
    /// Calls are passed on as they come: an end with no begin arrives as a plain `false`.
    fn awaiting_user(&self, app_name: &str, awaiting: bool);
}

type Slot = OnceLock<Arc<dyn InstallObserver>>;

static OBSERVER: Slot = OnceLock::new();

/// Installs the process's observer. The first one wins: `false` when one is already set.
pub fn set(observer: Arc<dyn InstallObserver>) -> bool {
    set_in(&OBSERVER, observer)
}

/// Hands a progress update of `app_name` to the observer, if one is set.
pub fn progress(app_name: &str, payload: &Value) {
    progress_in(&OBSERVER, app_name, payload);
}

/// Hands the begin (`true`) or end (`false`) of a wait on the user for `app_name` to the observer, if one is set.
pub fn awaiting_user(app_name: &str, awaiting: bool) {
    awaiting_user_in(&OBSERVER, app_name, awaiting);
}

// The logic over a slot, so the unset case is tested on a slot of its own: the process's one is shared by every test.

fn set_in(slot: &Slot, observer: Arc<dyn InstallObserver>) -> bool {
    slot.set(observer).is_ok()
}

fn progress_in(slot: &Slot, app_name: &str, payload: &Value) {
    if let Some(observer) = slot.get() {
        observer.progress(app_name, payload);
    }
}

fn awaiting_user_in(slot: &Slot, app_name: &str, awaiting: bool) {
    if let Some(observer) = slot.get() {
        observer.awaiting_user(app_name, awaiting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder {
        seen: Mutex<Vec<(String, Value)>>,
    }

    impl Recorder {
        fn seen(&self) -> Vec<(String, Value)> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl InstallObserver for Recorder {
        fn progress(&self, app_name: &str, payload: &Value) {
            let mut seen = self.seen.lock().unwrap();
            seen.push((app_name.to_string(), payload.clone()));
        }

        fn awaiting_user(&self, app_name: &str, awaiting: bool) {
            let mut seen = self.seen.lock().unwrap();
            seen.push((app_name.to_string(), Value::Bool(awaiting)));
        }
    }

    #[test]
    fn with_no_observer_set_both_calls_do_nothing() {
        let slot = Slot::new();
        progress_in(&slot, "unset", &json!({"progress": {"percent": 1}}));
        awaiting_user_in(&slot, "unset", true);
        awaiting_user_in(&slot, "unset", false);
        assert!(slot.get().is_none());
    }

    #[test]
    fn a_set_observer_receives_each_call_as_it_was_made() {
        let slot = Slot::new();
        let recorder = Arc::new(Recorder::default());
        assert!(set_in(&slot, recorder.clone()));
        let payload = json!({"appName": "a", "progress": {"percent": 12.5}});
        progress_in(&slot, "a", &payload);
        awaiting_user_in(&slot, "a", true);
        awaiting_user_in(&slot, "a", false);
        assert_eq!(
            recorder.seen(),
            vec![
                ("a".to_string(), payload),
                ("a".to_string(), json!(true)),
                ("a".to_string(), json!(false)),
            ]
        );
    }

    #[test]
    fn an_end_with_no_begin_arrives_as_a_plain_false() {
        let slot = Slot::new();
        let recorder = Arc::new(Recorder::default());
        assert!(set_in(&slot, recorder.clone()));
        awaiting_user_in(&slot, "b", false);
        assert_eq!(recorder.seen(), vec![("b".to_string(), json!(false))]);
    }

    #[test]
    fn the_first_observer_wins() {
        let slot = Slot::new();
        let first = Arc::new(Recorder::default());
        let second = Arc::new(Recorder::default());
        assert!(set_in(&slot, first.clone()));
        assert!(!set_in(&slot, second.clone()));
        awaiting_user_in(&slot, "c", true);
        assert_eq!(first.seen().len(), 1);
        assert!(second.seen().is_empty());
    }

    #[test]
    fn the_process_wide_calls_return() {
        // No test of this binary sets the process's observer.
        progress("process", &json!({}));
        awaiting_user("process", true);
    }
}
