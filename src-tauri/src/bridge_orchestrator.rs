//! The bridge orchestrator's place in the shell (Phase 98.3): the Steam Stop as one function ([`steam_stop`]).
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and a log line holds fixed words only.

use std::panic::{catch_unwind, AssertUnwindSafe};

use gamelib_steambridge::session::stop::stop_session;
use gamelib_steamlaunch::ctx::Installed;
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::stop::{stop_native, PhaseResult, StopPhase};

use crate::steamlaunch_dispatch::run_in_process;

/// The op name a Stop is tracked under, so a sidecar EOF and the exit reach it.
const STOP_OP: &str = "downloads-steam-stop";

/// The steps of a Steam Stop, in the order of the TypeScript `stop` (`steamRouter.ts`).
pub(crate) trait StopSteps {
    /// Rust's before-bridge phase. `true` when it stopped something.
    fn before_bridge(&self) -> bool;
    /// The bridge session's own Stop. `true` when it ended a session, `Err` when it could not answer.
    fn session_stop(&self) -> Result<bool, String>;
    /// Rust's after-bridge phase.
    fn after_bridge(&self);
}

/// Each step that stopped something ends the cascade. A session Stop that could not answer stopped nothing, as
/// `parseSessionStopReply` read a rejection.
pub(crate) fn stop_cascade(steps: &dyn StopSteps) {
    if steps.before_bridge() {
        return;
    }
    match steps.session_stop() {
        Ok(true) => return,
        Ok(false) => {}
        Err(word) => shell_eprintln!("[shell] steambridge session stop: rejected ({word})"),
    }
    steps.after_bridge();
}

/// [`StopSteps`] over the installed launch path and session context, for one app, on the Stop's plain thread.
struct ProdStopSteps<'a> {
    ctx: &'a LaunchCtx,
    installed: &'a Installed,
    app_id: &'a str,
}

impl ProdStopSteps<'_> {
    fn native(&self, phase: StopPhase) -> PhaseResult {
        stop_native(
            self.ctx,
            &self.installed.hosts.stop,
            &self.installed.hosts.direct.notice_seq,
            self.app_id,
            phase,
        )
    }
}

impl StopSteps for ProdStopSteps<'_> {
    fn before_bridge(&self) -> bool {
        !matches!(self.native(StopPhase::BeforeBridge), PhaseResult::Continue)
    }

    fn session_stop(&self) -> Result<bool, String> {
        let session = gamelib_steambridge::session::current()
            .ok_or_else(|| gamelib_steambridge::ops::NOT_READY.to_string())?;
        // Legal here: a Stop runs on a plain thread, which carries no runtime of its own.
        catch_unwind(AssertUnwindSafe(|| {
            tauri::async_runtime::block_on(stop_session(&session, self.app_id)).stopped
        }))
        .map_err(|_| "steambridge_session_stop:panic".to_string())
    }

    fn after_bridge(&self) {
        self.native(StopPhase::AfterBridge);
    }
}

/// The whole Stop of a Steam game, in the TypeScript order: Rust's before-bridge phase, the bridge session's Stop,
/// then Rust's after-bridge phase. Only the two phases and the session Stop signal a process.
///
/// Blocks a plain thread of its own for as long as the steps take; the app id is checked once, before any of them.
pub(crate) async fn steam_stop(app_id: String) -> Result<(), String> {
    run_in_process(STOP_OP, app_id, |ctx, installed, app_id| {
        stop_cascade(&ProdStopSteps {
            ctx,
            installed,
            app_id,
        });
    })
    .await
}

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
