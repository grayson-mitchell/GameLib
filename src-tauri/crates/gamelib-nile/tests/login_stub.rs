//! Nile sign-in, sign-out and the probe end to end through the production runner seam against `gamelib-nile-stub`
//! (92.2-16, D-13, T-92.2-34, T-92.2-35): what `golden/auth` cannot reach because its runner is scripted, and what no
//! recording holds.
//!
//! - no register value (the one-time code, the verifier, the serial, the client id) and no login-data secret reaches any
//!   log line, on a sign-in that works, on one nile refuses, and on one whose refusal echoes all four (T-92.2-34);
//! - an ERROR-level line on a run that exits 0 fails the sign-in even beside the success line (T-92.2-35);
//! - a stale session (`You are already logged in`) is signed out and asked again once, and a session that stays in the
//!   way ends as the fixed `nile_login_data:stale-session` (the carry-forward of the `amazon-sign-in-dead-end` todo);
//! - a sign-out whose nile cannot run still clears the account;
//! - the probe op answers `{ outcome, epoch }` through the real runner and sends no frame (92.3-02, delta
//!   `nile-probe-answers-only`);
//! - a sign-in leaves `nileConfigStore.userData` holding exactly `{ name, user_id }`, a sign-out removes it, and a context
//!   opened later on the same profile reads the account signed in (92.3-02, delta
//!   `nile-user-data-stores-name-and-user-id-only`, T-92.3-05); an account read writes nothing, and drops the copy when the
//!   file holds no account;
//! - a damaged account file reads signed out, is removed before a new sign-in asks nile (which crashes on it), and a file
//!   that merely cannot be read is never removed.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_nile::auth::epoch;
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::dispatch;
use gamelib_nile::library::stores;
use gamelib_nile::runner::{CallRunnerSeam, NileRunner, SeamFuture};
use serde_json::{json, Value};

/// A one-time code, verifier, serial and client id nothing may log.
const CODE: &str = "planted-code-5c1e9a";
const VERIFIER: &str = "planted-verifier-71b3d0";
const SERIAL: &str = "planted-serial-0a44f2";
const CLIENT_ID: &str = "planted-client-93de68";
const URL_SECRET: &str = "planted-challenge-b27c";

/// Where nile keeps the encrypted token: the lowercase md5 hex of the user id, then `.enc`. This is
/// `md5("synthetic-user")`.
const TOKEN_FILE: &str = "5a2d80ca57ea2ebdfb8b521cbba19dd5.enc";

#[derive(Default)]
struct Frames {
    sent: Mutex<Vec<Value>>,
}

impl EngineUi for Frames {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.sent.lock().unwrap().push(json!([
            channel,
            args.first().cloned().unwrap_or(Value::Null)
        ]));
    }
}

fn frame(kind: &str) -> Value {
    json!(["nileSignInChanged", { "kind": kind }])
}

fn observed() -> (Rig, Arc<RecordingLog>, Arc<Frames>) {
    let frames = Arc::new(Frames::default());
    let ui: Arc<dyn EngineUi> = frames.clone();
    let (rig, log) = Rig::observed(ui);
    (rig, log, frames)
}

fn register_args() -> Value {
    json!({ "code": CODE, "code_verifier": VERIFIER, "serial": SERIAL, "client_id": CLIENT_ID })
}

fn write_user(rig: &Rig) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(
        &rig.ctx.paths.user_json,
        r#"{"user_id":"synthetic-user","name":"Synthetic User"}"#,
    )
    .unwrap();
    std::fs::write(rig.ctx.paths.nile_config.join(TOKEN_FILE), "never read").unwrap();
}

fn remove_token(rig: &Rig) {
    std::fs::remove_file(rig.ctx.paths.nile_config.join(TOKEN_FILE)).unwrap();
}

fn user_file_exists(rig: &Rig) -> bool {
    rig.ctx.paths.user_json.exists()
}

fn login_data_json() -> String {
    json!({
        "url": format!("https://example.invalid/ap/signin?challenge={URL_SECRET}"),
        "client_id": CLIENT_ID,
        "code_verifier": VERIFIER,
        "serial": SERIAL,
    })
    .to_string()
}

/// No log line holds any of the planted values.
fn assert_nothing_leaks(log: &RecordingLog) {
    for line in log.all() {
        for secret in [CODE, VERIFIER, SERIAL, CLIENT_ID, URL_SECRET] {
            assert!(
                !line.contains(secret),
                "a log line holds `{secret}`: {line}"
            );
        }
    }
}

fn script(rig: &Rig, name: &str, stdout: &str, stderr: &str, code: i64) -> std::path::PathBuf {
    scripted(rig.tmp.path(), name, stdout, stderr, code)
}

async fn op(rig: &Rig, name: &str, args: Vec<Value>, script: &Path) -> Result<Value, String> {
    let mut all = args;
    all.push(rig.host(script));
    dispatch(name, &all, &rig.ctx).await
}

#[tokio::test]
async fn a_register_that_works_signs_in_and_leaks_nothing() {
    let (rig, log, frames) = observed();
    write_user(&rig);
    let ok = script(
        &rig,
        "register-ok",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with synthetic-device",
        0,
    );

    let answer = op(&rig, "nile_login", vec![register_args()], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        answer,
        json!({ "status": "done", "user": { "name": "Synthetic User", "user_id": "synthetic-user" } })
    );
    // The stub saw the register argv with the four values the window produced.
    assert_eq!(
        rig.recorded()["argv"],
        json!([
            "register",
            "--code",
            CODE,
            "--code-verifier",
            VERIFIER,
            "--serial",
            SERIAL,
            "--client-id",
            CLIENT_ID
        ])
    );
    assert!(log
        .all()
        .iter()
        .any(|line| line.contains("Authentication successful")));
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedIn")]);
    assert_eq!(epoch(&rig.ctx), 1);
    assert_nothing_leaks(&log);
}

/// 92.3-18 (T-92.3-64): the register data is logged as the two lengths and two presence flags, never a value. This is the
/// guarantee the deleted TypeScript `nileCredentialRedaction.test.ts` named ("the redacted register-data log carries code_len
/// and code_verifier_len instead of the raw values"), held here by the production runner seam: the line exists (so the
/// no-leak scan below is not vacuous) and carries the planted values' lengths. The other two guarantees of that file are held by
/// `a_register_that_works_signs_in_and_leaks_nothing` and `a_refusal_that_echoes_every_value_is_a_failure_and_leaks_nothing`
/// (no raw code or verifier in any line) and `login_data_is_answered_and_only_its_host_and_lengths_are_logged` (the login data
/// as the URL host, never the URL).
#[tokio::test]
async fn the_register_data_is_logged_as_lengths_and_presence_never_a_value() {
    let (rig, log, _frames) = observed();
    write_user(&rig);
    let ok = script(
        &rig,
        "register-lengths",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with synthetic-device",
        0,
    );

    op(&rig, "nile_login", vec![register_args()], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let lines = log.all();
    let line = lines
        .iter()
        .find(|line| line.contains("Got register data (redacted)"))
        .unwrap_or_else(|| panic!("no redacted register-data line in {lines:?}"));
    assert!(
        line.contains(&format!("\"code_len\": {}", CODE.len())),
        "{line}"
    );
    assert!(
        line.contains(&format!("\"code_verifier_len\": {}", VERIFIER.len())),
        "{line}"
    );
    assert!(line.contains("\"serial_present\": true"), "{line}");
    assert!(line.contains("\"client_id_present\": true"), "{line}");
    assert_nothing_leaks(&log);
}

#[tokio::test]
async fn a_refusal_that_echoes_every_value_is_a_failure_and_leaks_nothing() {
    let (rig, log, frames) = observed();
    write_user(&rig);
    let echo = format!(
        "ERROR [AUTH_MANAGER]:\tthe code {CODE} with {VERIFIER} on {SERIAL} for {CLIENT_ID} was refused"
    );
    let refused = script(&rig, "register-refused", "", &echo, 0);

    let answer = op(&rig, "nile_login", vec![register_args()], &refused)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, json!({ "status": "failed" }));
    let all = log.all();
    let failure = all
        .iter()
        .find(|line| line.contains("Authentication failed"))
        .expect("the refusal is logged");
    assert!(failure.contains("<redacted>"), "{failure}");
    assert!(frames.sent.lock().unwrap().is_empty());
    assert_eq!(epoch(&rig.ctx), 0);
    assert_nothing_leaks(&log);
}

/// T-92.2-35: the success line beside an ERROR-level line is not a proven sign-in.
#[tokio::test]
async fn an_error_line_beside_the_success_line_fails_the_sign_in() {
    let (rig, log, frames) = observed();
    write_user(&rig);
    let both = script(
        &rig,
        "register-both",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with x\nERROR [AUTH_MANAGER]:\tsomething went wrong afterwards",
        0,
    );

    let answer = op(&rig, "nile_login", vec![register_args()], &both)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, json!({ "status": "failed" }));
    assert!(frames.sent.lock().unwrap().is_empty());
    assert_eq!(epoch(&rig.ctx), 0);
    assert!(!log
        .all()
        .iter()
        .any(|line| line.contains("Authentication successful")));
}

#[tokio::test]
async fn login_data_is_answered_and_only_its_host_and_lengths_are_logged() {
    let (rig, log, _frames) = observed();
    let printed = script(&rig, "login-data", &login_data_json(), "", 0);

    let answer = op(&rig, "nile_login_data", vec![], &printed)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer["code_verifier"], json!(VERIFIER));
    assert_eq!(
        rig.recorded()["argv"],
        json!(["auth", "--login", "--non-interactive"])
    );
    assert!(log
        .all()
        .iter()
        .any(|line| line.contains("Register data received (redacted)")
            && line.contains("\"url_host\": \"example.invalid\"")));
    assert_nothing_leaks(&log);
}

#[tokio::test]
async fn login_data_failures_are_fixed_words() {
    let (rig, log, _frames) = observed();
    // Exits non-zero.
    let crashed = script(&rig, "crashed", "", "boom", 1);
    assert_eq!(
        op(&rig, "nile_login_data", vec![], &crashed).await,
        Err("nile_login_data:run-failed".to_string())
    );
    // Exits 0 and prints something else.
    let junk = script(&rig, "junk", &format!("not json {VERIFIER}"), "", 0);
    assert_eq!(
        op(&rig, "nile_login_data", vec![], &junk).await,
        Err("nile_login_data:not-login-data".to_string())
    );
    assert_nothing_leaks(&log);

    // No nile binary at all.
    let rig = Rig::without_binary();
    let any = script(&rig, "any", "", "", 0);
    assert_eq!(
        op(&rig, "nile_login_data", vec![], &any).await,
        Err("nile_login_data:not-run".to_string())
    );
}

/// The carry-forward of the `amazon-sign-in-dead-end` todo, against the real runner: nile says a session is stored and
/// prints nothing, the stored account is signed out, nile is asked again; here the stub says the same again, so the
/// answer is the fixed `stale-session` and the account file is gone.
#[tokio::test]
async fn a_stored_session_in_the_way_is_signed_out_and_asked_again_once() {
    let (rig, log, frames) = observed();
    write_user(&rig);
    let stale = script(
        &rig,
        "already-logged-in",
        "",
        "ERROR [CLI]:\tYou are already logged in",
        0,
    );

    let answer = op(&rig, "nile_login_data", vec![], &stale).await;

    assert_eq!(answer, Err("nile_login_data:stale-session".to_string()));
    assert!(!user_file_exists(&rig), "the stale account file is removed");
    assert_eq!(rig.spawn_count(), 2, "nile is asked again, once");
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedOut")]);
    assert_eq!(epoch(&rig.ctx), 1);
    assert_nothing_leaks(&log);
}

/// 92.3 WR-05: the stale-session sign-out takes the app's account copy with the account file. A user who then abandons the new
/// sign-in restarts to an Amazon that reads signed out, not one whose `userData` still says signed in with no account behind it.
#[tokio::test]
async fn a_stale_session_sign_out_removes_the_stored_account_copy_too() {
    let (rig, _log, _frames) = observed();
    write_user(&rig);
    seed_copy(&rig.ctx);
    let stale = script(
        &rig,
        "already-logged-in-copy",
        "",
        "ERROR [CLI]:\tYou are already logged in",
        0,
    );

    let answer = op(&rig, "nile_login_data", vec![], &stale).await;

    assert_eq!(answer, Err("nile_login_data:stale-session".to_string()));
    assert!(!user_file_exists(&rig));
    assert_eq!(
        stored_copy(&rig.ctx),
        Value::Null,
        "the copy goes with the file"
    );
    let later = restarted(&rig);
    assert_eq!(stored_copy(&later), Value::Null);
    assert_eq!(
        dispatch("nile_is_logged_in", &[], &later).await,
        Ok(json!(false))
    );
}

/// Sign-out when nile cannot decrypt its token: the run fails with a traceback and the account file stays behind. It is
/// removed, so the user can sign in again.
#[tokio::test]
async fn a_sign_out_whose_nile_crashes_still_clears_the_account_file() {
    let (rig, _log, frames) = observed();
    write_user(&rig);
    let traceback = script(
        &rig,
        "logout-crash",
        "",
        "Traceback (most recent call last):\n  File \"nile/api/authorization.py\", line 171, in is_token_expired\nValueError: Padding is incorrect.\n",
        1,
    );

    let answer = op(&rig, "nile_logout", vec![], &traceback)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, Value::Null);
    assert!(!user_file_exists(&rig));
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedOut")]);
    assert_eq!(epoch(&rig.ctx), 1);
}

/// Delta `nile-logout-cleanup-runs-after-a-run-that-could-not-start`.
#[tokio::test]
async fn a_sign_out_whose_nile_cannot_start_still_signs_out() {
    let (frames, ui) = {
        let frames = Arc::new(Frames::default());
        let ui: Arc<dyn EngineUi> = frames.clone();
        (frames, ui)
    };
    // Built like `Rig::without_binary` but with a UI and a recording log.
    let (rig, log) = Rig::observed_without_binary(ui);
    write_user(&rig);
    let any = script(&rig, "any", "", "", 0);

    let answer = op(&rig, "nile_logout", vec![], &any)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, Value::Null);
    assert!(!user_file_exists(&rig));
    assert_eq!(rig.spawn_count(), 0);
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedOut")]);
    assert!(log
        .all()
        .iter()
        .any(|line| line.contains("Failed to logout: nile could not run")));
}

#[tokio::test]
async fn the_probe_op_answers_the_outcome_and_the_epoch_it_began_under() {
    let (rig, log, frames) = observed();
    let refused = script(
        &rig,
        "probe-refused",
        "",
        "Failed to refresh the token <Response [401]>",
        0,
    );

    let answer = op(&rig, "nile_probe_session", vec![], &refused)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, json!({ "outcome": "expired", "epoch": 0 }));
    assert_eq!(rig.recorded()["argv"], json!(["list-updates", "--json"]));
    // Delta `nile-probe-answers-only`: the answer is the only thing the probe delivers, no frame.
    assert!(frames.sent.lock().unwrap().is_empty());
    // The probe logs nothing of its own.
    assert!(!log
        .all()
        .iter()
        .any(|line| line.contains("Failed to refresh")));

    // The same nile, healthy: an empty list.
    let healthy = script(&rig, "probe-healthy", "[]", "", 0);
    assert_eq!(
        op(&rig, "nile_probe_session", vec![], &healthy).await,
        Ok(json!({ "outcome": "healthy", "epoch": 0 }))
    );
}

/// The production runner, with a sign-in landing as the run starts (the epoch moves while the probe is in flight).
struct Overtaking {
    inner: CallRunnerSeam,
    ctx: Mutex<Option<NileCtx>>,
}

impl NileRunner for Overtaking {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let ctx = self.ctx.lock().unwrap().clone();
            if let Some(ctx) = ctx {
                gamelib_nile::auth::bump_epoch_for_test(&ctx);
            }
            self.inner.run(args, host, sink).await
        })
    }
}

/// Delta `nile-probe-answers-only`: a probe a sign-in overtook still answers the epoch it began under (the shell's pass
/// discards it), and sends no frame.
#[tokio::test]
async fn a_probe_a_sign_in_overtook_answers_its_own_epoch_and_sends_no_frame() {
    let (rig, _log, frames) = observed();
    let refused = script(
        &rig,
        "probe-refused",
        "",
        "Failed to refresh the token <Response [401]>",
        0,
    );
    let runner = Arc::new(Overtaking {
        inner: CallRunnerSeam::new(rig.ctx.launch.clone()),
        ctx: Mutex::new(None),
    });
    let ctx = rig.ctx.clone().with_runner(runner.clone());
    *runner.ctx.lock().unwrap() = Some(ctx.clone());

    let answer = dispatch("nile_probe_session", &[rig.host(&refused)], &ctx).await;

    assert_eq!(answer, Ok(json!({ "outcome": "expired", "epoch": 0 })));
    assert_eq!(epoch(&ctx), 1);
    assert!(frames.sent.lock().unwrap().is_empty());
}

/// The undecryptable token, as the real nile prints it, through the real runner: `expired`, so the user is offered a
/// new sign-in (delta `nile-probe-undecryptable-token-is-expired`).
#[tokio::test]
async fn the_probe_op_calls_an_undecryptable_token_expired() {
    let rig = Rig::new();
    let crashed = script(
        &rig,
        "probe-padding",
        "",
        "Traceback (most recent call last):\n  File \"cli.py\", line 1, in <module>\n  File \"nile/api/authorization.py\", line 171, in is_token_expired\nValueError: Padding is incorrect.\n",
        1,
    );
    assert_eq!(
        op(&rig, "nile_probe_session", vec![], &crashed).await,
        Ok(json!({ "outcome": "expired", "epoch": 0 }))
    );
    // A crash that is not the padding error stays unknown.
    let other = script(
        &rig,
        "probe-other",
        "",
        "Traceback (most recent call last):\nKeyError: 'x'\n",
        1,
    );
    assert_eq!(
        op(&rig, "nile_probe_session", vec![], &other).await,
        Ok(json!({ "outcome": "unknown", "epoch": 0 }))
    );
}

/// A run that reaches no token: no Amazon game installed.
const NO_GAMES: &str = "INFO [CLI]:\t No games installed";
/// A crash of the kind a missing token file leads to (made-up frames).
const ATTRIBUTE_CRASH: &str = "Traceback (most recent call last):\n  File \"cli.py\", line 148, in handle_library\n  File \"nile/api/library.py\", line 1, in sync\nAttributeError: 'NoneType' object has no attribute 'get'\n";

/// Delta `nile-probe-missing-token-is-expired`: with no token file the account cannot work, so the probe says `expired`
/// whatever nile said. With the file there, each run answers what it always did.
#[tokio::test]
async fn the_probe_op_calls_an_account_with_no_token_file_expired() {
    for (name, stdout, stderr, code, with_token) in [
        ("token-no-games", "", NO_GAMES, 0, "unknown"),
        ("token-attribute-crash", "", ATTRIBUTE_CRASH, 1, "unknown"),
        ("token-clean", "[]", "", 0, "healthy"),
    ] {
        let (rig, log, frames) = observed();
        write_user(&rig);
        let run = script(&rig, name, stdout, stderr, code);
        assert_eq!(
            op(&rig, "nile_probe_session", vec![], &run).await,
            Ok(json!({ "outcome": with_token, "epoch": 0 })),
            "{name}"
        );

        remove_token(&rig);
        assert_eq!(
            op(&rig, "nile_probe_session", vec![], &run).await,
            Ok(json!({ "outcome": "expired", "epoch": 0 })),
            "{name}"
        );
        assert!(frames.sent.lock().unwrap().is_empty(), "{name}");
        for line in log.all() {
            for planted in ["synthetic-user", "Synthetic User", &TOKEN_FILE[..32]] {
                assert!(!line.contains(planted), "{name}: {line}");
            }
        }
    }
}

#[tokio::test]
async fn the_probe_leaves_an_account_it_cannot_judge_as_it_was() {
    let rig = Rig::new();
    let run = script(&rig, "no-account", "", NO_GAMES, 0);
    let unknown = Ok(json!({ "outcome": "unknown", "epoch": 0 }));
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();

    // No account file, a damaged one, one with no user id.
    assert_eq!(op(&rig, "nile_probe_session", vec![], &run).await, unknown);
    for body in ["stale", "{}", r#"{"name":"no id"}"#] {
        std::fs::write(&rig.ctx.paths.user_json, body).unwrap();
        assert_eq!(
            op(&rig, "nile_probe_session", vec![], &run).await,
            unknown,
            "{body}"
        );
    }

    // One that cannot be read.
    std::fs::remove_file(&rig.ctx.paths.user_json).unwrap();
    make_user_json_a_folder(&rig);
    assert_eq!(op(&rig, "nile_probe_session", vec![], &run).await, unknown);
}

/// Only "not found" means missing: a token file that cannot be looked at (here a link to itself) says nothing.
#[cfg(unix)]
#[tokio::test]
async fn a_token_file_that_cannot_be_looked_at_is_not_called_missing() {
    let rig = Rig::new();
    write_user(&rig);
    remove_token(&rig);
    let token = rig.ctx.paths.nile_config.join(TOKEN_FILE);
    std::os::unix::fs::symlink(&token, &token).unwrap();
    let run = script(&rig, "looped-token", "", NO_GAMES, 0);

    assert_eq!(
        op(&rig, "nile_probe_session", vec![], &run).await,
        Ok(json!({ "outcome": "unknown", "epoch": 0 }))
    );
}

/// A sign-in that lands during the sync makes the verdict stale, a missing token or not.
#[tokio::test]
async fn a_sync_a_sign_in_overtook_sends_no_missing_token_verdict() {
    let (rig, _log, frames) = observed();
    write_user(&rig);
    remove_token(&rig);
    let crashed = script(&rig, "overtaken-sync", "", ATTRIBUTE_CRASH, 1);
    let runner = Arc::new(Overtaking {
        inner: CallRunnerSeam::new(rig.ctx.launch.clone()),
        ctx: Mutex::new(None),
    });
    let ctx = rig.ctx.clone().with_runner(runner.clone());
    *runner.ctx.lock().unwrap() = Some(ctx.clone());

    dispatch("nile_refresh", &[rig.host(&crashed)], &ctx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(epoch(&ctx), 1);
    assert!(frames
        .sent
        .lock()
        .unwrap()
        .iter()
        .all(|sent| sent[0] != "nileSignInChanged"));
}

#[tokio::test]
async fn the_probe_without_a_binary_is_unknown_and_never_an_error() {
    let rig = Rig::without_binary();
    let any = script(&rig, "any", "", "", 0);
    assert_eq!(
        op(&rig, "nile_probe_session", vec![], &any).await,
        Ok(json!({ "outcome": "unknown", "epoch": 0 }))
    );
}

#[tokio::test]
async fn the_account_ops_read_current_user_json_and_nothing_else() {
    let rig = Rig::new();
    let unused = script(&rig, "unused", "", "", 0);
    let _ = unused;
    assert_eq!(
        dispatch("nile_is_logged_in", &[], &rig.ctx).await,
        Ok(json!(false))
    );
    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(Value::Null)
    );
    write_user(&rig);
    assert_eq!(
        dispatch("nile_is_logged_in", &[], &rig.ctx).await,
        Ok(json!(true))
    );
    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(json!({ "name": "Synthetic User", "user_id": "synthetic-user" }))
    );
    // A file with more in it answers the two fields only.
    std::fs::write(
        &rig.ctx.paths.user_json,
        r#"{"user_id":"u","name":"N","email":"someone@example.invalid","token":"t"}"#,
    )
    .unwrap();
    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(json!({ "name": "N", "user_id": "u" }))
    );
    // Arguments are refused with the fixed text.
    assert_eq!(
        dispatch(
            "nile_user_data",
            &[json!("/Users/someone/secret")],
            &rig.ctx
        )
        .await,
        Err("nile_user_data:bad-args".to_string())
    );
}

/// Stores the account copy as an earlier sign-in left it, with no sign-in behind it.
fn seed_copy(ctx: &NileCtx) {
    stores::config_store(ctx)
        .unwrap_or_else(|_| panic!("the config store did not open"))
        .set(
            stores::USER_DATA_KEY,
            gamelib_store::json::Json::from(
                json!({ "name": "Synthetic User", "user_id": "synthetic-user" }),
            ),
        )
        .unwrap();
}

/// A sign-in that works: `register` succeeds over the account file the test wrote, so the copy is stored by the real path.
async fn sign_in(rig: &Rig) {
    let ok = script(
        rig,
        "register-seed",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with synthetic-device",
        0,
    );
    op(rig, "nile_login", vec![register_args()], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

/// Makes `current_user.json` something that cannot be read as a file: a folder. An I/O error on every OS.
fn make_user_json_a_folder(rig: &Rig) {
    std::fs::create_dir_all(&rig.ctx.paths.user_json).unwrap();
}

/// What `nileConfigStore.userData` holds, as JSON (`null` when the key is absent).
fn stored_copy(ctx: &NileCtx) -> Value {
    stores::config_store(ctx)
        .unwrap_or_else(|_| panic!("the config store did not open"))
        .get(stores::USER_DATA_KEY)
        .map_or(Value::Null, |copy| copy.to_value())
}

/// A second context over the same profile, as a restarted GameLib would open one.
fn restarted(rig: &Rig) -> NileCtx {
    let root = rig.home.root();
    NileCtx::new(
        common::launch_ctx(root, Shutdown::new(), None),
        NilePaths::derive(root, root, &root.join("tools")),
        Platform::Linux,
    )
}

/// Delta `nile-user-data-stores-name-and-user-id-only`: a sign-in writes the two-field copy, and a context opened on the
/// same profile afterwards reads the account signed in.
#[tokio::test]
async fn a_sign_in_stores_the_two_field_account_copy_and_a_restart_reads_it() {
    let (rig, log, _frames) = observed();
    write_user(&rig);
    assert_eq!(stored_copy(&rig.ctx), Value::Null);
    let ok = script(
        &rig,
        "register-ok",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with synthetic-device",
        0,
    );

    op(&rig, "nile_login", vec![register_args()], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let copy = json!({ "name": "Synthetic User", "user_id": "synthetic-user" });
    assert_eq!(stored_copy(&rig.ctx), copy);
    // No log line says anything of the copy.
    assert!(!log.all().iter().any(|line| line.contains("userData")));

    let later = restarted(&rig);
    assert_eq!(stored_copy(&later), copy);
    assert_eq!(
        dispatch("nile_is_logged_in", &[], &later).await,
        Ok(json!(true))
    );
    assert_eq!(dispatch("nile_user_data", &[], &later).await, Ok(copy));
}

/// T-92.3-05: a current_user.json with more in it (a token, an email) stores the two fields only, key and file.
#[tokio::test]
async fn the_account_copy_holds_no_token_email_or_other_field() {
    let (rig, _log, _frames) = observed();
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(
        &rig.ctx.paths.user_json,
        r#"{"user_id":"u","name":"N","email":"someone@example.invalid","token":"planted-token-8d21","extra":{"a":1}}"#,
    )
    .unwrap();

    // The copy is written by a sign-in, the one path that stores it.
    sign_in(&rig).await;

    assert_eq!(
        stored_copy(&rig.ctx),
        json!({ "name": "N", "user_id": "u" })
    );
    let config = rig
        .ctx
        .paths
        .user_data
        .join("nile_store")
        .join("config.json");
    let text = std::fs::read_to_string(config).unwrap();
    for planted in ["someone@example.invalid", "planted-token-8d21", "extra"] {
        assert!(
            !text.contains(planted),
            "the config store holds `{planted}`"
        );
    }
}

/// An account file that holds no account (missing, empty, damaged, `{}` or with no id) reads signed out and drops a stored
/// copy, so the app offers Sign in at the next start. The file is left as it is: a read never writes the account.
#[tokio::test]
async fn a_read_with_no_account_drops_the_copy_and_leaves_the_file() {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();

    // No file.
    seed_copy(&rig.ctx);
    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(Value::Null)
    );
    assert_eq!(stored_copy(&rig.ctx), Value::Null, "no file");

    let bodies: [&[u8]; 7] = [
        b"",
        b"stale",
        b"[]",
        b"\"text\"",
        &[0xff, 0xfe, 0x00],
        b"{}",
        br#"{"name":"no id"}"#,
    ];
    for body in bodies {
        std::fs::write(&rig.ctx.paths.user_json, body).unwrap();
        seed_copy(&rig.ctx);
        assert_eq!(
            dispatch("nile_user_data", &[], &rig.ctx).await,
            Ok(Value::Null),
            "{body:?}"
        );
        assert_eq!(stored_copy(&rig.ctx), Value::Null, "{body:?}");
        assert_eq!(
            std::fs::read(&rig.ctx.paths.user_json).unwrap(),
            body,
            "the file is left as it is: {body:?}"
        );
    }
}

/// A file that cannot be read says nothing of the account: the copy and the file stay, and the line is its own, not the
/// damaged one.
#[tokio::test]
async fn an_unreadable_account_file_keeps_the_copy_and_the_file() {
    let (rig, log, _frames) = observed();
    make_user_json_a_folder(&rig);
    seed_copy(&rig.ctx);

    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(Value::Null)
    );

    assert_ne!(stored_copy(&rig.ctx), Value::Null, "the copy stays");
    assert!(rig.ctx.paths.user_json.is_dir(), "the file stays");
    let lines = log.all();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("current_user.json could not be read")),
        "{lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("is not a JSON object")),
        "{lines:?}"
    );
}

/// IN-07: reading the account never writes it. A good account with no copy stored leaves none, so a read that overlaps a
/// sign-out cannot bring the name and id back.
#[tokio::test]
async fn a_read_of_a_good_account_writes_no_copy() {
    let rig = Rig::new();
    write_user(&rig);
    assert_eq!(stored_copy(&rig.ctx), Value::Null);

    assert_eq!(
        dispatch("nile_user_data", &[], &rig.ctx).await,
        Ok(json!({ "name": "Synthetic User", "user_id": "synthetic-user" }))
    );

    assert_eq!(stored_copy(&rig.ctx), Value::Null);
}

/// A new sign-in over a damaged account file: nile 1.2.0 crashes on such a file, so it is removed (with the copy) before
/// nile is asked, and the first run answers the login data.
#[tokio::test]
async fn login_data_over_a_damaged_account_file_removes_it_before_nile_runs() {
    let (rig, log, frames) = observed();
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(&rig.ctx.paths.user_json, "stale").unwrap();
    seed_copy(&rig.ctx);
    let printed = script(&rig, "login-data-damaged", &login_data_json(), "", 0);

    let answer = op(&rig, "nile_login_data", vec![], &printed)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer["code_verifier"], json!(VERIFIER));
    assert_eq!(rig.spawn_count(), 1, "nile ran once");
    assert!(!user_file_exists(&rig), "the damaged file is removed");
    assert_eq!(stored_copy(&rig.ctx), Value::Null);
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedOut")]);
    assert_eq!(epoch(&rig.ctx), 1);
    assert_nothing_leaks(&log);
}

/// A file that cannot be read is never removed: nile runs and fails with its own word, and the copy stays.
#[tokio::test]
async fn login_data_over_an_unreadable_account_file_removes_nothing() {
    let (rig, _log, frames) = observed();
    make_user_json_a_folder(&rig);
    seed_copy(&rig.ctx);
    let crashed = script(&rig, "login-data-unreadable", "", "boom", 1);

    let answer = op(&rig, "nile_login_data", vec![], &crashed).await;

    assert_eq!(answer, Err("nile_login_data:run-failed".to_string()));
    assert!(rig.ctx.paths.user_json.is_dir(), "nothing is removed");
    assert!(frames.sent.lock().unwrap().is_empty());
    assert_eq!(epoch(&rig.ctx), 0);
    assert_ne!(stored_copy(&rig.ctx), Value::Null, "the copy stays");
}

/// A sign-in whose copy cannot be saved still signs in, and one fixed line says so: no name, no id, no path.
#[tokio::test]
async fn a_sign_in_whose_copy_cannot_be_saved_still_signs_in_and_logs_one_fixed_line() {
    let (rig, log, frames) = observed();
    write_user(&rig);
    // A plain file where the `nile_store` folder goes: the config store cannot open.
    std::fs::create_dir_all(&rig.ctx.paths.user_data).unwrap();
    std::fs::write(rig.ctx.paths.user_data.join("nile_store"), "in the way").unwrap();
    let ok = script(
        &rig,
        "register-no-copy",
        "",
        "[AUTH_MANAGER]: Succesfully registered a device with synthetic-device",
        0,
    );

    let answer = op(&rig, "nile_login", vec![register_args()], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        answer,
        json!({ "status": "done", "user": { "name": "Synthetic User", "user_id": "synthetic-user" } })
    );
    assert_eq!(*frames.sent.lock().unwrap(), vec![frame("signedIn")]);
    let lines = log.all();
    let saves: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("Could not save the signed-in Amazon account"))
        .collect();
    assert_eq!(saves.len(), 1, "{lines:?}");
    let home = rig.home.root().to_string_lossy().to_string();
    for planted in ["Synthetic User", "synthetic-user", home.as_str()] {
        assert!(!saves[0].contains(planted), "{}", saves[0]);
    }
}

/// A sign-out removes the copy, so a restart after it reads signed out.
#[tokio::test]
async fn a_sign_out_removes_the_account_copy() {
    let (rig, _log, _frames) = observed();
    write_user(&rig);
    sign_in(&rig).await;
    assert_ne!(stored_copy(&rig.ctx), Value::Null);
    let ok = script(&rig, "logout-ok", "", "", 0);

    op(&rig, "nile_logout", vec![], &ok)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(stored_copy(&rig.ctx), Value::Null);
    let later = restarted(&rig);
    assert_eq!(
        dispatch("nile_is_logged_in", &[], &later).await,
        Ok(json!(false))
    );
    assert_eq!(stored_copy(&later), Value::Null);
}
