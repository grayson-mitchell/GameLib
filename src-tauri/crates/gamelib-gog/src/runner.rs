//! The one seam every gogdl and comet command runs through (Phase 92, D-17): [`GogRunner`] is the port, and
//! [`CallRunnerSeam`] its production implementation over `gamelib_launch::runner::call_runner::call_runner`, so a run
//! is a `SpawnClass::Helper` child of `gamelib-proc` (own process group, the reaper, the kill-on-close Job) and
//! shares the launch context's tables: the abort table (the TS abort registry's forward to `launch_runner_abort`
//! reaches a Rust gogdl run by its abort id) and the in-flight table. Nothing in this crate spawns a process any
//! other way.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI
//! appends it to the op's arguments. 92-14 adds `run_gogdl` (the argv builder, the binary resolution and the
//! `GOGDL_CONFIG_PATH` environment) beside these.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    call_runner, run_abort, ExecResult, RunnerCallArgs, RunnerHost,
};
use gamelib_launch::runner::stream::OutputSink;

/// A boxed future the seams answer with, so they can be trait objects.
pub type SeamFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs one prepared gogdl call and answers its result. It never fails: a spawn failure, a signal and a non-zero
/// exit are the result's `error`, a cancellation its `abort` (the `call_runner` contract).
pub trait GogRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult>;

    /// Ends the run registered under `abort_id` (the TS `aborts.call(id)` an output handler makes on the run it is
    /// watching): the run answers `{ abort: true }`. The production answer is the launch crate's `run_abort` over the
    /// shared abort table; a scripted runner ends the run it is delivering. `false` when nothing is registered.
    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        run_abort(launch, abort_id)
    }
}

/// The production runner: `call_runner` over the shell's `LaunchCtx`.
pub struct CallRunnerSeam {
    launch: Arc<LaunchCtx>,
}

impl CallRunnerSeam {
    pub fn new(launch: Arc<LaunchCtx>) -> CallRunnerSeam {
        CallRunnerSeam { launch }
    }
}

impl GogRunner for CallRunnerSeam {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(call_runner(&self.launch, args, host, sink))
    }
}
