//! `LegendaryUser.login` (`user.ts` 135-179) in Rust (91.1-10, D-11): the exchange code the login window returned is
//! handed to `legendary auth --code <code>`, and a completed sign-in clears the `expired` flag and reads the account.
//!
//! The order, as the TS has it and `golden/user` pins: the runner call (abort id `legendary-login`, message prefix
//! `Logging in`), the `ERROR: Logging in ` stderr check (before the error and abort checks), then on success the
//! `expired` flag deleted and the user info read and stored. A failed login touches no store. `noteSignInSucceeded` is
//! the TS handler's (91.1-12, D-25), not this function's.
//!
//! The exchange code is a credential. It is one argv element after `--code`, never shell-joined; the runner's own
//! `Running command` line redacts the value of `--code` (`gamelib_launch::runner::redact`); and no line this module
//! logs, no answer and no error text carries it (a failure text that happens to echo it has it replaced by `<code>`).

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use serde::Serialize;
use std::sync::Arc;

use super::logout::delete_stored;
use super::user_info::{get_user_info, UserInfo};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// The abort id of the `auth --code` run (the renderer's cancel and the app's quit path end it by this id).
pub const LOGIN_ABORT_ID: &str = "legendary-login";

/// What the TS answered: `status` and, for a completed sign-in whose account could be read, the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginStatus {
    Done,
    Failed,
}

/// `{ status: 'done' | 'failed', data }`. `data` is `null` where the TS had `undefined`.
#[derive(Debug, Clone, Serialize)]
pub struct LoginOutcome {
    pub status: LoginStatus,
    pub data: Option<UserInfo>,
}

impl LoginOutcome {
    fn failed() -> LoginOutcome {
        LoginOutcome {
            status: LoginStatus::Failed,
            data: None,
        }
    }
}

/// `text` with every occurrence of the exchange code replaced, so a failure text that echoes it never reaches a log.
fn without_code(text: &str, code: &str) -> String {
    if code.is_empty() {
        text.to_string()
    } else {
        text.replace(code, "<code>")
    }
}

/// Signs in with the exchange `code`. `host` is the runner host the shell or the CLI hands every runner op; `os_user` is
/// the OS user name the stored account carries. Never fails: every failure is `{ status: failed }` after one log line.
pub async fn login(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    code: &str,
    os_user: &str,
) -> LoginOutcome {
    let failed = |detail: &str| {
        ctx.log(
            Level::Error,
            &format!(
                "Failed to login with Legendary: {}",
                without_code(detail, code)
            ),
        );
        LoginOutcome::failed()
    };
    // The TS parsed the code with `NonEmptyString` and threw (a rejection, not a `failed` answer); the Rust answers
    // `failed`, before any runner call (delta `legendary-login-empty-code-answers-failed`).
    if code.is_empty() {
        return failed("empty authorization code");
    }

    let _registrant = ctx.launch.engine.shutdown.register("legendary-login");
    let command = LegendaryCommand::plain("auth").text("--code", code);
    let ran = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(LOGIN_ABORT_ID.to_string()),
            log_message_prefix: Some("Logging in".to_string()),
            ..RunOptions::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await;
    let res = match ran {
        Ok(res) => res,
        // The run could not start: the TS `catch` logs the thrown text.
        Err(error) => return failed(error.text()),
    };

    if res.stderr.contains("ERROR: Logging in ") {
        return failed(&res.stderr);
    }
    if res.error.is_some() || res.abort == Some(true) {
        return failed(res.error.as_deref().unwrap_or("abort by user"));
    }

    // A completed sign-in proves the session, so the expiry flag clears.
    if !delete_stored(ctx, "legendary_store/config", "legendary_store", "expired") {
        ctx.log(
            Level::Warning,
            "Could not clear the Epic session expiry flag after the sign-in",
        );
    }
    LoginOutcome {
        status: LoginStatus::Done,
        data: get_user_info(ctx, os_user),
    }
}
