//! The bottle lifecycle's wire ops (Phase 96.1-06, STM-04, D-05): `steambridge_bottle_stop`, the stop family on the
//! wire, and `steambridge_bottle_settle`, the exit settle on the wire.
//!
//! They run behind [`crate::ops::dispatch`], which decodes nothing itself but answers `steambridge:shutting-down` once
//! shutdown has begun and holds the `steambridge` Registrant for the op's duration, so nothing here registers again.
//! The ops read the bottle context ([`super::current`]) and answer `steambridge:not-ready` before the shell's boot
//! installed it; the strict decode and the member rules run first, so a malformed payload is `bad-args` whether or not
//! a context exists.
//!
//! The decode is strict: one object, every member known (`deny_unknown_fields`), every string bounded in UTF-16 code
//! units as zod's `.length` counts them, and a member that does not belong to the mode is `bad-args`. The target
//! bottle is never an argument (T-96.1-16): it is derived from the numeric app id, and a `bottleName` the caller
//! sends is only checked against that derivation. The facts are data (D-06): Rust reads no store.
//!
//! Secret hygiene (T-28-04, T-96.1-18): nothing here logs an argument or an answer, and neither args type derives
//! `Debug` (the facts carry paths).

use serde::Deserialize;
use serde_json::{json, Value};

use super::{current, settle, stop, BottleCtx, BottleFacts};
use crate::ops::{decode, utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};

/// The op: stop the app's own per-game bottle, or end its session with a kill.
pub const BOTTLE_STOP_OP: &str = "steambridge_bottle_stop";

/// The op: schedule or cancel the exit settle of the app's own per-game bottle.
pub const BOTTLE_SETTLE_OP: &str = "steambridge_bottle_settle";

/// The longest bottle name, in UTF-16 code units.
pub const BOTTLE_NAME_MAX: usize = 256;
/// The longest path, in UTF-16 code units.
pub const PATH_MAX: usize = 4096;
/// The most protected bottle names a payload carries.
pub const PROTECTED_NAMES_MAX: usize = 8;
/// The most wine binary hints a payload carries.
pub const HINT_WINE_BINS_MAX: usize = 16;
/// The longest kill bound a caller may name (5 minutes; the engine caps a kill well below it).
pub const TIMEOUT_MAX_MS: u64 = 300_000;
/// The longest settle delay a caller may name (10 minutes; the default is [`settle::SETTLE_DELAY_MS`]).
pub const DELAY_MAX_MS: u64 = 600_000;

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// Which of the stop family `steambridge_bottle_stop` runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StopMode {
    /// [`stop::stop`]: the user's Stop. Answers `{ status, error? }`.
    Stop,
    /// [`stop::kill`]: the deadline kill. Answers `{ killed }`.
    Kill,
    /// [`stop::end_session`]: the end-of-session kill with an optional CrossOver hint. Answers `{ killed }`.
    End,
    /// [`stop::end_session_with`]: the end-of-session kill with an explicit runner. Answers `{ killed }`.
    EndWith,
}

/// `steambridge_bottle_stop`'s one argument object. No `Debug`: the facts carry paths.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleStopArgs {
    app_id: String,
    mode: StopMode,
    /// `end` and `end-with` only: checked against the per-game name derived from `app_id`, never used as a target.
    #[serde(default)]
    bottle_name: Option<String>,
    /// `kill`, `end` and `end-with`: required. `stop` takes none (the engine caps its kill).
    #[serde(default)]
    timeout_ms: Option<u64>,
    /// `end` only: the CrossOver wineserver hint.
    #[serde(default)]
    engine_hint: Option<String>,
    /// `end-with` only: the runner's bin directory.
    #[serde(default)]
    runner_bin_dir: Option<String>,
    facts: BottleFacts,
}

impl BottleStopArgs {
    /// Whether the payload is inside its bounds and carries exactly the members its mode takes.
    pub fn within_bounds(&self) -> bool {
        let text_ok = |s: &String, max: usize| utf16_len(s) <= max;
        if utf16_len(&self.app_id) > ID_MAX
            || !self.bottle_name.iter().all(|s| text_ok(s, BOTTLE_NAME_MAX))
            || !self.engine_hint.iter().all(|s| text_ok(s, PATH_MAX))
            || !self.runner_bin_dir.iter().all(|s| text_ok(s, PATH_MAX))
            || self.timeout_ms.is_some_and(|t| t > TIMEOUT_MAX_MS)
            || !self.facts.within_bounds()
        {
            return false;
        }
        let (bottle_name, timeout, hint, runner) = match self.mode {
            StopMode::Stop => (false, false, false, false),
            StopMode::Kill => (false, true, false, false),
            StopMode::End => (true, true, true, false),
            StopMode::EndWith => (true, true, false, true),
        };
        // A member the mode does not take must be absent; `timeoutMs` must be present exactly when the mode takes it.
        (bottle_name || self.bottle_name.is_none())
            && (hint || self.engine_hint.is_none())
            && (runner || self.runner_bin_dir.is_none())
            && self.timeout_ms.is_some() == timeout
    }
}

/// `steambridge_bottle_stop` over the installed bottle context (`NOT_READY` before the shell's boot).
pub fn stop_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleStopArgs = decode(BOTTLE_STOP_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_STOP_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    stop_op_with(&ctx, &a)
}

/// [`stop_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn stop_op_with(ctx: &BottleCtx, a: &BottleStopArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    let timeout = a.timeout_ms;
    let killed = |killed: bool| Ok(json!({ "killed": killed }));
    match (a.mode, timeout) {
        (StopMode::Stop, _) => Ok(stop::stop(ctx, &a.app_id, &a.facts).to_json()),
        (StopMode::Kill, Some(t)) => killed(stop::kill(ctx, &a.app_id, &a.facts, t)),
        (StopMode::End, Some(t)) => killed(stop::end_session(
            ctx,
            &a.app_id,
            a.bottle_name.as_deref(),
            &a.facts,
            t,
            a.engine_hint.as_deref(),
        )),
        (StopMode::EndWith, Some(t)) => killed(stop::end_session_with(
            ctx,
            &a.app_id,
            a.bottle_name.as_deref(),
            &a.facts,
            a.runner_bin_dir.as_deref(),
            t,
        )),
        // `within_bounds` requires a bound for every mode but Stop; reaching here is a payload that skipped it.
        _ => Err(bad_args(BOTTLE_STOP_OP)),
    }
}

/// Which half of the exit settle `steambridge_bottle_settle` runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SettleAction {
    /// [`settle::schedule`]: arm the exit settle. Answers `{ scheduled }`.
    Schedule,
    /// [`settle::cancel`]: drop a pending settle and wait for a running reap. Answers `{ cancelled }`.
    Cancel,
}

/// `steambridge_bottle_settle`'s one argument object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleSettleArgs {
    action: SettleAction,
    app_id: String,
    /// `schedule` only, and required there: [`settle::schedule`] accepts exactly the app's own per-game name.
    #[serde(default)]
    bottle_name: Option<String>,
    /// `schedule` only: the delay in milliseconds (default [`settle::SETTLE_DELAY_MS`]).
    #[serde(default)]
    delay_ms: Option<u64>,
}

impl BottleSettleArgs {
    /// Whether the payload is inside its bounds and carries exactly the members its action takes.
    pub fn within_bounds(&self) -> bool {
        if utf16_len(&self.app_id) > ID_MAX
            || self
                .bottle_name
                .as_ref()
                .is_some_and(|n| utf16_len(n) > BOTTLE_NAME_MAX)
            || self.delay_ms.is_some_and(|d| d > DELAY_MAX_MS)
        {
            return false;
        }
        match self.action {
            SettleAction::Schedule => self.bottle_name.is_some(),
            SettleAction::Cancel => self.bottle_name.is_none() && self.delay_ms.is_none(),
        }
    }
}

/// `steambridge_bottle_settle` over the installed bottle context (`NOT_READY` before the shell's boot).
///
/// A cancel blocks up to [`settle::SETTLE_CANCEL_WAIT_MS`] for a reap already running; the op runs on the shell's
/// rustInvoke worker thread, a blocking context. The wait ends when that reap's guard drops, the same instant its own
/// Registrant does, so it holds a quit no longer than the reap already does, and the exit drain is bounded on its own.
pub fn settle_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleSettleArgs = decode(BOTTLE_SETTLE_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_SETTLE_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    settle_op_with(&ctx, &a)
}

/// [`settle_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn settle_op_with(ctx: &BottleCtx, a: &BottleSettleArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    match (a.action, a.bottle_name.as_deref()) {
        (SettleAction::Schedule, Some(name)) => Ok(json!({
            "scheduled": settle::schedule(ctx, &a.app_id, name, a.delay_ms)
        })),
        (SettleAction::Cancel, _) => Ok(json!({ "cancelled": settle::cancel(ctx, &a.app_id) })),
        // `within_bounds` requires the name for a schedule; reaching here is a payload that skipped it.
        _ => Err(bad_args(BOTTLE_SETTLE_OP)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::bridge_facts::bottle_dir;

    use super::*;
    use crate::ports::BridgeEngine;

    /// Records every `(op, args)`; answers a CrossOver bin dir, a successful kill and an empty reap.
    struct Rec(Mutex<Vec<(String, Value)>>);

    impl Rec {
        fn ops(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|(o, _)| o.clone())
                .collect()
        }
    }

    impl BridgeEngine for Rec {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                _ => Ok(json!(null)),
            }
        }
    }

    const OWN: &str = "GameLibSteamBridge-206060";

    fn setup(bottles: &[&str]) -> (tempfile::TempDir, BottleCtx, Arc<Rec>) {
        let dir = tempfile::tempdir().unwrap();
        for b in bottles {
            std::fs::create_dir_all(bottle_dir(dir.path(), b)).unwrap();
        }
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let ctx = BottleCtx::new(rec.clone(), PathBuf::from(dir.path()), Shutdown::new());
        (dir, ctx, rec)
    }

    fn facts() -> Value {
        json!({
            "protectedNames": [],
            "drmRunnerBinDir": null,
            "registeredWineserverBin": null,
            "hintWineBins": []
        })
    }

    /// Runs the op over `ctx` exactly as the entry does: the strict decode, the bounds, then the context's run.
    fn run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleStopArgs = decode(BOTTLE_STOP_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_STOP_OP));
        }
        stop_op_with(ctx, &a)
    }

    #[test]
    fn stop_of_an_absent_bottle_answers_absent_and_makes_no_engine_call() {
        let (_h, ctx, rec) = setup(&["GameLibSteamBridge-1"]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "absent" }))
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn stop_of_an_existing_bottle_kills_once_and_reaps_once() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "stopped" }))
        );
        let ops = rec.ops();
        assert_eq!(
            ops.iter()
                .filter(|o| *o == "engine_bottle_kill_wineserver")
                .count(),
            1
        );
        assert_eq!(
            ops.iter()
                .filter(|o| *o == "engine_bottle_reap_survivors")
                .count(),
            1
        );
    }

    #[test]
    fn a_non_numeric_app_id_is_refused_with_the_guards_text_and_touches_nothing() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "abc", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "refused", "error": "Invalid appId: \"abc\"" }))
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn the_other_modes_answer_killed() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": 15000, "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "bottleName": OWN,
                    "timeoutMs": 10000, "engineHint": "/hint/bin/wineserver", "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end-with", "bottleName": OWN,
                    "timeoutMs": 10000, "runnerBinDir": "/runner/bin", "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        // A name that is not this app's own answers false with no engine call (end and end-with).
        let before = rec.ops().len();
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "bottleName": "GameLibSteamBridge-1",
                    "timeoutMs": 10000, "facts": facts() })
            ),
            Ok(json!({ "killed": false }))
        );
        assert_eq!(rec.ops().len(), before);
    }

    #[test]
    fn a_payload_that_does_not_fit_its_mode_or_its_bounds_is_bad_args() {
        let (_h, ctx, rec) = setup(&[OWN]);
        let bad = Err(bad_args(BOTTLE_STOP_OP));
        let nine = vec!["GameLibSteam"; 9];
        let long = "a".repeat(PATH_MAX + 1);
        let with_facts = |f: Value, extra: Value| {
            let mut v = json!({ "appId": "206060", "mode": "stop", "facts": f });
            for (k, val) in extra.as_object().unwrap() {
                v[k] = val.clone();
            }
            run(&ctx, v)
        };
        // kill without a bound, stop with an engine hint, an unknown member.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            with_facts(facts(), json!({ "engineHint": "/x/wineserver" })),
            bad
        );
        assert_eq!(with_facts(facts(), json!({ "timeoutMs": 1000 })), bad);
        assert_eq!(with_facts(facts(), json!({ "extra": true })), bad);
        // 9 protected names, a 4097-unit path, an over-long hint list.
        let mut f = facts();
        f["protectedNames"] = json!(nine);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["drmRunnerBinDir"] = json!(long);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["hintWineBins"] = json!(vec!["/x"; HINT_WINE_BINS_MAX + 1]);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["surprise"] = json!(1);
        assert_eq!(with_facts(f, json!({})), bad);
        // A member that belongs to a different end mode.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "timeoutMs": 1, "runnerBinDir": "/r",
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end-with", "timeoutMs": 1, "engineHint": "/h",
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "bottleName": OWN, "timeoutMs": 1,
                    "facts": facts() })
            ),
            bad
        );
        // The bound's ceiling, a wrong mode word, a missing facts, a negative bound.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": TIMEOUT_MAX_MS + 1,
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "delete", "facts": facts() })
            ),
            bad
        );
        assert_eq!(run(&ctx, json!({ "appId": "206060", "mode": "stop" })), bad);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": -1, "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "9".repeat(ID_MAX + 1), "mode": "stop", "facts": facts() })
            ),
            bad
        );
        assert!(rec.ops().is_empty(), "a refused payload touches nothing");
    }

    #[test]
    fn the_op_is_not_ready_before_the_boot_and_refuses_once_shutdown_began() {
        let _turn = super::super::slot_turn();
        super::super::reset_for_test();
        let valid = json!({ "appId": "206060", "mode": "stop", "facts": facts() });
        assert_eq!(
            stop_op(std::slice::from_ref(&valid)),
            Err(NOT_READY.to_string()),
            "no context installed"
        );
        // The strict decode runs before the context is looked up.
        assert_eq!(
            stop_op(&[json!({ "appId": "206060" })]),
            Err(bad_args(BOTTLE_STOP_OP))
        );
        assert_eq!(stop_op(&[]), Err(bad_args(BOTTLE_STOP_OP)));

        let (_h, ctx, rec) = setup(&[OWN]);
        super::super::install_for_test(Arc::new(ctx.clone()));
        assert_eq!(
            stop_op(std::slice::from_ref(&valid)),
            Ok(json!({ "status": "stopped" })),
            "the installed context answers"
        );
        ctx.shutdown.token().cancel();
        let calls = rec.ops().len();
        assert_eq!(
            run(&ctx, valid),
            Err(SHUTTING_DOWN.to_string()),
            "a cancelled shutdown refuses"
        );
        assert_eq!(rec.ops().len(), calls, "and does nothing");
        super::super::reset_for_test();
    }

    /// A timer that never fires: a settle stays pending until it is cancelled or replaced.
    struct NeverTimer;

    struct NeverHandle;

    impl settle::TimerHandle for NeverHandle {
        fn cancel(&self) {}
    }

    impl settle::SettleTimer for NeverTimer {
        fn after(
            &self,
            _delay_ms: u64,
            _fire: Box<dyn FnOnce() + Send>,
        ) -> Box<dyn settle::TimerHandle> {
            Box::new(NeverHandle)
        }
    }

    fn settle_run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleSettleArgs = decode(BOTTLE_SETTLE_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_SETTLE_OP));
        }
        settle_op_with(ctx, &a)
    }

    #[test]
    fn settle_schedules_only_the_apps_own_bottle_and_cancel_answers() {
        let (_h, ctx, rec) = setup(&[]);
        let ctx = ctx.with_settle_timer(Arc::new(NeverTimer));
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060", "bottleName": OWN })
            ),
            Ok(json!({ "scheduled": true }))
        );
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060",
                    "bottleName": "GameLibSteamBridge-1284190", "delayMs": 6000 })
            ),
            Ok(json!({ "scheduled": false })),
            "another app's bottle is never scheduled"
        );
        assert_eq!(
            settle_run(&ctx, json!({ "action": "cancel", "appId": "206060" })),
            Ok(json!({ "cancelled": true }))
        );
        // Nothing pending or running is nothing left running: still true, and nothing is touched.
        assert_eq!(
            settle_run(&ctx, json!({ "action": "cancel", "appId": "206060" })),
            Ok(json!({ "cancelled": true }))
        );
        assert!(rec.ops().is_empty(), "no reap ran");
    }

    #[test]
    fn a_settle_payload_that_does_not_fit_its_action_or_its_bounds_is_bad_args() {
        let (_h, ctx, _rec) = setup(&[]);
        let bad = Err(bad_args(BOTTLE_SETTLE_OP));
        for payload in [
            // cancel takes neither member
            json!({ "action": "cancel", "appId": "206060", "bottleName": OWN }),
            json!({ "action": "cancel", "appId": "206060", "delayMs": 1000 }),
            // schedule needs the name, and the delay is bounded
            json!({ "action": "schedule", "appId": "206060" }),
            json!({ "action": "schedule", "appId": "206060", "bottleName": OWN,
                "delayMs": DELAY_MAX_MS + 1 }),
            json!({ "action": "schedule", "appId": "206060", "bottleName": OWN, "delayMs": -1 }),
            // a wrong action word, an unknown member, a missing id, over-long text
            json!({ "action": "fire", "appId": "206060" }),
            json!({ "action": "cancel", "appId": "206060", "extra": 1 }),
            json!({ "action": "cancel" }),
            json!({ "action": "cancel", "appId": "9".repeat(ID_MAX + 1) }),
            json!({ "action": "schedule", "appId": "206060",
                "bottleName": "n".repeat(BOTTLE_NAME_MAX + 1) }),
        ] {
            assert_eq!(settle_run(&ctx, payload.clone()), bad, "{payload}");
        }
        // The ceiling itself is accepted.
        let (_h, ctx, _rec) = setup(&[]);
        let ctx = ctx.with_settle_timer(Arc::new(NeverTimer));
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060", "bottleName": OWN,
                    "delayMs": DELAY_MAX_MS })
            ),
            Ok(json!({ "scheduled": true }))
        );
    }

    #[test]
    fn the_settle_op_is_not_ready_before_the_boot_and_refuses_once_shutdown_began() {
        let _turn = super::super::slot_turn();
        super::super::reset_for_test();
        let valid = json!({ "action": "cancel", "appId": "206060" });
        assert_eq!(
            settle_op(std::slice::from_ref(&valid)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            settle_op(&[json!({ "action": "cancel" })]),
            Err(bad_args(BOTTLE_SETTLE_OP))
        );
        let (_h, ctx, _rec) = setup(&[]);
        super::super::install_for_test(Arc::new(ctx.clone()));
        assert_eq!(
            settle_op(std::slice::from_ref(&valid)),
            Ok(json!({ "cancelled": true }))
        );
        ctx.shutdown.token().cancel();
        assert_eq!(settle_run(&ctx, valid), Err(SHUTTING_DOWN.to_string()));
        super::super::reset_for_test();
    }
}
