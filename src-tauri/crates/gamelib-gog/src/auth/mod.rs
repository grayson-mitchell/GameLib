//! The `auth` op slice: GOG sign-in, sign-out and token refresh ops (owned by 92-15 and 92-17). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! 92-15 owns the credentials, the sign-in verdict and the user details: [`credentials`] (the TTL cache and the one
//! `gogdl auth` in flight), [`probe`] (the verdict classifier and the bounded capture) and `user` (the next commit: `isLoggedIn`, the
//! stored account and `users.gog.com`). 92-17 adds sign-in and sign-out beside them.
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
pub mod probe;

pub const SLICE: OpSlice = OpSlice {
    module: "auth",
    ops: &[],
    cli_only_ops: &["gog_credentials"],
    runner_host_ops: &["gog_credentials"],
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
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
