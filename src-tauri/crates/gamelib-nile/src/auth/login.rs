//! `NileUser.getLoginData` and `NileUser.login` (`nile/user.ts` 99-205) in Rust (92.2-16, D-13, T-92.2-34, T-92.2-35).
//!
//! **Login data.** `nile auth --login --non-interactive` prints the PKCE material the login window needs. One fetch is
//! in flight at a time (`NileRuntime.loginFlight`): a caller that arrives while it runs awaits its answer, and there is no
//! value cache, because the material is single-use. It is a credential, so only the URL's host, lengths and presence are
//! logged, as the TS did.
//!
//! **Register.** `nile register` prints on stderr. The sign-in succeeded only if that output holds nile's success line
//! (`[AUTH_MANAGER]: ... Succesfully registered a device`, spelled as nile spells it) and no ERROR-level line; a run that
//! exits 0 with an ERROR line is a failure (T-92.2-35). The state after a clean register is read from `current_user.json`,
//! never from the run's output, and a sign-in that wrote none is a failure. The line `Authentication successful` is the
//! contract the human UAT reads (H8).
//!
//! **Where Rust differs from the TS** (each a named delta in `golden/auth/deltas.json`, with its golden):
//!
//! - `nile-login-data-recovers-a-stale-session` (the carry-forward of the `amazon-sign-in-dead-end` todo): a damaged account
//!   file (empty, not UTF-8, not JSON, not an object) is removed, with its copy, before nile runs, because nile 1.2.0 exits 1
//!   with a traceback and prints nothing on one; a file that cannot be read is never removed. Otherwise nile answers
//!   `ERROR [CLI]: You are already logged in` on stderr, exits 0 and prints nothing on stdout whenever `current_user.json`
//!   exists, including when its token can no longer be decrypted (`ValueError: Padding is incorrect`, the real
//!   `auth-expired` capture). The TS did `JSON.parse('')` and threw `Unexpected end of JSON input`, so the user could never
//!   reach the login window. A new sign-in was asked for, so Rust treats the stored account as signed out: it removes
//!   `current_user.json`, moves the sign-in epoch, sends `signedOut`, and asks nile again, once;
//! - `nile-error-fixed-words`: a failure is a fixed `nile_login_data:<word>` and a logged line never quotes nile's output;
//! - the failure line of a refused register carries nile's own output with the four register values replaced (the TS
//!   logged it whole).

use std::sync::{Arc, OnceLock};

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use regex::Regex;
use serde::Serialize;

use super::frame::{send_sign_in_change, NileSignInChange};
use super::user::{self, NileUser};
use super::{bump_epoch, RegisterArgs};
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::parse::json::{parse_login_data, LoginData};
use crate::parse::lines::has_error_line;
use crate::runner::{run_nile, RunOptions};

/// nile's refusal of a second `auth --login` while `current_user.json` exists. Substring only: the prefix and its
/// whitespace are not pinned.
pub const NILE_ALREADY_LOGGED_IN_MARKER: &str = "You are already logged in";

/// Why the login data could not be had. The op's error text is `nile_login_data:<word>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginDataFailure {
    /// nile could not be started (no binary).
    NotRun,
    /// nile exited non-zero.
    RunFailed,
    /// nile exited 0 and printed something that is not the login data.
    NotLoginData,
    /// nile said a session is stored and Rust could not remove the stale account file.
    StaleSession,
}

impl LoginDataFailure {
    /// The fixed answer text: never nile's output, a path or a value.
    pub fn text(self) -> String {
        let word = match self {
            LoginDataFailure::NotRun => "not-run",
            LoginDataFailure::RunFailed => "run-failed",
            LoginDataFailure::NotLoginData => "not-login-data",
            LoginDataFailure::StaleSession => "stale-session",
        };
        format!("nile_login_data:{word}")
    }
}

fn log(ctx: &NileCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Nile, level, message);
}

/// JS `string.length`: UTF-16 code units.
fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// `new URL(url).host`, or `<unparseable>`: the authority without credentials, lower-cased, with a default port dropped.
fn url_host(url: &str) -> String {
    const UNPARSEABLE: &str = "<unparseable>";
    let Some((scheme, rest)) = url.split_once("://") else {
        return UNPARSEABLE.to_string();
    };
    let scheme_ok = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    if !scheme_ok || host.is_empty() {
        return UNPARSEABLE.to_string();
    }
    let host = host.to_ascii_lowercase();
    let default_port = match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => ":443",
        "http" | "ws" => ":80",
        _ => "",
    };
    match host.strip_suffix(default_port) {
        Some(bare) if !default_port.is_empty() => bare.to_string(),
        _ => host,
    }
}

/// `JSON.stringify(object, null, 2)` of four members (the shape the TS logger printed).
fn pretty(members: [(&str, String); 4]) -> String {
    let body: Vec<String> = members
        .iter()
        .map(|(key, value)| format!("  \"{key}\": {value}"))
        .collect();
    format!("{{\n{}\n}}", body.join(",\n"))
}

fn json_text(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// `redactNileLoginData`: the URL's host, the verifier's length and two presence flags. Never a value.
fn redacted_login_data(data: &LoginData) -> String {
    pretty([
        ("url_host", json_text(&url_host(&data.url))),
        (
            "code_verifier_len",
            utf16_len(&data.code_verifier).to_string(),
        ),
        ("serial_present", (!data.serial.is_empty()).to_string()),
        (
            "client_id_present",
            (!data.client_id.is_empty()).to_string(),
        ),
    ])
}

/// `redactNileRegisterData`: the lengths of the code and the verifier and two presence flags. Never a value.
fn redacted_register_data(data: &RegisterArgs) -> String {
    let [code, verifier, serial, client_id] = data.values();
    pretty([
        ("code_len", utf16_len(code).to_string()),
        ("code_verifier_len", utf16_len(verifier).to_string()),
        ("serial_present", (!serial.is_empty()).to_string()),
        ("client_id_present", (!client_id.is_empty()).to_string()),
    ])
}

/// What one `auth --login --non-interactive` run came to.
enum Attempt {
    Data(LoginData),
    /// nile says a session is stored and printed no login data.
    StoredSession,
    Failed(LoginDataFailure),
}

async fn attempt(ctx: &NileCtx, host: &RunnerHost) -> Attempt {
    let result = run_nile(
        ctx,
        &NileCommand::LoginData,
        RunOptions::default(),
        host,
        Arc::new(NullSink),
    )
    .await;
    let res = match result {
        Ok(res) => res,
        Err(_) => return Attempt::Failed(LoginDataFailure::NotRun),
    };
    if res.error.is_some() {
        return Attempt::Failed(LoginDataFailure::RunFailed);
    }
    match parse_login_data(&res.stdout) {
        Ok(data) => Attempt::Data(data),
        Err(_) => {
            let silent = res.stdout.trim().is_empty();
            if silent && res.stderr.contains(NILE_ALREADY_LOGGED_IN_MARKER) {
                Attempt::StoredSession
            } else {
                Attempt::Failed(LoginDataFailure::NotLoginData)
            }
        }
    }
}

/// The account was removed or replaced: the app's copy of it (`nileConfigStore.userData`, which the renderer reads as "signed in"
/// at start) goes, the epoch moves and the sign-in owner is told (`noteSignedOut('nile')`). 92.3 WR-05: the copy's removal lives
/// here, not only in `logout`, so the stale-session sign-out of [`fetch_login_data`] cannot leave a signed-in copy behind an
/// account file that is gone. A copy already removed is a no-op (nothing is written).
pub(crate) fn signed_out(ctx: &NileCtx) {
    // The lock covers the deletion only. Sign-out removes the account file before it calls this, so whichever of an
    // overlapping sign-in and sign-out takes the lock last leaves the right state.
    user::with_copy_locked(ctx, || {
        crate::library::stores::delete_config_key(ctx, crate::library::stores::USER_DATA_KEY)
    });
    bump_epoch(ctx);
    send_sign_in_change(ctx, NileSignInChange::SignedOut);
}

/// Removes the stored account file and signs the account out (the copy, the epoch, the frame). A file that cannot be
/// removed is the fixed `stale-session` and nothing else happens.
fn remove_account_and_sign_out(ctx: &NileCtx) -> Result<(), LoginDataFailure> {
    if user::remove_user_file(ctx).is_err() {
        log(
            ctx,
            Level::Error,
            "Nile sign-in: the stored account file could not be removed",
        );
        return Err(LoginDataFailure::StaleSession);
    }
    signed_out(ctx);
    Ok(())
}

/// One fetch: the run, and the recovery from a stored session that is in the way.
async fn fetch_login_data(ctx: &NileCtx, host: &RunnerHost) -> Result<LoginData, LoginDataFailure> {
    log(ctx, Level::Debug, "Getting login data from Nile");
    // nile 1.2.0 exits 1 with a traceback and prints nothing on a damaged account file, and the file stays on disk after
    // every crash, so a sign-in would end as `run-failed` for ever. The file is removed before nile runs. Only a file that
    // was read and is damaged: one that could not be read is never removed.
    if user::read_account(ctx) == user::Account::Damaged {
        log(
            ctx,
            Level::Warning,
            "Nile sign-in: the stored account file is damaged and is being removed",
        );
        remove_account_and_sign_out(ctx)?;
    }
    let data = match attempt(ctx, host).await {
        Attempt::Data(data) => data,
        Attempt::Failed(failure) => return Err(failure),
        Attempt::StoredSession => {
            // A new sign-in was asked for while nile holds a stored one: the stored account is signed out. Its token may be
            // one nile can no longer decrypt, so nothing is asked of it.
            log(
                ctx,
                Level::Warning,
                "Nile holds a stored sign-in that is in the way of a new one: signing it out",
            );
            remove_account_and_sign_out(ctx)?;
            match attempt(ctx, host).await {
                Attempt::Data(data) => data,
                Attempt::Failed(failure) => return Err(failure),
                Attempt::StoredSession => return Err(LoginDataFailure::StaleSession),
            }
        }
    };
    log(
        ctx,
        Level::Info,
        &format!(
            "Register data received (redacted): {}",
            redacted_login_data(&data)
        ),
    );
    Ok(data)
}

/// `NileUser.getLoginData`: the PKCE login data, one fetch in flight at a time.
pub async fn login_data(ctx: &NileCtx, host: &RunnerHost) -> Result<LoginData, LoginDataFailure> {
    let (cell, joined) = {
        let mut slot = ctx
            .auth()
            .login_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            Some(cell) => (Arc::clone(cell), true),
            None => {
                let cell = Arc::new(tokio::sync::OnceCell::new());
                *slot = Some(Arc::clone(&cell));
                (cell, false)
            }
        }
    };
    if joined {
        log(
            ctx,
            Level::Debug,
            "Getting login data from Nile: reusing an already in-flight fetch",
        );
    }
    let mine = Arc::clone(&cell);
    cell.get_or_init(|| async {
        let answer = fetch_login_data(ctx, host).await;
        // The flight is over before its answer is handed out, so a caller that arrives next fetches fresh data (a retry
        // after a failure, a second sign-in).
        let mut slot = ctx
            .auth()
            .login_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|held| Arc::ptr_eq(held, &mine)) {
            *slot = None;
        }
        answer
    })
    .await
    .clone()
}

/// `{ status: 'done' | 'failed' }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginStatus {
    Done,
    Failed,
}

/// What the TS answered: `status` and, for a completed sign-in, the account. `user` is absent where the TS had
/// `undefined`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginOutcome {
    pub status: LoginStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<NileUser>,
}

impl LoginOutcome {
    fn failed() -> LoginOutcome {
        LoginOutcome {
            status: LoginStatus::Failed,
            user: None,
        }
    }
}

/// `successRegex`: nile's success line, `Succesfully` spelled as nile spells it. `.` stops at a line end.
fn success_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[AUTH_MANAGER\]:.*Succesfully registered a device")
            .unwrap_or_else(|e| panic!("the register success pattern does not compile: {e}"))
    })
}

/// `output` with every non-empty register value replaced, so a refusal that echoes one never reaches a log.
fn without_register_values(output: &str, data: &RegisterArgs) -> String {
    let mut text = output.to_string();
    for value in data.values() {
        if !value.is_empty() {
            text = text.replace(value, "<redacted>");
        }
    }
    text
}

/// `NileUser.login`: `register`, then the account `register` wrote. Never fails: every failure is `{ status: failed }`
/// after at most one log line.
pub async fn login(ctx: &NileCtx, host: &RunnerHost, data: &RegisterArgs) -> LoginOutcome {
    log(
        ctx,
        Level::Debug,
        &format!(
            "Got register data (redacted): {}",
            redacted_register_data(data)
        ),
    );
    let command = NileCommand::Register {
        code: data.code(),
        code_verifier: data.code_verifier(),
        serial: data.serial(),
        client_id: data.client_id(),
    };
    let res = match run_nile(
        ctx,
        &command,
        RunOptions::default(),
        host,
        Arc::new(NullSink),
    )
    .await
    {
        Ok(res) => res,
        // The run could not start: the text is the runner's fixed one, never a path or an argument.
        Err(error) => {
            log(
                ctx,
                Level::Error,
                &format!(
                    "Authentication failed: nile could not run: {}",
                    error.text()
                ),
            );
            return LoginOutcome::failed();
        }
    };
    // Nile prints output to stderr.
    let output = res.stderr;
    if has_error_line(&output) || !success_re().is_match(&output) {
        log(
            ctx,
            Level::Error,
            &format!(
                "Authentication failed: {}",
                without_register_values(&output, data)
            ),
        );
        return LoginOutcome::failed();
    }
    log(ctx, Level::Info, "Authentication successful");
    let Some(account) = user::store_account(ctx) else {
        return LoginOutcome::failed();
    };
    // A completed sign-in proves the session: the expiry flag clears and the epoch moves (`noteSignInSucceeded`). The
    // account was read just above, and the sign-in stored the account copy, `userData` in `nileConfigStore`, as
    // `{ name, user_id }` and nothing else, before the `signedIn` frame below (delta
    // `nile-user-data-stores-name-and-user-id-only`). A restarted GameLib reads `userData` to show Amazon signed in.
    if crate::library::stores::expired(ctx) {
        crate::library::stores::delete_config_key(ctx, crate::library::stores::EXPIRED_KEY);
    }
    bump_epoch(ctx);
    send_sign_in_change(ctx, NileSignInChange::SignedIn);
    LoginOutcome {
        status: LoginStatus::Done,
        user: Some(account),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_of_a_login_url_is_what_new_url_host_says() {
        assert_eq!(
            url_host("https://example.invalid/ap/signin?x=1"),
            "example.invalid"
        );
        assert_eq!(url_host("https://Www.Amazon.com:443/x"), "www.amazon.com");
        assert_eq!(url_host("https://a.test:8443/x"), "a.test:8443");
        assert_eq!(url_host("https://user:pw@a.test/x"), "a.test");
        assert_eq!(url_host("not a url"), "<unparseable>");
        assert_eq!(url_host("https:///x"), "<unparseable>");
    }

    #[test]
    fn a_redacted_object_prints_as_the_ts_logger_prints_it() {
        let data = LoginData {
            url: "https://example.invalid/ap/signin?synthetic=1".to_string(),
            code_verifier: "synthetic-verifier-0001".to_string(),
            serial: "s".to_string(),
            client_id: "c".to_string(),
        };
        assert_eq!(
            redacted_login_data(&data),
            "{\n  \"url_host\": \"example.invalid\",\n  \"code_verifier_len\": 23,\n  \"serial_present\": true,\n  \"client_id_present\": true\n}"
        );
    }

    #[test]
    fn nile_spells_succesfully_with_one_s_and_the_pattern_follows_it() {
        let re = success_re();
        assert!(re.is_match("[AUTH_MANAGER]: Succesfully registered a device with x"));
        assert!(!re.is_match("[AUTH_MANAGER]: Successfully registered a device"));
        assert!(!re.is_match("[AUTH_MANAGER]:\nSuccesfully registered a device"));
    }
}
