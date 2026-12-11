//! The `auth` op slice: GOG sign-in, sign-out and token refresh ops (owned by 92-15 and 92-17). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.

use serde_json::Value;

use crate::ctx::GogCtx;
use crate::{OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "auth",
    ops: &[],
    cli_only_ops: &[],
    runner_host_ops: &[],
    route,
};

/// The signed-in user and its token state, shared by every clone of the [`GogCtx`] (one per boot). 92-15 and 92-17 add its fields.
#[derive(Debug, Default)]
pub struct AuthState {}

/// Answers this slice's ops. No op is routed yet: every name answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, _args: &'a [Value], _ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move { Err(format!("{op}:unrouted")) })
}
