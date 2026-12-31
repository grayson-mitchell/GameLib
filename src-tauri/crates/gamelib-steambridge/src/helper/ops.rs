//! The helper's wire ops: the quit dialog's bridged-session question, `steambridge_helper_hosting`, and the
//! per-appId stop, `steambridge_helper_stop` (96-13), and the three a bridged Play makes (96-15): the readiness
//! ensure, `steambridge_helper_ensure`, one guard reading, `steambridge_other_session`, and the "Play here" kick,
//! `steambridge_play_here`.
//!
//! The ops read the helper context ([`super::current`]), so they answer `steambridge:not-ready` before the
//! shell's boot installed it. They run behind [`crate::ops::dispatch`], which holds the `steambridge` registrant
//! and answers `steambridge:shutting-down` once shutdown began, so nothing here registers again. Nothing here
//! logs an argument, a path or an answer (T-28-04).

use serde::Deserialize;
use serde_json::{json, Value};

use super::other_session::{
    kick_other_session, launch_guard, KickResult, LaunchGuard, OtherSessionVerdict,
};
use super::ports::HelperCtx;
use super::ready::{ensure_for_launch, EnsureAnswer, ReadyError};
use super::spawn::is_valid_app_id;
use crate::ops::{decode, utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};

/// The word an ensure that a stop overtook is answered with (WR-03): the user's Stop of the appId, or every helper
/// stopped at the sidecar's end, landed while the call was waiting. Nothing was spawned after it.
pub const STOPPED: &str = "steambridge:stopped";

/// The op: whether any helper is registered.
pub const HELPER_HOSTING_OP: &str = "steambridge_helper_hosting";

/// The op: stop one appId's helper.
pub const HELPER_STOP_OP: &str = "steambridge_helper_stop";

/// The op: a bridged Play's helper readiness (96-15).
pub const HELPER_ENSURE_OP: &str = "steambridge_helper_ensure";

/// The op: one fresh other-session guard reading (96-15).
pub const OTHER_SESSION_OP: &str = "steambridge_other_session";

/// The op: "Play here", the kick of the other device's Steam session (96-15).
pub const PLAY_HERE_OP: &str = "steambridge_play_here";

/// What the ensure op answers off macOS: nothing was spawned.
const ENSURE_NOT_MACOS: &str = "steambridge_helper_ensure:not-macos";

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// `steambridge_helper_hosting`: answers `{ hosting }`, `true` while any helper is registered OR any bridged
/// launch session is live (the quit dialog's `isBridgeHosting`, SC3, D-07). A bottled Steam session never counts: the
/// registry's `has_live` answers for bridged sessions only (96.3-02, Pitfall 1). The TypeScript answered helper-only
/// (`hasLive()`), so a helper-less bridged game (a no-steam-api title spawns none, a withheld one neither) was quit
/// with no dialog; 96.2 plan-time decision Q4 widens the answer to the session registry. A session context that is
/// not installed yet reads as no session, so the helper answer stands. It takes no argument: any argument at all
/// answers `steambridge_helper_hosting:bad-args`. Before the helper context is installed it answers
/// `steambridge:not-ready`.
pub fn hosting_op(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(bad_args(HELPER_HOSTING_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    let sessions_live = crate::session::current().is_some_and(|c| c.registry.has_live());
    Ok(json!({ "hosting": ctx.registry.has_live() || sessions_live }))
}

/// The fixed word an ensure call's [`ReadyError`] is answered with (96-07 carry-forward): `ShuttingDown` is the
/// op's own `steambridge:shutting-down`; `Stopped` is [`STOPPED`]; a [`ReadyError::Spawn`] is the spawn's fixed
/// word (`helper:helper-missing`, `helper:spawn-failed` and the rest), where the TypeScript call rejected. Neither carries a path or a message
/// (T-28-04). The ensure op of 96-15 answers an `Err` with this word.
pub fn ready_error_word(error: ReadyError) -> &'static str {
    match error {
        ReadyError::ShuttingDown => SHUTTING_DOWN,
        ReadyError::Stopped => STOPPED,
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
    game_running: bool,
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
    let answer = ensure_for_launch(ctx, app_id, offline, Some(&mut ask), true, game_running);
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
    game_running: bool,
) -> Result<EnsureAnswer, ReadyError> {
    ensure_with_guard(ctx, app_id, offline, game_running, launch_guard(app_id))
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
/// `appId` of ASCII digits, at most [`ID_MAX`] code units, answers `steambridge_helper_stop:bad-args`. Before the
/// helper context is installed it answers `steambridge:not-ready`.
pub fn stop_op(args: &[Value]) -> Result<Value, String> {
    let a: HelperStopArgs = decode(HELPER_STOP_OP, args)?;
    if utf16_len(&a.app_id) > ID_MAX || !is_valid_app_id(&a.app_id) {
        return Err(bad_args(HELPER_STOP_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(json!({ "stopped": ctx.registry.stop(&a.app_id) }))
}

/// `steambridge_helper_ensure`'s one argument object (strict, the appId bounded in UTF-16 code units).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HelperEnsureArgs {
    app_id: String,
    offline: bool,
}

/// `steambridge_helper_ensure`: a bridged Play's helper readiness (D-02, SC1). Runs the readiness machine behind
/// a fresh launch guard ([`ensure_guarded`]) and answers the TypeScript ensure shape
/// `{ status, ready, port?, error? }`. The per-spawn launch secret is not in it (T-96-34): the session's in-process
/// ensure takes it from `EnsureAnswer::secret` and Rust writes the cfg, so the secret never crosses a channel. A payload that is not one object holding a string
/// `appId` of at most [`ID_MAX`] code units and a boolean `offline` answers `steambridge_helper_ensure:bad-args`.
/// Before the helper context is installed it answers `steambridge:not-ready`; off macOS it answers
/// `steambridge_helper_ensure:not-macos` with nothing spawned; once shutdown began, or if it begins during a
/// wait, it answers `steambridge:shutting-down`; a Stop of the appId's helper (or every helper stopped at the
/// sidecar's end) while it waits answers [`STOPPED`] and spawns nothing more (WR-03); a refused spawn answers the
/// spawn's own `helper:*` word ([`ready_error_word`]). Every wait inside is bounded (the 60 s Steam wait, the 20 s READY wait, the 3 s
/// interval) and ends on shutdown.
pub fn ensure_op(args: &[Value]) -> Result<Value, String> {
    let a: HelperEnsureArgs = decode(HELPER_ENSURE_OP, args)?;
    if utf16_len(&a.app_id) > ID_MAX {
        return Err(bad_args(HELPER_ENSURE_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    if ctx.platform != "darwin" {
        return Err(ENSURE_NOT_MACOS.to_string());
    }
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    // The op knows of no session, so it proves no running game.
    match ensure_guarded(&ctx, &a.app_id, a.offline, false) {
        Ok(answer) => Ok(answer.to_json()),
        Err(error) => Err(ready_error_word(error).to_string()),
    }
}

/// The one argument object of `steambridge_other_session` and `steambridge_play_here`: an appId and nothing else.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppIdArgs {
    app_id: String,
}

/// `steambridge_other_session`: one fresh guard reading for the DRM-mode launch's check (the correction to D-02).
/// Answers `{ kind: 'playing', otherAppId } | { kind: 'clear' } | { kind: 'unknown', reason }`. The guard is built
/// per call, so a reading that sees Steam signed out and then signed in pays its own settle. A payload that is
/// not one object holding a string `appId` of ASCII digits, at most [`ID_MAX`] code units, answers
/// `steambridge_other_session:bad-args`; before the helper context is installed `steambridge:not-ready`.
pub fn other_session_op(args: &[Value]) -> Result<Value, String> {
    let a: AppIdArgs = decode(OTHER_SESSION_OP, args)?;
    if utf16_len(&a.app_id) > ID_MAX || !is_valid_app_id(&a.app_id) {
        return Err(bad_args(OTHER_SESSION_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(launch_guard(&a.app_id).check(&ctx).to_json())
}

/// A Steam appId argument from the renderer: one to ten ASCII digits (T-96-35, checked again here before any
/// run).
fn is_app_id_arg(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// `steambridge_play_here`: disconnects the other device's Steam session so this Mac may claim the play slot
/// (the correction to D-02: "Play here" ports with the guard). Answers `{ ok: true, outcome: 'cleared' |
/// 'already-clear' }` or `{ ok: false, reason }`; the kick is account-wide, the appId only says which game's
/// dialog asked, and nothing is launched. An appId that is not 1 to 10 ASCII digits answers
/// `{ ok: false, reason: 'bad-app-id' }` with nothing run. This is the one place in the crate that calls the
/// kick (T-96-36; a source test pins it): the helper's own guard refuses an idle-account kick. A payload that
/// is not one strict `{ appId }` object answers `steambridge_play_here:bad-args`; before the helper context is
/// installed `steambridge:not-ready`.
pub fn play_here_op(args: &[Value]) -> Result<Value, String> {
    let a: AppIdArgs = decode(PLAY_HERE_OP, args)?;
    if !is_app_id_arg(&a.app_id) {
        return Ok(json!({ "ok": false, "reason": "bad-app-id" }));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(match kick_other_session(&ctx) {
        Ok(KickResult::Cleared) => json!({ "ok": true, "outcome": "cleared" }),
        Ok(KickResult::AlreadyClear) => json!({ "ok": true, "outcome": "already-clear" }),
        Err(reason) => json!({ "ok": false, "reason": reason }),
    })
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

    /// The two slots are process-wide. A test that asks `hosting_op` takes the session turn first and the helper
    /// turn second, always in that order, and empties the session slot, so no other test's live session reads here.
    fn hosting_turns() -> (
        std::sync::MutexGuard<'static, ()>,
        std::sync::MutexGuard<'static, ()>,
    ) {
        let session = crate::session::slot_turn();
        let helper = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        crate::session::reset_for_test();
        (session, helper)
    }

    /// Installs a session context over its own shutdown and begins one session for `app_id`; the context stays
    /// installed for the test, which resets the slot.
    fn live_session(app_id: &str) -> Arc<crate::session::SessionCtx> {
        let session = Arc::new(crate::session::SessionCtx::new(
            gamelib_core::shutdown::Shutdown::new(),
        ));
        crate::session::install_for_test(session.clone());
        session.registry.begin(
            &session.shutdown,
            app_id,
            &format!("GameLibSteamBridge-{app_id}"),
            crate::bottle::BottleFacts::default(),
        );
        session
    }

    #[test]
    fn hosting_follows_the_registry() {
        let _turns = hosting_turns();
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
    fn hosting_counts_a_live_session_with_no_helper() {
        let _turns = hosting_turns();
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        assert_eq!(
            hosting_op(&[]),
            Ok(json!({ "hosting": false })),
            "no helper and no session"
        );
        // Q4: a no-steam-api launch spawns no helper, and its session is what the quit dialog asks about.
        let session = live_session("206060");
        assert!(!ctx.registry.has_live());
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
        assert!(session.registry.take("206060").is_some());
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        crate::session::reset_for_test();
        reset_for_test();
    }

    /// Pitfall 1 (96.3-02): a bottled Steam game is not a bridged one, so the quit dialog does not ask about it.
    #[test]
    fn hosting_ignores_a_live_bottled_session() {
        let _turns = hosting_turns();
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        let session = Arc::new(crate::session::SessionCtx::new(
            gamelib_core::shutdown::Shutdown::new(),
        ));
        crate::session::install_for_test(session.clone());
        session
            .registry
            .begin_bottled(&session.shutdown, "200510", "GameLibSteam");
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        assert!(session.registry.phase("200510").is_some());
        session.registry.begin(
            &session.shutdown,
            "206060",
            "GameLibSteamBridge-206060",
            crate::bottle::BottleFacts::default(),
        );
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
        crate::session::reset_for_test();
        reset_for_test();
    }

    #[test]
    fn hosting_with_a_helper_and_no_session_is_unchanged() {
        let _turns = hosting_turns();
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        let session = Arc::new(crate::session::SessionCtx::new(
            gamelib_core::shutdown::Shutdown::new(),
        ));
        crate::session::install_for_test(session);
        ctx.registry.insert_if_absent("206060", || entry("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
        crate::session::reset_for_test();
        reset_for_test();
    }

    #[test]
    fn hosting_with_no_session_context_installed_yet_is_the_helper_answer() {
        let _turns = hosting_turns();
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        assert!(crate::session::current().is_none());
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        ctx.registry.insert_if_absent("206060", || entry("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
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
        assert_eq!(ready_error_word(ReadyError::Stopped), "steambridge:stopped");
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
        let missing = ensure_guarded(&ctx, "9100100", false, false)
            .err()
            .expect("an error");
        assert_eq!(ready_error_word(missing), "helper:helper-missing");
        let spawner = ScriptedSpawner::refusing("helper:spawn-failed");
        let (mut ctx, _, _, _state) = ctx_over(vec![out(CLEAR)]);
        ctx.spawner = spawner;
        let refused = ensure_guarded(&ctx, "9100101", false, false)
            .err()
            .expect("an error");
        assert_eq!(ready_error_word(refused), "helper:spawn-failed");
    }

    #[test]
    fn a_playing_session_ends_the_call_before_any_spawn() {
        let (ctx, spawner, _, _state) = ctx_over(vec![out(PLAYING)]);
        let answer = ensure_guarded(&ctx, "9100102", false, false).expect("an answer");
        assert_eq!(answer.status.as_str(), "other-session-playing");
        assert!(!answer.ready);
        assert!(spawner.requests().is_empty(), "nothing was spawned");
    }

    /// The production ensure downloads after the guard passed, and passes `--cloud ready` only for a ready line.
    #[test]
    fn the_ensure_passes_cloud_ready_only_after_a_ready_download() {
        const SYNCED: &str = "{\"result\":\"ok\",\"ready\":1,\"reason\":\"synced\",\"hasCloud\":1,\"state\":2,\"waitMs\":9}\n";
        const CONFLICT: &str = "{\"result\":\"ok\",\"ready\":0,\"reason\":\"conflict\",\"hasCloud\":1,\"state\":6,\"waitMs\":9}\n";
        for (app_id, reply, ready) in [
            ("9100110", out(SYNCED), true),
            ("9100111", out(CONFLICT), false),
            ("9100112", out("not json\n"), false),
            ("9100113", HelperOutput::default(), false),
        ] {
            let (ctx, spawner, _, _state) = ctx_over(vec![out(CLEAR), reply]);
            ensure_guarded(&ctx, app_id, false, false).expect("an answer");
            let argv = &spawner.requests()[0].argv;
            assert_eq!(
                argv.windows(2).any(|w| w == ["--cloud", "ready"]),
                ready,
                "{app_id}: {argv:?}"
            );
        }
    }

    #[test]
    fn each_call_builds_its_own_guard_with_its_own_settle() {
        // Call one's guard sees signed-out; call two's must not pay the settle for that.
        let (ctx, _, clock, _state) = ctx_over(vec![out(PLAYING), out(CLEAR), out(PLAYING)]);
        let first = ensure_guarded(&ctx, "9100103", false, false).expect("an answer");
        assert_eq!(first.status.as_str(), "other-session-playing");
        let second = ensure_guarded(&ctx, "9100103", false, false).expect("an answer");
        assert!(
            clock.slept().iter().all(|ms| *ms != 2_000),
            "{:?}",
            clock.slept()
        );
        let _ = second;
    }

    use crate::helper::lines::Pipe;
    use crate::helper::test_ports::{listen_line, probe_ok, ready_line, spawn_port, ScriptedProbe};

    /// A macOS context whose first spawn listens at +100 ms and reports READY ok at +200 ms for `app_id`, whose
    /// probe answers ok and whose other-session guard reads clear.
    fn ready_ctx(app_id: &str) -> (HelperCtx, Arc<ScriptedSpawner>, tempfile::TempDir) {
        let clock = VirtualClock::new(0);
        let spawner = ScriptedSpawner::on_clock(&clock);
        let state = tempfile::tempdir().expect("state root");
        let mut ctx = helper_ctx_with(
            spawner.clone(),
            clock,
            RecordingFrontend::new(),
            RecordingOpener::new(),
            state.path(),
        );
        spawner.script_line(0, 100, Pipe::Stderr, &listen_line(0, app_id));
        spawner.script_line(0, 200, Pipe::Stderr, &ready_line("ok", app_id));
        let probe = ScriptedProbe::new();
        probe.for_spawn(0, vec![probe_ok()]);
        ctx.probe = probe;
        ctx.helper_run = Arc::new(Replies(Mutex::new(vec![out(CLEAR)].into())));
        (ctx, spawner, state)
    }

    #[test]
    fn ensure_answers_the_ts_ensure_shape_over_a_ready_helper() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (ctx, spawner, _state) = ready_ctx("206060");
        install_for_test(Arc::new(ctx));
        let answer =
            ensure_op(&[json!({ "appId": "206060", "offline": false })]).expect("an answer");
        reset_for_test();
        assert_eq!(answer["status"], json!("ready"));
        assert_eq!(answer["ready"], json!(true));
        assert_eq!(answer["port"], json!(spawn_port(0)));
        assert!(
            answer.get("secret").is_none(),
            "the ensure reply never holds the launch secret (T-96-34): {answer}"
        );
        assert!(answer.get("error").is_none(), "{answer}");
        assert_eq!(spawner.requests().len(), 1);
    }

    #[test]
    fn ensure_answers_not_macos_off_a_mac_with_nothing_spawned() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (mut ctx, spawner, _state) = ready_ctx("206060");
        ctx.platform = "linux";
        install_for_test(Arc::new(ctx));
        let answer = ensure_op(&[json!({ "appId": "206060", "offline": false })]);
        reset_for_test();
        assert_eq!(
            answer,
            Err("steambridge_helper_ensure:not-macos".to_string())
        );
        assert!(spawner.requests().is_empty(), "nothing was spawned");
    }

    #[test]
    fn ensure_after_shutdown_began_answers_shutting_down_with_nothing_spawned() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (ctx, spawner, _state) = ready_ctx("206060");
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
        install_for_test(Arc::new(ctx));
        let answer = ensure_op(&[json!({ "appId": "206060", "offline": false })]);
        reset_for_test();
        assert_eq!(answer, Err(SHUTTING_DOWN.to_string()));
        assert!(spawner.requests().is_empty(), "nothing was spawned");
    }

    #[test]
    fn ensure_refuses_a_malformed_payload_and_waits_for_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_helper_ensure:bad-args".to_string());
        let long = "9".repeat(ID_MAX + 1);
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!({})],
            vec![json!({ "appId": "1" })],
            vec![json!({ "appId": "1", "offline": "no" })],
            vec![json!({ "appId": 1, "offline": false })],
            vec![json!({ "appId": "1", "offline": false, "extra": true })],
            vec![json!({ "appId": long, "offline": false })],
            vec![
                json!({ "appId": "1", "offline": false }),
                json!({ "appId": "2", "offline": false }),
            ],
        ];
        for args in cases {
            assert_eq!(ensure_op(&args), bad, "{args:?}");
        }
        assert_eq!(
            ensure_op(&[json!({ "appId": "1", "offline": false })]),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn ensure_answers_a_refused_spawn_with_its_own_word() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (mut ctx, _, _state) = ready_ctx("206060");
        ctx.spawner = ScriptedSpawner::refusing("helper:spawn-failed");
        install_for_test(Arc::new(ctx));
        let answer = ensure_op(&[json!({ "appId": "206060", "offline": false })]);
        reset_for_test();
        assert_eq!(answer, Err("helper:spawn-failed".to_string()));
    }

    const CLEARED: &str =
        "{\"result\":\"ok\",\"loggedOn\":1,\"kicked\":1,\"cleared\":1,\"waitMs\":120}\n";
    const NOBODY_PLAYING: &str =
        "{\"result\":\"ok\",\"loggedOn\":1,\"kicked\":0,\"reason\":\"nobody-playing\"}\n";
    const STILL_PLAYING: &str =
        "{\"result\":\"ok\",\"loggedOn\":1,\"kicked\":1,\"cleared\":0,\"waitMs\":8000}\n";

    #[test]
    fn other_session_answers_one_guard_reading_in_the_ts_shape() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (ctx, _, _, _state) = ctx_over(vec![out(PLAYING), out(CLEAR), out(SIGNED_OUT)]);
        install_for_test(Arc::new(ctx));
        let call = [json!({ "appId": "206060" })];
        let playing = other_session_op(&call);
        let clear = other_session_op(&call);
        let unknown = other_session_op(&call);
        reset_for_test();
        assert_eq!(playing, Ok(json!({ "kind": "playing", "otherAppId": 570 })));
        assert_eq!(clear, Ok(json!({ "kind": "clear" })));
        assert_eq!(
            unknown,
            Ok(json!({ "kind": "unknown", "reason": "signed-out" }))
        );
    }

    #[test]
    fn other_session_refuses_a_malformed_payload_and_waits_for_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_other_session:bad-args".to_string());
        let long = "9".repeat(ID_MAX + 1);
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!({})],
            vec![json!({ "appId": 7 })],
            vec![json!({ "appId": "1", "offline": false })],
            vec![json!({ "appId": long })],
            vec![json!({ "appId": "1" }), json!({ "appId": "2" })],
        ];
        for args in cases {
            assert_eq!(other_session_op(&args), bad, "{args:?}");
        }
        assert_eq!(
            other_session_op(&[json!({ "appId": "1" })]),
            Err(NOT_READY.to_string())
        );
    }

    /// 96 IN-04: only ASCII digits reach the registry, the guard and their log lines.
    #[test]
    fn stop_and_other_session_refuse_an_app_id_that_is_not_ascii_digits() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        for bad in ["", "12a", "-1", " 1", "../x", "\u{ff11}\u{ff12}"] {
            let call = [json!({ "appId": bad })];
            assert_eq!(
                stop_op(&call),
                Err("steambridge_helper_stop:bad-args".to_string()),
                "{bad:?}"
            );
            assert_eq!(
                other_session_op(&call),
                Err("steambridge_other_session:bad-args".to_string()),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn play_here_refuses_an_app_id_that_is_not_one_to_ten_digits_before_any_run() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        // A scripted kick that WOULD clear: a run would answer ok, so `bad-app-id` proves none happened.
        let (ctx, _, _, _state) = ctx_over(vec![out(CLEARED)]);
        let ctx = Arc::new(ctx);
        install_for_test(ctx.clone());
        for bad in ["12345678901", "", "12a", "-1", " 1", "１２"] {
            assert_eq!(
                play_here_op(&[json!({ "appId": bad })]),
                Ok(json!({ "ok": false, "reason": "bad-app-id" })),
                "{bad:?}"
            );
        }
        assert_eq!(
            play_here_op(&[json!({ "appId": "1234567890" })]),
            Ok(json!({ "ok": true, "outcome": "cleared" })),
            "ten digits is the longest id, and the first run is the one the bad ids never made"
        );
        reset_for_test();
    }

    #[test]
    fn play_here_answers_the_kick_outcome_or_its_named_reason() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (ctx, _, _, _state) = ctx_over(vec![
            out(CLEARED),
            out(NOBODY_PLAYING),
            out(STILL_PLAYING),
            out(SIGNED_OUT),
        ]);
        install_for_test(Arc::new(ctx));
        let call = [json!({ "appId": "206060" })];
        let answers: Vec<_> = (0..4).map(|_| play_here_op(&call)).collect();
        reset_for_test();
        assert_eq!(
            answers,
            vec![
                Ok(json!({ "ok": true, "outcome": "cleared" })),
                Ok(json!({ "ok": true, "outcome": "already-clear" })),
                Ok(json!({ "ok": false, "reason": "still-playing" })),
                Ok(json!({ "ok": false, "reason": "signed-out" })),
            ]
        );
    }

    #[test]
    fn play_here_refuses_a_malformed_payload_and_waits_for_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_play_here:bad-args".to_string());
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![Value::Null],
            vec![json!({})],
            vec![json!({ "appId": 7 })],
            vec![json!({ "appId": "1", "extra": true })],
            vec![json!({ "appId": "1" }), json!({ "appId": "2" })],
        ];
        for args in cases {
            assert_eq!(play_here_op(&args), bad, "{args:?}");
        }
        assert_eq!(
            play_here_op(&[json!({ "appId": "1" })]),
            Err(NOT_READY.to_string())
        );
    }

    /// T-96-36: the kick is reachable only through `steambridge_play_here`. Outside `other_session.rs` (which
    /// defines it and its two renderer-input wrappers), the kick's names appear nowhere in the crate's sources but
    /// `play_here_op`, with comments stripped and this test module cut off.
    #[test]
    fn the_kick_has_one_caller_play_here_op() {
        fn code_of(path: &std::path::Path) -> String {
            let text = std::fs::read_to_string(path).expect("a crate source file");
            let text = match text.find("#[cfg(test)]\nmod tests") {
                Some(at) => &text[..at],
                None => &text,
            };
            text.lines()
                .map(|line| line.find("//").map_or(line, |at| &line[..at]))
                .collect::<Vec<_>>()
                .join("\n")
        }
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("a crate source directory") {
                let path = entry.expect("a directory entry").path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&root, &mut files);
        assert!(files.len() > 20, "the walk found the crate's sources");
        let names = ["kick_other_session", "play_here_value", "play_here("];
        let mut callers = Vec::new();
        for file in files {
            if file.ends_with("helper/other_session.rs") {
                continue;
            }
            let code = code_of(&file);
            let hits: usize = names.iter().map(|name| code.matches(name).count()).sum();
            if hits > 0 {
                let rel = file.strip_prefix(&root).expect("under src");
                callers.push((rel.to_string_lossy().replace('\\', "/"), hits));
            }
        }
        // The `use` line and the one call: the two mentions in `helper/ops.rs`, none anywhere else.
        assert_eq!(callers, vec![("helper/ops.rs".to_string(), 2)]);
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
        let error = ensure_with_guard(&ctx, "9100104", false, false, guard)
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
