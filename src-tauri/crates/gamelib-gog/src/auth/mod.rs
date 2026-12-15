//! The `auth` op slice: GOG sign-in, sign-out and token refresh ops (owned by 92-15 and 92-17). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops` (92.1-13 moved `gog_login` and `gog_logout`, the shell's native `authGOG` and `logoutGOG`).
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! 92-15 owns the credentials, the sign-in verdict and the user details: [`credentials`] (the TTL cache and the one
//! `gogdl auth` in flight), [`probe`] (the verdict classifier and the bounded capture) and [`user`] (`isLoggedIn`, the
//! stored account and `users.gog.com`). 92-17 adds sign-in ([`login`]) and the `gogSignInChanged` one-way frame
//! ([`frame`]), and sign-out beside them.
//!
//! **No op answers a credential.** `gog_credentials` says whether credentials are present and what the run concluded
//! about the session; the token never leaves [`credentials`] except to the code that calls GOG with it.

use std::sync::atomic::AtomicU64;
use std::sync::Mutex;

use gamelib_launch::runner::call_runner::RunnerHost;
use serde_json::{json, Value};

use crate::ctx::GogCtx;
use crate::{decode, OpSlice, RouteFuture};

pub mod credentials;
pub mod frame;
pub mod login;
pub mod logout;
pub mod probe;
pub mod user;

pub use frame::{send_sign_in_change, sign_in_payload, GogSignInChange, GOG_SIGN_IN_FRAME_CHANNEL};
pub use login::{login, LoginOutcome, LOGIN_ABORT_ID};
pub use logout::{logout, LogoutError, GOG_COOKIE_HOSTS};

pub const SLICE: OpSlice = OpSlice {
    module: "auth",
    ops: &["gog_login", "gog_logout", "gog_probe_session"],
    cli_only_ops: &[
        "gog_credentials",
        "gog_is_logged_in",
        "gog_user_details",
        "gog_user_details_refresh",
    ],
    runner_host_ops: &[
        "gog_credentials",
        "gog_login",
        "gog_probe_session",
        "gog_user_details_refresh",
    ],
    route,
};

/// The signed-in user and its token state, shared by every clone of the [`GogCtx`] (one per boot): the credential cache,
/// the one fetch in flight and the sign-in epoch.
#[derive(Debug, Default)]
pub struct AuthState {
    pub(crate) cache: Mutex<credentials::CredentialCache>,
    pub(crate) flight: Mutex<Option<credentials::Flight>>,
    /// How many fetches this boot has started; a fetch's id.
    pub(crate) flights_started: AtomicU64,
    /// The Rust gog sign-in epoch (D-22).
    pub(crate) epoch: AtomicU64,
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
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `getCredentials`: whether credentials are present, and the verdict the run gave the session. Arguments
            // `[host]`. Never the credentials.
            "gog_credentials" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let got = credentials::get_with_verdict(ctx, &host).await;
                Ok(json!({
                    "credentialsPresent": got.credentials.is_some(),
                    "verdict": got.verdict,
                }))
            }
            // `GOGUser.isLoggedIn`. No arguments.
            "gog_is_logged_in" => {
                no_args(op, args)?;
                Ok(Value::Bool(user::is_logged_in(ctx)))
            }
            // `probeGogSession`, the sign-in probe's GOG arm (D-22): the verdict of the one `gogdl auth` in flight, with
            // the sign-in epoch captured before it started so a caller can tell a sign-out moved it. Arguments `[host]`.
            // Never an error: a run that could not start is `unknown`.
            "gog_probe_session" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let epoch = credentials::epoch(ctx);
                let got = credentials::get_with_verdict(ctx, &host).await;
                Ok(json!({
                    "credentialsPresent": got.credentials.is_some(),
                    "verdict": got.verdict,
                    "epoch": epoch,
                }))
            }
            // `authGOG` -> `GOGUser.login(code)`: `gogdl auth --code <code>`, then the stores, the `signedIn` frame, the
            // credential cache and the account. Arguments `[code, host]`, `code` as the renderer sent it: only a
            // non-empty string is a code, anything else is an `error` answer (never `bad-args`, so the TS guard's answer
            // is kept). Answers `{status: "done" | "error", data?}`. The code is in argv only and never in an answer.
            "gog_login" => {
                let (code, host) = decode::<(Value, RunnerHost)>(op, args)?;
                let outcome = login::login(ctx, &host, &code).await;
                serde_json::to_value(outcome).map_err(|_| format!("{op}:failed"))
            }
            // `logoutGOG` -> `GOGUser.logout()`: every credential step first with nothing awaited, then the macOS cookie
            // wipe through the shell's login window. No arguments. Answers `null`, `gog_logout:cookies-remain` for a wipe
            // that failed or removed nothing from a jar that held cookies, `gog_logout:credentials-remain` for an
            // `auth.json` that is still there, `gog_logout:store-unavailable` for a store that could not be emptied (each
            // after the whole cleanup ran) and `gog_logout:cancelled` for a shutdown mid-wipe. The sign-out runs in a task
            // of its own holding its own `gog-logout` registrant, so the guard's shutdown race does not drop it before the
            // credential side ran (`legendary_logout`).
            "gog_logout" => {
                no_args(op, args)?;
                let ctx = ctx.clone();
                let task = tokio::spawn(async move { logout::logout(&ctx).await });
                match task.await {
                    Ok(Ok(())) => Ok(Value::Null),
                    Ok(Err(error)) => Err(error.text()),
                    Err(_) => Err(format!("{op}:panic")),
                }
            }
            // The stored account (`configStore.get_nodefault('userData')`), or `null`. No arguments.
            "gog_user_details" => {
                no_args(op, args)?;
                Ok(user::stored_user_data(ctx).unwrap_or(Value::Null))
            }
            // `GOGUser.getUserDetails()` with the cached credentials: reads `users.gog.com` and stores the account.
            // Arguments `[host]`. Answers the account, or `null` after a logged failure.
            "gog_user_details_refresh" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                Ok(match user::user_details(ctx, &host, None).await {
                    Some(data) => serde_json::to_value(data).map_err(|_| format!("{op}:failed"))?,
                    None => Value::Null,
                })
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
