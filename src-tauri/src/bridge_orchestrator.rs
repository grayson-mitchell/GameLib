//! The bridge orchestrator's place in the shell (Phase 98.3): the Steam Stop as one function ([`steam_stop`]).
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and a log line holds fixed words only.

/// The steps of a Steam Stop, in the order of the TypeScript `stop` (`steamRouter.ts`).
pub(crate) trait StopSteps {
    /// Rust's before-bridge phase. `true` when it stopped something.
    fn before_bridge(&self) -> bool;
    /// The bridge session's own Stop. `true` when it ended a session, `Err` when it could not answer.
    fn session_stop(&self) -> Result<bool, String>;
    /// Rust's after-bridge phase.
    fn after_bridge(&self);
}

/// Each step that stopped something ends the cascade.
pub(crate) fn stop_cascade(_steps: &dyn StopSteps) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers each step as scripted and records the order of the calls.
    struct Recorded {
        before: bool,
        session: Result<bool, String>,
        calls: Mutex<Vec<&'static str>>,
    }

    impl Recorded {
        fn call(&self, step: &'static str) {
            self.calls.lock().unwrap().push(step);
        }
    }

    impl StopSteps for Recorded {
        fn before_bridge(&self) -> bool {
            self.call("before-bridge");
            self.before
        }
        fn session_stop(&self) -> Result<bool, String> {
            self.call("session-stop");
            self.session.clone()
        }
        fn after_bridge(&self) {
            self.call("after-bridge");
        }
    }

    fn cascade(before: bool, session: Result<bool, String>) -> Vec<&'static str> {
        let steps = Recorded {
            before,
            session,
            calls: Mutex::default(),
        };
        stop_cascade(&steps);
        steps.calls.into_inner().unwrap()
    }

    #[test]
    fn a_before_bridge_stop_ends_the_cascade() {
        assert_eq!(cascade(true, Ok(true)), ["before-bridge"]);
    }

    #[test]
    fn a_stopped_bridge_session_ends_the_cascade() {
        assert_eq!(cascade(false, Ok(true)), ["before-bridge", "session-stop"]);
    }

    #[test]
    fn the_after_bridge_phase_runs_when_nothing_stopped() {
        assert_eq!(
            cascade(false, Ok(false)),
            ["before-bridge", "session-stop", "after-bridge"]
        );
    }

    /// `parseSessionStopReply`: a rejection reads as not stopped, so the cascade goes on.
    #[test]
    fn a_session_stop_that_could_not_answer_stopped_nothing() {
        assert_eq!(
            cascade(false, Err("steambridge:not-ready".to_string())),
            ["before-bridge", "session-stop", "after-bridge"]
        );
    }
}
