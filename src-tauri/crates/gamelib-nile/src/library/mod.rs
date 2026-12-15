//! The `library` op slice: the Amazon library, its refresh and the installed map (owned by 92.2-14). In 92.2 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.3 gives it a shell arm and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops`, sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to
//! [`route`]. Nothing outside this module changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the
//! lists against the arms. `runner_host_ops` stays empty: no shell arm exists until 92.3 (D-20).

use serde_json::Value;

use crate::ctx::NileCtx;
use crate::{OpSlice, RouteFuture};

/// The in-memory library state, shared by every clone of the [`NileCtx`] (one per boot). Filled by 92.2-14.
#[derive(Debug, Default)]
pub struct LibraryState {}

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[],
    cli_only_ops: &[],
    runner_host_ops: &[],
    route,
};

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
// The match has only its fallback arm until this slice's plan adds the first op arm.
#[allow(clippy::match_single_binding)]
pub fn route<'a>(op: &'a str, _args: &'a [Value], _ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
