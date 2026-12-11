//! The `library` op slice: the library read and refresh ops (owned by 92-18 and 92-19). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use serde_json::Value;

use crate::command::GogdlCommand;
use crate::ctx::GogCtx;
use crate::runner::{run_gogdl, RunOptions};
use crate::{decode, OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[],
    cli_only_ops: &["gog_version"],
    runner_host_ops: &["gog_version"],
    route,
};

/// The in-memory library and installed map, shared by every clone of the [`GogCtx`] (one per boot). 92-18 and 92-19 add its fields.
#[derive(Debug, Default)]
pub struct LibraryState {}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `getGogdlVersion`: `gogdl --version`, under the abort id `gogdl-version`. Arguments `[host]`. Answers
            // gogdl's trimmed stdout, or `"invalid"` when the run failed or could not start (no binary, a refusal).
            // It logs nothing of its own and never the output.
            "gog_version" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let options = RunOptions {
                    abort_id: Some("gogdl-version".to_string()),
                    ..RunOptions::default()
                };
                let answer = match run_gogdl(
                    ctx,
                    &GogdlCommand::Version,
                    options,
                    &host,
                    Arc::new(NullSink),
                )
                .await
                {
                    Ok(result) if result.error.is_none() => result.stdout,
                    _ => "invalid".to_string(),
                };
                Ok(Value::String(answer))
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
