//! The other-session guard and the "Play here" kick (`otherSessionPlaying.ts` and `playHere.ts` twins, D-02, SC1).
//!
//! Mac Steam asks `IClientUser::BIsOtherSessionPlaying` before it starts a game. The bridge helper's
//! `SteamAPI_InitFlat` registers "playing <appId>" with Mac Steam directly, and Steam's CM answers by logging one
//! whole session of the account off ("Logged In Elsewhere"). The helper's `--steam-playing-session` subcommand
//! reads that same state without registering anything; [`LaunchGuard`] is what the readiness machine asks before
//! every real-AppID spawn, and [`read_other_session`] is the single read under it.
//!
//! Fail open. Only a positive answer from a signed-in Mac Steam blocks a launch: a missing helper, a hung or
//! failed run, an unresolved slot and a signed-out Steam all answer [`OtherSessionVerdict::Unknown`], and the
//! launch goes on as it did before the check existed. A read that cannot be made must not turn into a launch that
//! cannot happen.
//!
//! [`kick_other_session`] is the "Play here" half: the helper's guarded `--steam-kick-other-session --wait 8`
//! (`IClientUser::BKickOtherPlayingSession`) disconnects the other device's Steam session so this Mac may claim
//! the play slot. It is never reached by itself: only the user's Play-here action calls it ([`play_here`]), and the
//! launch path only reads (T-96-21). The helper itself refuses to kick unless it reads another session playing.
//!
//! The helper is run through the reused [`HelperRun`](gamelib_steaminstall::ports::HelperRun) port with a bound,
//! whose shell impl spawns through `gamelib-proc` (T-96-23), so nothing here spawns a process, starts a timer or
//! holds a handle. The settle wait goes through [`HelperClock`](super::ports::HelperClock).
//!
//! Secret hygiene (T-96-22): the helper's stderr is Steam's own noise. A log line carries only its last 300
//! characters, trimmed, never the raw stream. No line names the helper path.
//!
//! One deliberate difference from the TypeScript, a port-level one: a [`HelperRun`] cannot throw, it answers
//! `code: None` with empty output for a spawn failure (as the TS production runner, `createSteamInstallAppRun`,
//! also did: it caught every throw into `code: null`). The recorded "run rejects" cases are therefore the same
//! verdict through the `code: None` path, which logs its line (`other_session/deltas.json`).

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use gamelib_steaminstall::ports::HelperOutput;
use serde_json::{json, Map, Value};

use super::ports::{HelperCtx, Slept};

/// The helper arms its own 8 s alarm; this is the outer bound with margin (`HELPER_TIMEOUT_MS`).
const HELPER_TIMEOUT: Duration = Duration::from_millis(10_000);

/// How long a freshly signed-in Steam gets to receive the CM's playing-session state before a "nobody else is
/// playing" answer is believed (`SIGN_IN_SETTLE_MS`). A margin over the sub-second post-logon callback burst.
const SIGN_IN_SETTLE_MS: u64 = 2_000;

/// How long the helper polls `BIsOtherSessionPlaying` after the kick before it gives up (`KICK_WAIT_S`).
const KICK_WAIT_S: &str = "8";

/// The outer bound on the kick's helper child (`KICK_TIMEOUT_MS`), under the helper's own `alarm(8 + wait)` so
/// GameLib, not SIGALRM, is what ends a hung helper.
const KICK_TIMEOUT: Duration = Duration::from_millis(15_000);

/// How much of the helper's stderr a log line may carry (`slice(-300)`).
const STDERR_TAIL_CHARS: usize = 300;

/// What a read of "is another session of this account playing?" answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherSessionVerdict {
    /// A signed-in Mac Steam says another session of the account is playing.
    Playing {
        /// The other session's app, when Steam named one.
        other_app_id: Option<u64>,
    },
    /// A signed-in Mac Steam says no other session is playing.
    Clear,
    /// No answer worth acting on (signed out, helper missing or failed, off macOS). The word is the reason.
    Unknown(String),
}

impl OtherSessionVerdict {
    /// The verdict in the TS shape: `{ kind: 'playing', otherAppId }`, `{ kind: 'clear' }` or
    /// `{ kind: 'unknown', reason }`.
    pub fn to_json(&self) -> Value {
        match self {
            OtherSessionVerdict::Playing { other_app_id } => {
                json!({ "kind": "playing", "otherAppId": other_app_id })
            }
            OtherSessionVerdict::Clear => json!({ "kind": "clear" }),
            OtherSessionVerdict::Unknown(reason) => json!({ "kind": "unknown", "reason": reason }),
        }
    }

    /// Whether this is a positive "another session is playing" answer, the only one that blocks a launch.
    pub fn is_playing(&self) -> bool {
        matches!(self, OtherSessionVerdict::Playing { .. })
    }

    fn unknown(reason: &str) -> OtherSessionVerdict {
        OtherSessionVerdict::Unknown(reason.to_string())
    }
}

/// What "Play here" did when it did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KickResult {
    /// The kick was sent and the read went clear.
    Cleared,
    /// Nobody was playing any more: nothing was disconnected, the caller goes on.
    AlreadyClear,
}

/// Why the helper cannot be asked at all (the check is off, not macOS, or the binary is missing), in the order the
/// TS checks: disabled, unsupported-platform, helper-missing; `None` when it can be asked.
fn unaskable_reason(ctx: &HelperCtx) -> Option<&'static str> {
    if !(ctx.other_session_check_enabled)() {
        Some("disabled")
    } else if ctx.platform != "darwin" {
        Some("unsupported-platform")
    } else if ctx.helper_path.is_none() {
        Some("helper-missing")
    } else {
        None
    }
}

/// The helper to ask, or why it cannot be asked. Shared by the read and the kick so the two never disagree.
fn askable(ctx: &HelperCtx) -> Result<&Path, &'static str> {
    match (unaskable_reason(ctx), ctx.helper_path.as_deref()) {
        (None, Some(helper)) => Ok(helper),
        (reason, _) => Err(reason.unwrap_or("helper-missing")),
    }
}

/// The last non-blank stdout line as a JSON object: the helper's one result line (Steam's own noise goes to
/// stderr). A last line that is not an object (a number, an array, a string, `null`) is no result line.
fn parse_result_line(stdout: &str) -> Option<Map<String, Value>> {
    let last = stdout.split('\n').rfind(|l| !l.trim().is_empty())?;
    match serde_json::from_str::<Value>(last) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// The last 300 characters of the trimmed stderr: a bounded tail only, never the raw stream (logSecretGate).
pub(super) fn stderr_tail(stderr: &str) -> String {
    let trimmed = stderr.trim();
    let count = trimmed.chars().count();
    trimmed
        .chars()
        .skip(count.saturating_sub(STDERR_TAIL_CHARS))
        .collect()
}

/// Runs the helper with `args` under `timeout`: `[<helper>, args...]`, `argv[0]` being the program.
pub(super) fn run_helper(
    ctx: &HelperCtx,
    helper: &Path,
    args: &[&str],
    timeout: Duration,
) -> HelperOutput {
    let mut argv = vec![helper.to_string_lossy().into_owned()];
    argv.extend(args.iter().map(|a| (*a).to_string()));
    ctx.helper_run.run(argv, timeout)
}

/// The helper's result line, read only from a run that exited (a `None` code is helper-failed whatever the run
/// printed, as the TS did).
pub(super) fn result_of(out: &HelperOutput) -> Option<Map<String, Value>> {
    out.code?;
    parse_result_line(&out.stdout)
}

/// `exit 1` or `exit null`, as the TS `String(res.code)` printed it.
pub(super) fn exit_word(code: Option<i32>) -> String {
    code.map_or_else(|| "null".to_string(), |c| c.to_string())
}

pub(super) fn is_one(value: Option<&Value>) -> bool {
    value.and_then(Value::as_f64) == Some(1.0)
}

fn is_zero(value: Option<&Value>) -> bool {
    value.and_then(Value::as_f64) == Some(0.0)
}

fn reason_of(parsed: &Map<String, Value>) -> Option<&str> {
    match (parsed.get("result"), parsed.get("reason")) {
        (Some(Value::String(result)), Some(Value::String(reason))) if result == "unavailable" => {
            Some(reason)
        }
        _ => None,
    }
}

pub(super) fn result_is_ok(parsed: &Map<String, Value>) -> bool {
    matches!(parsed.get("result"), Some(Value::String(s)) if s == "ok")
}

/// One read of "is another session of this account playing?". Never panics, never kicks.
pub fn read_other_session(ctx: &HelperCtx) -> OtherSessionVerdict {
    let helper = match askable(ctx) {
        Ok(helper) => helper,
        Err(reason) => return OtherSessionVerdict::unknown(reason),
    };
    let out = run_helper(ctx, helper, &["--steam-playing-session"], HELPER_TIMEOUT);
    let Some(parsed) = result_of(&out) else {
        let tail = stderr_tail(&out.stderr);
        log::warn!(
            "Steam other-session check: helper-failed (exit {}, no result line){}",
            exit_word(out.code),
            if tail.is_empty() {
                String::new()
            } else {
                format!(" (stderr: {tail})")
            }
        );
        return OtherSessionVerdict::unknown("helper-failed");
    };
    if let Some(reason) = reason_of(&parsed) {
        return OtherSessionVerdict::unknown(reason);
    }
    if !result_is_ok(&parsed) {
        return OtherSessionVerdict::unknown("helper-failed");
    }
    if !is_one(parsed.get("loggedOn")) {
        // The playing-session state is pushed by the CM: meaningless while signed out.
        return OtherSessionVerdict::unknown("signed-out");
    }
    if is_one(parsed.get("otherSessionPlaying")) {
        let other_app_id = parsed
            .get("otherAppId")
            .and_then(Value::as_f64)
            .filter(|app| *app > 0.0)
            .map(|app| app as u64);
        return OtherSessionVerdict::Playing { other_app_id };
    }
    if is_zero(parsed.get("otherSessionPlaying")) {
        return OtherSessionVerdict::Clear;
    }
    OtherSessionVerdict::unknown("helper-failed")
}

/// The per-launch guard the readiness machine asks before each real-AppID spawn (the first one, and every respawn
/// of the Steam-state hold). It is stateful on purpose, one per ensure call as the TS made one
/// `createOtherSessionGuard` per launch: a hold that saw Steam signed out and then sees it signed in is a sign-in
/// the CM may not have finished announcing the playing-session state for, so the first "clear" after a signed-out
/// reading is checked again after 2,000 ms and only the second answer counts. A launch that never saw Steam signed
/// out pays nothing.
pub struct LaunchGuard {
    app_id: String,
    saw_signed_out: bool,
    /// The Steam-state hold asks again every few seconds; each no-answer reason is said once.
    logged_unknown: HashSet<String>,
}

impl LaunchGuard {
    /// A guard for one launch of `app_id`.
    pub fn new(app_id: &str) -> LaunchGuard {
        LaunchGuard {
            app_id: app_id.to_string(),
            saw_signed_out: false,
            logged_unknown: HashSet::new(),
        }
    }

    /// One guarded read, with the settle after a signed-out reading and the TS log lines. When shutdown begins
    /// during the settle the answer is `Unknown("shutting-down")` without a second read or a log line: nothing
    /// is launching.
    pub fn check(&mut self, ctx: &HelperCtx) -> OtherSessionVerdict {
        let mut verdict = read_other_session(ctx);
        match &verdict {
            OtherSessionVerdict::Unknown(reason) if reason == "signed-out" => {
                self.saw_signed_out = true;
            }
            OtherSessionVerdict::Clear if self.saw_signed_out => {
                self.saw_signed_out = false;
                if ctx.clock.sleep(SIGN_IN_SETTLE_MS) == Slept::ShuttingDown {
                    return OtherSessionVerdict::unknown("shutting-down");
                }
                verdict = read_other_session(ctx);
            }
            _ => {}
        }
        match &verdict {
            OtherSessionVerdict::Playing { other_app_id } => {
                let other = other_app_id.map_or_else(String::new, |app| format!(" (app {app})"));
                log::info!(
                    "SteamGame: appId {} not starting a bridged session: another session of this Steam account is playing{other}. Registering \"playing\" now would sign one of the two sessions out (\"Logged In Elsewhere\").",
                    self.app_id
                );
            }
            OtherSessionVerdict::Unknown(reason) if self.logged_unknown.insert(reason.clone()) => {
                log::info!(
                    "SteamGame: appId {} other-session check gave no answer ({reason}); launching as before",
                    self.app_id
                );
            }
            _ => {}
        }
        verdict
    }
}

/// The per-launch guard of one ensure call (`createOtherSessionGuard`): the name the readiness machine wires
/// (96-13). Call it once per ensure call, never to share state across launches.
pub fn launch_guard(app_id: &str) -> LaunchGuard {
    LaunchGuard::new(app_id)
}

/// A named failure of the kick: logged once, and the caller must NOT launch.
fn kick_failed(reason: &str, detail: &str) -> Result<KickResult, String> {
    log::warn!("Steam play-here: could not clear the other session ({reason}){detail}");
    Err(reason.to_string())
}

/// A number the way a JS template prints it: an integer without a fraction.
fn js_number(value: &Value) -> Option<String> {
    let n = value.as_f64()?;
    Some(if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    })
}

/// "Play here": disconnects the other device's Steam session so this Mac may claim the play slot. Runs the
/// shipped helper's guarded `--steam-kick-other-session --wait 8`. The helper itself refuses to kick unless it
/// reads this Mac signed in AND another session playing, so this never kicks on an idle account; `nobody-playing`
/// is therefore a success (already clear, go on). Anything else (signed out, an unverified method, the other
/// session still playing after the wait, a timeout, a spawn or parse failure, the check switched off, not macOS)
/// is a named `Err` word and the caller must NOT launch. Never panics.
pub fn kick_other_session(ctx: &HelperCtx) -> Result<KickResult, String> {
    let helper = match askable(ctx) {
        Ok(helper) => helper,
        Err(reason) => return kick_failed(reason, ""),
    };
    let out = run_helper(
        ctx,
        helper,
        &["--steam-kick-other-session", "--wait", KICK_WAIT_S],
        KICK_TIMEOUT,
    );
    let Some(parsed) = result_of(&out) else {
        let tail = stderr_tail(&out.stderr);
        let detail = format!(
            " (exit {}, no result line{})",
            exit_word(out.code),
            if tail.is_empty() {
                String::new()
            } else {
                format!("; stderr: {tail}")
            }
        );
        return kick_failed("helper-failed", &detail);
    };
    if let Some(reason) = reason_of(&parsed) {
        return kick_failed(reason, "");
    }
    if !result_is_ok(&parsed) {
        return kick_failed("helper-failed", "");
    }
    if !is_one(parsed.get("loggedOn")) {
        return kick_failed("signed-out", "");
    }
    let kicked = parsed.get("kicked");
    if is_zero(kicked) {
        // The helper's guard declined: only "nobody-playing" is a go (the claim is already gone).
        if matches!(parsed.get("reason"), Some(Value::String(r)) if r == "nobody-playing") {
            log::info!(
                "Steam play-here: no other session is playing any more; nothing to disconnect"
            );
            return Ok(KickResult::AlreadyClear);
        }
        return kick_failed("helper-failed", "");
    }
    if !is_one(kicked) {
        return kick_failed("helper-failed", "");
    }
    // `--wait` is always passed, so `cleared` is present on a well-formed answer.
    let cleared = parsed.get("cleared");
    if is_one(cleared) {
        let waited = parsed
            .get("waitMs")
            .and_then(js_number)
            .map_or_else(|| "the wait".to_string(), |ms| format!("{ms} ms"));
        log::info!("Steam play-here: disconnected the other session (cleared after {waited})");
        return Ok(KickResult::Cleared);
    }
    if is_zero(cleared) {
        return kick_failed("still-playing", "");
    }
    kick_failed("helper-failed", "")
}

/// A Steam appId argument from the renderer: one to ten ASCII digits.
fn is_app_id_arg(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The "Play here" answer: whether the other device's play claim is now gone, so the renderer may press Play
/// again. `true` means go; `false` means the dialog stays and nothing is launched. The appId is renderer input and
/// is re-validated (1 to 10 ASCII digits, else `false` with nothing run). The kick is account-wide: the appId only
/// says which game's dialog asked. It never launches anything.
pub fn play_here(ctx: &HelperCtx, app_id: &str) -> bool {
    if !is_app_id_arg(app_id) {
        return false;
    }
    kick_other_session(ctx).is_ok()
}

/// [`play_here`] for the renderer's untyped argument: anything that is not a string is `false` with nothing run.
pub fn play_here_value(ctx: &HelperCtx, app_id: &Value) -> bool {
    app_id.as_str().is_some_and(|id| play_here(ctx, id))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, MutexGuard};

    use gamelib_steaminstall::ports::HelperRun;

    use crate::helper::ports::HelperClock;

    use super::*;
    use crate::helper::test_ports::{
        capture_logs, captured_containing, helper_ctx_with, RecordingFrontend, RecordingOpener,
        ScriptedSpawner, VirtualClock, HELPER_PATH,
    };

    fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Answers each run with the next scripted output and records the argv and the bound.
    #[derive(Default)]
    struct Fake {
        replies: Mutex<VecDeque<HelperOutput>>,
        calls: Mutex<Vec<(Vec<String>, Duration)>>,
    }

    impl Fake {
        fn answering(replies: Vec<HelperOutput>) -> Arc<Fake> {
            Arc::new(Fake {
                replies: Mutex::new(replies.into()),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<(Vec<String>, Duration)> {
            locked(&self.calls).clone()
        }
    }

    impl HelperRun for Fake {
        fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
            locked(&self.calls).push((argv, timeout));
            locked(&self.replies).pop_front().unwrap_or_default()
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

    fn ctx_with(fake: &Arc<Fake>, clock: &Arc<VirtualClock>) -> HelperCtx {
        let mut ctx = helper_ctx_with(
            ScriptedSpawner::new(),
            clock.clone(),
            RecordingFrontend::new(),
            RecordingOpener::new(),
            Path::new("/gamelib-steambridge-test/state"),
        );
        ctx.helper_run = fake.clone();
        ctx
    }

    fn ctx_over(replies: Vec<HelperOutput>) -> (HelperCtx, Arc<Fake>, Arc<VirtualClock>) {
        let fake = Fake::answering(replies);
        let clock = VirtualClock::new(0);
        (ctx_with(&fake, &clock), fake, clock)
    }

    #[test]
    fn the_playing_verdict_reads_from_a_signed_in_steam_and_names_the_app() {
        let (ctx, fake, _) = ctx_over(vec![out(PLAYING)]);
        let verdict = read_other_session(&ctx);
        assert_eq!(
            verdict,
            OtherSessionVerdict::Playing {
                other_app_id: Some(570)
            }
        );
        assert!(verdict.is_playing());
        let calls = fake.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0].0,
            vec![
                HELPER_PATH.to_string(),
                "--steam-playing-session".to_string()
            ]
        );
        assert_eq!(calls[0].1, Duration::from_millis(10_000));
    }

    #[test]
    fn the_verdict_json_has_the_ts_shape() {
        assert_eq!(
            OtherSessionVerdict::Playing {
                other_app_id: Some(570)
            }
            .to_json(),
            json!({ "kind": "playing", "otherAppId": 570 })
        );
        assert_eq!(
            OtherSessionVerdict::Playing { other_app_id: None }.to_json(),
            json!({ "kind": "playing", "otherAppId": null })
        );
        assert_eq!(
            OtherSessionVerdict::Clear.to_json(),
            json!({ "kind": "clear" })
        );
        assert_eq!(
            OtherSessionVerdict::unknown("signed-out").to_json(),
            json!({ "kind": "unknown", "reason": "signed-out" })
        );
    }

    #[test]
    fn an_unaskable_helper_answers_unknown_and_runs_nothing() {
        let (mut ctx, fake, _) = ctx_over(vec![]);
        ctx.platform = "linux";
        assert_eq!(
            read_other_session(&ctx),
            OtherSessionVerdict::unknown("unsupported-platform")
        );
        ctx.other_session_check_enabled = Arc::new(|| false);
        assert_eq!(
            read_other_session(&ctx),
            OtherSessionVerdict::unknown("disabled"),
            "disabled outranks the platform"
        );
        ctx.other_session_check_enabled = Arc::new(|| true);
        ctx.platform = "darwin";
        ctx.helper_path = None;
        assert_eq!(
            read_other_session(&ctx),
            OtherSessionVerdict::unknown("helper-missing")
        );
        ctx.platform = "win32";
        assert_eq!(unaskable_reason(&ctx), Some("unsupported-platform"));
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_read_that_cannot_decide_fails_open_to_unknown() {
        let cases: Vec<(HelperOutput, &str)> = vec![
            (out("{\"result\":\"error\"}\n"), "helper-failed"),
            (out("42\n"), "helper-failed"),
            (out("[1]\n"), "helper-failed"),
            (out(""), "helper-failed"),
            (out("\n  \n\n"), "helper-failed"),
            (
                out("{\"result\":\"ok\",\"loggedOn\":1}\nsteam: not a json line\n"),
                "helper-failed",
            ),
            (
                out("{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":null}\n"),
                "helper-failed",
            ),
            (out(SIGNED_OUT), "signed-out"),
            (
                out("{\"result\":\"unavailable\",\"reason\":\"no-steamclient\"}\n"),
                "no-steamclient",
            ),
            (
                HelperOutput {
                    stdout: PLAYING.to_string(),
                    stderr: String::new(),
                    code: None,
                },
                "helper-failed",
            ),
        ];
        for (reply, reason) in cases {
            let (ctx, _, _) = ctx_over(vec![reply.clone()]);
            assert_eq!(
                read_other_session(&ctx),
                OtherSessionVerdict::unknown(reason),
                "stdout {:?} code {:?}",
                reply.stdout,
                reply.code
            );
        }
    }

    #[test]
    fn a_playing_answer_with_no_app_names_none() {
        let (ctx, _, _) = ctx_over(vec![out(
            "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":0}\n",
        )]);
        assert_eq!(
            read_other_session(&ctx),
            OtherSessionVerdict::Playing { other_app_id: None }
        );
    }

    #[test]
    fn a_log_line_carries_only_the_last_300_characters_of_stderr() {
        capture_logs();
        let (ctx, _, _) = ctx_over(vec![HelperOutput {
            stdout: String::new(),
            stderr: format!("  {}{}  ", "A".repeat(200), "B".repeat(300)),
            code: Some(1),
        }]);
        assert_eq!(
            read_other_session(&ctx),
            OtherSessionVerdict::unknown("helper-failed")
        );
        let lines = captured_containing("Steam other-session check: helper-failed (exit 1");
        assert!(!lines.is_empty());
        let (level, line) = lines.last().expect("a line");
        assert_eq!(*level, log::Level::Warn);
        assert!(
            line.ends_with(&format!(" (stderr: {})", "B".repeat(300))),
            "{line}"
        );
        assert!(!line.contains('A'), "the raw stream is never logged");
    }

    #[test]
    fn the_tail_cuts_by_characters_not_bytes() {
        let wide = "é".repeat(400);
        let tail = stderr_tail(&wide);
        assert_eq!(tail.chars().count(), 300);
        assert_eq!(stderr_tail("  short  "), "short");
        assert_eq!(stderr_tail("   "), "");
    }

    #[test]
    fn a_signed_out_reading_then_clear_settles_and_reads_again() {
        let (ctx, fake, clock) = ctx_over(vec![out(SIGNED_OUT), out(CLEAR), out(CLEAR)]);
        let mut guard = LaunchGuard::new("9100010");
        assert_eq!(
            guard.check(&ctx),
            OtherSessionVerdict::unknown("signed-out")
        );
        assert!(clock.slept().is_empty());
        assert_eq!(guard.check(&ctx), OtherSessionVerdict::Clear);
        assert_eq!(clock.slept(), vec![2_000]);
        assert_eq!(clock.now_ms(), 2_000);
        assert_eq!(
            fake.calls().len(),
            3,
            "the clear after sign-out is read twice"
        );
        // The settle is spent: a later clear pays nothing.
        locked(&fake.replies).push_back(out(CLEAR));
        assert_eq!(guard.check(&ctx), OtherSessionVerdict::Clear);
        assert_eq!(clock.slept(), vec![2_000]);
    }

    #[test]
    fn launch_guard_is_a_fresh_guard_per_call() {
        let (ctx, _, clock) = ctx_over(vec![out(SIGNED_OUT), out(CLEAR), out(CLEAR), out(CLEAR)]);
        let mut first = launch_guard("9100016");
        let _ = first.check(&ctx);
        // A second launch's guard has not seen the signed-out reading: no settle.
        let mut second = launch_guard("9100016");
        assert_eq!(second.check(&ctx), OtherSessionVerdict::Clear);
        assert!(clock.slept().is_empty());
        assert_eq!(first.check(&ctx), OtherSessionVerdict::Clear);
        assert_eq!(clock.slept(), vec![2_000]);
    }

    #[test]
    fn a_launch_that_never_saw_signed_out_pays_nothing() {
        let (ctx, fake, clock) = ctx_over(vec![out(CLEAR)]);
        let mut guard = LaunchGuard::new("9100011");
        assert_eq!(guard.check(&ctx), OtherSessionVerdict::Clear);
        assert!(clock.slept().is_empty());
        assert_eq!(fake.calls().len(), 1);
    }

    #[test]
    fn the_second_reading_after_the_settle_is_the_one_that_counts() {
        let (ctx, _, _) = ctx_over(vec![out(SIGNED_OUT), out(CLEAR), out(PLAYING)]);
        let mut guard = LaunchGuard::new("9100012");
        let _ = guard.check(&ctx);
        assert!(guard.check(&ctx).is_playing());
    }

    #[test]
    fn a_shutdown_during_the_settle_ends_the_check_without_a_second_read() {
        let (ctx, fake, clock) = ctx_over(vec![out(SIGNED_OUT), out(CLEAR), out(CLEAR)]);
        let mut guard = LaunchGuard::new("9100013");
        let _ = guard.check(&ctx);
        clock.begin_shutdown();
        assert_eq!(
            guard.check(&ctx),
            OtherSessionVerdict::unknown("shutting-down")
        );
        assert_eq!(fake.calls().len(), 2);
    }

    #[test]
    fn a_repeated_unknown_reason_logs_once_and_a_playing_answer_logs_every_time() {
        capture_logs();
        let (ctx, _, _) = ctx_over(vec![
            out(SIGNED_OUT),
            out(SIGNED_OUT),
            out("{\"result\":\"error\"}\n"),
            out(PLAYING),
            out(PLAYING),
        ]);
        let mut guard = LaunchGuard::new("9100014");
        for _ in 0..5 {
            let _ = guard.check(&ctx);
        }
        assert_eq!(
            captured_containing("appId 9100014 other-session check gave no answer (signed-out)")
                .len(),
            1
        );
        assert_eq!(
            captured_containing("appId 9100014 other-session check gave no answer (helper-failed)")
                .len(),
            1
        );
        assert_eq!(
            captured_containing("appId 9100014 not starting a bridged session").len(),
            2
        );
    }

    #[test]
    fn the_guard_only_reads_and_never_kicks() {
        let (ctx, fake, _) = ctx_over(vec![out(PLAYING), out(SIGNED_OUT), out(CLEAR)]);
        let mut guard = LaunchGuard::new("9100015");
        for _ in 0..3 {
            let _ = guard.check(&ctx);
        }
        for (argv, _) in fake.calls() {
            assert_eq!(argv[1], "--steam-playing-session");
        }
    }

    #[test]
    fn the_kick_runs_the_guarded_subcommand_with_its_wait_and_bound() {
        let (ctx, fake, _) = ctx_over(vec![out(
            "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":1,\"returned\":1,\"callMs\":0,\"stillPlaying\":0,\"waitMs\":510,\"cleared\":1}\n",
        )]);
        assert_eq!(kick_other_session(&ctx), Ok(KickResult::Cleared));
        let calls = fake.calls();
        assert_eq!(
            calls[0].0,
            vec![
                HELPER_PATH.to_string(),
                "--steam-kick-other-session".to_string(),
                "--wait".to_string(),
                "8".to_string()
            ]
        );
        assert_eq!(calls[0].1, Duration::from_millis(15_000));
    }

    #[test]
    fn the_kick_outcomes() {
        let nobody = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":0,\"otherAppId\":0,\"kicked\":0,\"reason\":\"nobody-playing\"}\n";
        let declined = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":0,\"reason\":\"method-unverified\"}\n";
        let still = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":1,\"returned\":1,\"cleared\":0}\n";
        let no_cleared = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":1,\"returned\":1}\n";
        let cases: Vec<(&str, Result<KickResult, String>)> = vec![
            (nobody, Ok(KickResult::AlreadyClear)),
            (declined, Err("helper-failed".into())),
            (still, Err("still-playing".into())),
            (no_cleared, Err("helper-failed".into())),
            (SIGNED_OUT, Err("signed-out".into())),
            (
                "{\"result\":\"unavailable\",\"reason\":\"method-unverified\"}\n",
                Err("method-unverified".into()),
            ),
            ("{\"result\":\"error\"}\n", Err("helper-failed".into())),
            ("", Err("helper-failed".into())),
        ];
        for (stdout, expected) in cases {
            let (ctx, _, _) = ctx_over(vec![out(stdout)]);
            assert_eq!(kick_other_session(&ctx), expected, "{stdout}");
        }
    }

    #[test]
    fn a_kick_that_cannot_be_asked_fails_with_the_reason_and_runs_nothing() {
        let (mut ctx, fake, _) = ctx_over(vec![]);
        ctx.other_session_check_enabled = Arc::new(|| false);
        assert_eq!(kick_other_session(&ctx), Err("disabled".to_string()));
        ctx.other_session_check_enabled = Arc::new(|| true);
        ctx.platform = "win32";
        assert_eq!(
            kick_other_session(&ctx),
            Err("unsupported-platform".to_string())
        );
        ctx.platform = "darwin";
        ctx.helper_path = None;
        assert_eq!(kick_other_session(&ctx), Err("helper-missing".to_string()));
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn a_kick_with_no_result_line_logs_a_bounded_tail() {
        capture_logs();
        let (ctx, _, _) = ctx_over(vec![HelperOutput {
            stdout: String::new(),
            stderr: format!("{}{}", "Z".repeat(500), "steam went away"),
            code: Some(1),
        }]);
        assert_eq!(kick_other_session(&ctx), Err("helper-failed".to_string()));
        let lines = captured_containing("(helper-failed) (exit 1, no result line; stderr: ZZ");
        let (_, line) = lines.last().expect("the kick logged its failure");
        assert!(line.ends_with("steam went away)"), "{line}");
        let tail = line
            .split("stderr: ")
            .nth(1)
            .expect("a tail")
            .trim_end_matches(')');
        assert_eq!(tail.chars().count(), 300);
    }

    #[test]
    fn play_here_answers_false_for_a_bad_app_id_and_runs_nothing() {
        let (ctx, fake, _) = ctx_over(vec![]);
        for bad in ["12345678901", "", "12a", "-1", " 12", "١٢٣", "1\n"] {
            assert!(!play_here(&ctx, bad), "{bad:?}");
        }
        assert!(!play_here_value(&ctx, &json!(3205720)));
        assert!(!play_here_value(&ctx, &Value::Null));
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn play_here_is_the_kick_for_a_valid_app_id() {
        let cleared = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":1,\"returned\":1,\"waitMs\":510,\"cleared\":1}\n";
        let still = "{\"result\":\"ok\",\"loggedOn\":1,\"otherSessionPlaying\":1,\"otherAppId\":570,\"kicked\":1,\"returned\":1,\"waitMs\":8000,\"cleared\":0}\n";
        let (ctx, fake, _) = ctx_over(vec![out(cleared), out(still), out(cleared), out(cleared)]);
        assert!(play_here(&ctx, "3205720"));
        assert!(!play_here(&ctx, "3205720"));
        assert!(play_here(&ctx, "1234567890"));
        assert!(play_here_value(&ctx, &json!("3205720")));
        assert_eq!(fake.calls().len(), 4);
    }

    #[test]
    fn a_js_number_prints_without_a_trailing_fraction() {
        assert_eq!(js_number(&json!(510)).as_deref(), Some("510"));
        assert_eq!(js_number(&json!(510.0)).as_deref(), Some("510"));
        assert_eq!(js_number(&json!(510.5)).as_deref(), Some("510.5"));
        assert_eq!(js_number(&json!("510")), None);
    }

    #[test]
    fn the_helper_path_is_the_one_the_context_names() {
        let _ = PathBuf::from(HELPER_PATH);
        let (ctx, _, _) = ctx_over(vec![]);
        assert_eq!(askable(&ctx), Ok(Path::new(HELPER_PATH)));
    }
}
