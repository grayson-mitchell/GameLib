//! The `auth` op slice: Amazon sign-in, sign-out, the stored account and the sign-in probe (92.2-16, D-13, D-14, D-22).
//! In 92.2 every op here was CLI-only (D-20): a name goes in `cli_only_ops` until 92.3 gives it a shell channel and moves it
//! to `ops`. 92.3-15 moved them all: `nile_login_data`, `nile_login`, `nile_logout` and `nile_user_data` are the shell's native
//! `getAmazonLoginData`, `authAmazon`, `logoutAmazon` and `getAmazonUserInfo`; `nile_is_logged_in` and `nile_probe_session` are
//! called in process by the shell's sign-in owner (`nile_user_data` is `getAmazonUserInfo` only).
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! - [`user`]: the stored account (`current_user.json`) and `isLoggedIn`;
//! - [`login`]: the PKCE login data (one fetch in flight) and `register`;
//! - [`logout`]: `auth --logout`, the leftover account file, the wiki cache and the macOS cookie wipe;
//! - [`probe`]: `nile_probe_session`, the verdict and the sign-in epoch it ran under;
//! - [`frame`]: the `nileSignInChanged` one-way frame.
//!
//! **No op answers a token, a code or a verifier.** `nile_login_data` answers the login data nile printed (the TS
//! channel's answer, which the login window needs); `nile_login` answers `{ status, user? }` with the two account fields;
//! GameLib never opens nile's encrypted token file (H6).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_launch::runner::call_runner::RunnerHost;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::OnceCell;

use crate::command::Secret;
use crate::ctx::NileCtx;
use crate::parse::json::LoginData;
use crate::{decode, OpSlice, RouteFuture};

pub mod frame;
pub mod login;
pub mod logout;
pub mod probe;
pub mod user;

pub use frame::{
    send_sign_in_change, sign_in_payload, NileSignInChange, NILE_SIGN_IN_FRAME_CHANNEL,
};
pub use login::{login, login_data, LoginDataFailure, LoginOutcome, LoginStatus};
pub use logout::{logout, LogoutError, AMAZON_COOKIE_HOSTS};
pub use probe::{probe_session, ProbeAnswer};

pub const SLICE: OpSlice = OpSlice {
    module: "auth",
    ops: &[
        "nile_is_logged_in",
        "nile_login",
        "nile_login_data",
        "nile_logout",
        "nile_probe_session",
        "nile_user_data",
    ],
    cli_only_ops: &[],
    runner_host_ops: &[
        "nile_login",
        "nile_login_data",
        "nile_logout",
        "nile_probe_session",
    ],
    route,
};

/// The one login-data fetch in flight: every caller that arrives while it runs awaits its answer.
pub(crate) type LoginFlight = Arc<OnceCell<Result<LoginData, LoginDataFailure>>>;

/// The signed-in user and its token state, shared by every clone of the [`NileCtx`] (one per boot): the sign-in epoch and
/// the login-data fetch in flight. The account itself is `current_user.json`, read when asked (H6).
#[derive(Debug, Default)]
pub struct AuthState {
    /// The Rust nile sign-in epoch (D-22): it moves on a sign-in and on a sign-out, so a probe that began before either
    /// can be told apart from one that began after. Separate from the TypeScript `sessionEpoch.ts` one, which the TS pass
    /// still owns until 92.3.
    pub(crate) epoch: AtomicU64,
    /// `NileRuntime.loginFlight`. There is deliberately no value cache and no time to live: the login data is single-use
    /// PKCE material, and a retry after a cancelled login must mint fresh data.
    pub(crate) login_flight: Mutex<Option<LoginFlight>>,
    /// Covers a read of `current_user.json` together with the change to the stored account copy (`userData`) that follows
    /// from it, and the deletion of the copy by a sign-out. A read now deletes, so without it a read that caught the file
    /// half written could delete the copy a sign-in had just stored. It is held only over file and store calls, never
    /// across an await or a frame, and it is not re-entrant.
    pub(crate) account_copy: Mutex<()>,
}

/// The sign-in epoch.
pub fn epoch(ctx: &NileCtx) -> u64 {
    ctx.auth().epoch.load(Ordering::SeqCst)
}

/// Moves the sign-in epoch (a sign-in or a sign-out happened).
pub(crate) fn bump_epoch(ctx: &NileCtx) {
    ctx.auth().epoch.fetch_add(1, Ordering::SeqCst);
}

/// [`bump_epoch`] for a replay that lands a sign-in while a run is in flight.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn bump_epoch_for_test(ctx: &NileCtx) {
    bump_epoch(ctx);
}

/// The arguments of `nile_login`: the register data the login window produced (`NileRegisterData`). The values are
/// [`Secret`]s and the struct has no `Debug`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterArgs {
    code: String,
    code_verifier: String,
    serial: String,
    client_id: String,
}

impl RegisterArgs {
    pub(crate) fn code(&self) -> Secret {
        Secret::new(self.code.as_str())
    }

    pub(crate) fn code_verifier(&self) -> Secret {
        Secret::new(self.code_verifier.as_str())
    }

    pub(crate) fn serial(&self) -> Secret {
        Secret::new(self.serial.as_str())
    }

    pub(crate) fn client_id(&self) -> Secret {
        Secret::new(self.client_id.as_str())
    }

    /// The four values, for the redaction of a log line.
    pub(crate) fn values(&self) -> [&str; 4] {
        [
            &self.code,
            &self.code_verifier,
            &self.serial,
            &self.client_id,
        ]
    }

    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn for_test(
        code: &str,
        code_verifier: &str,
        serial: &str,
        client_id: &str,
    ) -> RegisterArgs {
        RegisterArgs {
            code: code.to_string(),
            code_verifier: code_verifier.to_string(),
            serial: serial.to_string(),
            client_id: client_id.to_string(),
        }
    }
}

/// An op that takes no arguments: anything sent is the fixed `<op>:bad-args`.
fn no_args(op: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `NileUser.isLoggedIn`: whether `current_user.json` holds an account. No arguments.
            "nile_is_logged_in" => {
                no_args(op, args)?;
                Ok(Value::Bool(user::is_logged_in(ctx)))
            }
            // `NileUser.login`: `register` with the data the login window produced, then the account. Arguments
            // `[{ code, code_verifier, serial, client_id }, host]`. Answers `{ status: "done" | "failed", user? }`. Never
            // an error for a refused code: that is a `failed` answer. The four values never reach an answer or a log.
            "nile_login" => {
                let (data, host) = decode::<(RegisterArgs, RunnerHost)>(op, args)?;
                let outcome = login::login(ctx, &host, &data).await;
                serde_json::to_value(outcome).map_err(|_| format!("{op}:failed"))
            }
            // `NileUser.getLoginData`: `auth --login --non-interactive`. Arguments `[host]`. Answers the PKCE login data
            // (`{ url, code_verifier, serial, client_id }`); a failure is the fixed `nile_login_data:<word>`.
            "nile_login_data" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                match login::login_data(ctx, &host).await {
                    Ok(data) => serde_json::to_value(data).map_err(|_| format!("{op}:failed")),
                    Err(failure) => Err(failure.text()),
                }
            }
            // `NileUser.logout`: see `logout`. Arguments `[host]`. Answers `null`, or `nile_logout:cookies-remain`,
            // `nile_logout:credentials-remain` or `nile_logout:cancelled` after the whole cleanup ran. The sign-out runs
            // in a task of its own holding its own `nile-logout` registrant, so the guard's shutdown race does not drop
            // it before the credential side ran.
            "nile_logout" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let ctx = ctx.clone();
                let task = tokio::spawn(async move { logout::logout(&ctx, &host).await });
                match task.await {
                    Ok(Ok(())) => Ok(Value::Null),
                    Ok(Err(error)) => Err(error.text()),
                    Err(_) => Err(format!("{op}:panic")),
                }
            }
            // `probeNileSession` (D-22): `list-updates --json` under the abort id `signin-probe-nile`, classified.
            // Arguments `[host]`. Answers `{ outcome, epoch }`, the epoch captured before the run. Never an error: a run
            // that could not start is `unknown`.
            "nile_probe_session" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let answer = probe::probe_session(ctx, &host).await;
                Ok(json!({ "outcome": frame::outcome_word(answer.outcome), "epoch": answer.epoch }))
            }
            // `NileUser.getUserData`: `{ name, user_id }` from `current_user.json`, or `null`. No arguments.
            "nile_user_data" => {
                no_args(op, args)?;
                match user::user_data(ctx) {
                    Some(account) => {
                        serde_json::to_value(account).map_err(|_| format!("{op}:failed"))
                    }
                    None => Ok(Value::Null),
                }
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
