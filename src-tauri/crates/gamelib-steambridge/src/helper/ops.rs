//! The helper's wire ops (96-13): the quit dialog's bridged-session question, `steambridge_helper_hosting`, and
//! the per-appId stop, `steambridge_helper_stop`.
//!
//! Both ops read the helper context's one registry ([`super::current`]), so they answer `steambridge:not-ready`
//! before the shell's boot installed it. They run behind [`crate::ops::dispatch`], which holds the `steambridge`
//! registrant and answers `steambridge:shutting-down` once shutdown began, so nothing here registers again.
//! Nothing here logs an argument or a path (T-28-04).

use serde::Deserialize;
use serde_json::{json, Value};

use super::other_session::{launch_guard, LaunchGuard, OtherSessionVerdict};
use super::ports::HelperCtx;
use super::ready::{ensure_for_launch, EnsureAnswer, ReadyError};
use crate::ops::{decode, utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};

/// The op: whether any helper is registered.
pub const HELPER_HOSTING_OP: &str = "steambridge_helper_hosting";

/// The op: stop one appId's helper.
pub const HELPER_STOP_OP: &str = "steambridge_helper_stop";

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// `steambridge_helper_hosting`: answers `{ hosting }`, `true` while any helper is registered (the TypeScript
/// `hasLive()`, the quit dialog's `isBridgeHosting`, SC3, D-07). It takes no argument: any argument at all answers
/// `steambridge_helper_hosting:bad-args`. Before the helper context is installed it answers `steambridge:not-ready`.
pub fn hosting_op(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(bad_args(HELPER_HOSTING_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(json!({ "hosting": ctx.registry.has_live() }))
}

/// The fixed word an ensure call's [`ReadyError`] is answered with (96-07 carry-forward): `ShuttingDown` is the
/// op's own `steambridge:shutting-down`; a [`ReadyError::Spawn`] is the spawn's fixed word (`helper:helper-missing`,
/// `helper:spawn-failed` and the rest), where the TypeScript call rejected. Neither carries a path or a message
/// (T-28-04). The ensure op of 96-15 answers an `Err` with this word.
pub fn ready_error_word(error: ReadyError) -> &'static str {
    match error {
        ReadyError::ShuttingDown => SHUTTING_DOWN,
        ReadyError::Spawn(spawn) => spawn.word(),
    }
}

/// One ensure call over `guard`, the readiness machine wired to the other-session guard (96-07 and 96-10
/// carry-forward). `guard` is the call's own (see [`ensure_guarded`]). The guard is asked before every real-AppID
/// spawn: a `Playing` verdict answers `true`, so the call ends as `other-session-playing` with nothing spawned.
/// A `shutting-down` verdict (shutdown began during the guard's 2,000 ms sign-in settle) also stops the call
/// before any spawn and is answered as [`ReadyError::ShuttingDown`], never as a launch and never as a playing
/// session. Any other no-answer verdict launches as before.
pub fn ensure_with_guard(
    ctx: &HelperCtx,
    app_id: &str,
    offline: bool,
    mut guard: LaunchGuard,
) -> Result<EnsureAnswer, ReadyError> {
    let mut shutting_down = false;
    let mut ask = || match guard.check(ctx) {
        OtherSessionVerdict::Playing { .. } => true,
        OtherSessionVerdict::Unknown(reason) if reason == "shutting-down" => {
            shutting_down = true;
            true
        }
        _ => false,
    };
    let answer = ensure_for_launch(ctx, app_id, offline, Some(&mut ask));
    if shutting_down {
        return Err(ReadyError::ShuttingDown);
    }
    answer
}

/// One ensure call with a fresh [`launch_guard`], built per call and never kept (96-10 carry-forward: the guard's
/// sign-in settle is per launch).
pub fn ensure_guarded(
    ctx: &HelperCtx,
    app_id: &str,
    offline: bool,
) -> Result<EnsureAnswer, ReadyError> {
    ensure_with_guard(ctx, app_id, offline, launch_guard(app_id))
}

/// `steambridge_helper_stop`'s one argument object (T-96-28: strict, bounded in UTF-16 code units like zod's
/// `.length`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HelperStopArgs {
    app_id: String,
}

/// `steambridge_helper_stop`: stops only `appId`'s helper and answers `{ stopped }`, `false` for an appId with no
/// helper (the TypeScript `stop` was a safe no-op there). A payload that is not one object holding a string
/// `appId` of at most [`ID_MAX`] code units answers `steambridge_helper_stop:bad-args`. Before the helper context
/// is installed it answers `steambridge:not-ready`.
pub fn stop_op(args: &[Value]) -> Result<Value, String> {
    let a: HelperStopArgs = decode(HELPER_STOP_OP, args)?;
    if utf16_len(&a.app_id) > ID_MAX {
        return Err(bad_args(HELPER_STOP_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(json!({ "stopped": ctx.registry.stop(&a.app_id) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::registry::Entry;
    use crate::helper::secret::new_secret;
    use crate::helper::test_ports::{helper_ctx, ScriptedSpawner};
    use crate::helper::{install_for_test, reset_for_test, SLOT_TURN};
    use std::path::Path;
    use std::sync::Arc;

    fn entry(app_id: &str) -> Arc<Entry> {
        Arc::new(Entry::new(app_id, false, new_secret().unwrap()))
    }

    #[test]
    fn hosting_before_the_boot_answers_not_ready() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert_eq!(hosting_op(&[]), Err(NOT_READY.to_string()));
    }

    #[test]
    fn any_argument_at_all_is_bad_args_even_before_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_helper_hosting:bad-args".to_string());
        assert_eq!(hosting_op(&[json!({})]), bad);
        assert_eq!(hosting_op(&[Value::Null]), bad);
        assert_eq!(hosting_op(&[json!(1), json!(2)]), bad);
    }

    #[test]
    fn hosting_follows_the_registry() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        ctx.registry.insert_if_absent("206060", || entry("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
        assert!(ctx.registry.stop("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        reset_for_test();
    }

    #[test]
    fn stop_ends_only_the_named_app_ids_helper() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        let (target, _) = ctx.registry.insert_if_absent("206060", || entry("206060"));
        let (other, _) = ctx.registry.insert_if_absent("70", || entry("70"));
        assert_eq!(
            stop_op(&[json!({ "appId": "206060" })]),
            Ok(json!({ "stopped": true }))
        );
        assert!(target.stop.is_cancelled());
        assert!(!other.stop.is_cancelled(), "the other helper is untouched");
        assert!(ctx.registry.get("70").is_some());
        assert_eq!(
            stop_op(&[json!({ "appId": "206060" })]),
            Ok(json!({ "stopped": false })),
            "a second stop is a safe no-op"
        );
        assert_eq!(
            stop_op(&[json!({ "appId": "999" })]),
            Ok(json!({ "stopped": false }))
        );
        reset_for_test();
    }

    #[test]
    fn stop_refuses_a_malformed_payload_and_waits_for_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_helper_stop:bad-args".to_string());
        let long = "9".repeat(ID_MAX + 1);
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!({})],
            vec![json!({ "appId": 7 })],
            vec![json!({ "appId": "1", "extra": true })],
            vec![json!({ "appId": long })],
            vec![json!({ "appId": "1" }), json!({ "appId": "2" })],
        ];
        for args in cases {
            assert_eq!(stop_op(&args), bad, "{args:?}");
        }
        assert_eq!(
            stop_op(&[json!({ "appId": "1" })]),
            Err(NOT_READY.to_string())
        );
    }

    use crate::helper::ports::HelperClock;
    use crate::helper::spawn::SpawnError;
    use crate::helper::test_ports::{
        helper_ctx_with, RecordingFrontend, RecordingOpener, VirtualClock,
    };
    use gamelib_steaminstall::ports::{HelperOutput, HelperRun};
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::time::Duration;

    /// Answers each run with the next scripted output.
    struct Replies(Mutex<VecDeque<HelperOutput>>);

    impl HelperRun for Replies {
        fn run(&self, _: Vec<String>, _: Duration) -> HelperOutput {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .unwrap_or_default()
        }
    }

    fn out(stdout: &str) -> HelperOutput {
        HelperOutput {
            stdout: stdout.to_string(),
            stderr: String::new(),
            code: Some(0),
        }
    }

    const SIGNED_OUT: &str =
        "{\"result\":\"ok\",\"loggedOn\":0,\"otherSessionPlaying\":null,\"otherAppId\":null}\n";
    const CLEAR: &str =
        "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":0,\"otherAppId\":0}\n";
    const PLAYING: &str =
        "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570}\n";

    /// A context over `replies` and a state root that exists (the spawn makes its per-appId directory).
    fn ctx_over(
        replies: Vec<HelperOutput>,
    ) -> (
        HelperCtx,
        Arc<ScriptedSpawner>,
        Arc<VirtualClock>,
        tempfile::TempDir,
    ) {
        let spawner = ScriptedSpawner::new();
        let clock = VirtualClock::new(0);
        let state = tempfile::tempdir().expect("state root");
        let mut ctx = helper_ctx_with(
            spawner.clone(),
            clock.clone(),
            RecordingFrontend::new(),
            RecordingOpener::new(),
            state.path(),
        );
        ctx.helper_run = Arc::new(Replies(Mutex::new(replies.into())));
        (ctx, spawner, clock, state)
    }

    #[test]
    fn both_ready_errors_have_their_own_fixed_word() {
        assert_eq!(
            ready_error_word(ReadyError::ShuttingDown),
            "steambridge:shutting-down"
        );
        for (error, word) in [
            (SpawnError::BadAppId, "helper:bad-app-id"),
            (SpawnError::HelperMissing, "helper:helper-missing"),
            (SpawnError::StateDir, "helper:state-dir"),
            (SpawnError::NoRng, "helper:no-rng"),
            (SpawnError::NoRuntime, "helper:no-runtime"),
            (SpawnError::SpawnFailed, "helper:spawn-failed"),
        ] {
            assert_eq!(ready_error_word(ReadyError::Spawn(error)), word);
        }
    }

    #[test]
    fn a_missing_helper_binary_answers_the_spawn_word_and_a_refused_spawn_its_own() {
        // The guard answers clear, so the call reaches the spawn.
        let (mut ctx, _, _, _state) = ctx_over(vec![out(CLEAR)]);
        ctx.helper_path = None;
        let missing = ensure_guarded(&ctx, "9100100", false)
            .err()
            .expect("an error");
        assert_eq!(ready_error_word(missing), "helper:helper-missing");
        let spawner = ScriptedSpawner::refusing("helper:spawn-failed");
        let (mut ctx, _, _, _state) = ctx_over(vec![out(CLEAR)]);
        ctx.spawner = spawner;
        let refused = ensure_guarded(&ctx, "9100101", false)
            .err()
            .expect("an error");
        assert_eq!(ready_error_word(refused), "helper:spawn-failed");
    }

    #[test]
    fn a_playing_session_ends_the_call_before_any_spawn() {
        let (ctx, spawner, _, _state) = ctx_over(vec![out(PLAYING)]);
        let answer = ensure_guarded(&ctx, "9100102", false).expect("an answer");
        assert_eq!(answer.status.as_str(), "other-session-playing");
        assert!(!answer.ready);
        assert!(spawner.requests().is_empty(), "nothing was spawned");
    }

    #[test]
    fn each_call_builds_its_own_guard_with_its_own_settle() {
        // Call one's guard sees signed-out; call two's must not pay the settle for that.
        let (ctx, _, clock, _state) = ctx_over(vec![out(PLAYING), out(CLEAR), out(PLAYING)]);
        let first = ensure_guarded(&ctx, "9100103", false).expect("an answer");
        assert_eq!(first.status.as_str(), "other-session-playing");
        let second = ensure_guarded(&ctx, "9100103", false).expect("an answer");
        assert!(
            clock.slept().iter().all(|ms| *ms != 2_000),
            "{:?}",
            clock.slept()
        );
        let _ = second;
    }

    #[test]
    fn a_shutdown_during_the_sign_in_settle_is_a_shutdown_not_a_launch() {
        // The guard has seen Steam signed out; the next clear is settled for 2,000 ms, and the quit arrives then.
        let (ctx, spawner, clock, _state) = ctx_over(vec![out(SIGNED_OUT), out(CLEAR), out(CLEAR)]);
        let mut guard = launch_guard("9100104");
        assert_eq!(
            guard.check(&ctx),
            OtherSessionVerdict::Unknown("signed-out".to_string())
        );
        clock.begin_shutdown();
        let error = ensure_with_guard(&ctx, "9100104", false, guard)
            .err()
            .expect("shutdown ends the call");
        assert_eq!(error, ReadyError::ShuttingDown);
        assert_eq!(ready_error_word(error), "steambridge:shutting-down");
        assert!(
            spawner.requests().is_empty(),
            "no helper was spawned during shutdown"
        );
        assert_eq!(clock.sleep(1), crate::helper::ports::Slept::ShuttingDown);
    }
}
