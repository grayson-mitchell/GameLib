//! The one seam every nile command runs through (Phase 92.2, D-17): [`NileRunner`] is the port. Its production
//! implementation over `gamelib_launch::runner::call_runner::call_runner` arrives with 92.2-12; until then a context
//! holds [`Unwired`], which runs nothing and answers a fixed error. The `nile version` op (92.2-12) lives in this
//! slice.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI hands it
//! in.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use crate::ctx::NileCtx;
use crate::{OpSlice, RouteFuture};

/// A boxed future the seam answers with, so it can be a trait object.
pub type SeamFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One prepared nile call: the arguments after the binary and the environment the child gets on top of the host's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NileCall {
    /// The arguments after the nile binary.
    pub command_parts: Vec<String>,
    /// Extra environment, `NILE_CONFIG_PATH` first (D-02).
    pub env: Vec<(String, String)>,
    /// The id the abort table knows this run by, when it can be aborted.
    pub abort_id: Option<String>,
}

/// What a nile call answered. A spawn failure, a signal and a non-zero exit are `error`, a cancellation is `abort`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NileReply {
    pub stdout: String,
    pub stderr: String,
    pub error: Option<String>,
    pub abort: bool,
}

/// Runs one prepared nile call. It never fails: failure is in the reply.
pub trait NileRunner: Send + Sync {
    fn call<'a>(&'a self, call: NileCall) -> SeamFuture<'a, NileReply>;
}

/// The runner a context holds until the production one is installed: it runs nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct Unwired;

impl NileRunner for Unwired {
    fn call<'a>(&'a self, _call: NileCall) -> SeamFuture<'a, NileReply> {
        Box::pin(async {
            NileReply {
                error: Some("nile runner not wired".to_string()),
                ..NileReply::default()
            }
        })
    }
}

pub const SLICE: OpSlice = OpSlice {
    module: "runner",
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
