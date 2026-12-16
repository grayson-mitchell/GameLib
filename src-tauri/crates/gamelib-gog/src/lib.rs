//! The GOG services over gogdl and comet (Phase 92, STO-02): the gogdl config-directory layout, the GOG state
//! readers and the runner flows, ported from the TypeScript sidecar. Each plan adds its ops to its own module's
//! [`OpSlice`], never here.
//!
//! Tauri-free, no environment reads, no `keyring`, and a child process only ever through `gamelib-launch`'s
//! runner (so through `gamelib-proc`). Everything an op needs arrives in [`ctx::GogCtx`]. Every op goes through
//! [`dispatch`], which answers `unknown op: <op>` for a name in no slice.
//!
//! The op tables are the union of the slices in [`SLICES`] (one per op module, see the module list below), so a
//! plan that adds an op edits only its own module. An op with an app channel is in its slice's `ops`; one reachable only
//! from the CLI and tests is in `cli_only_ops` until its channel lands and it moves across. Read the two tables off
//! [`ops`] and [`cli_only_ops`] rather than off this comment: a slice's lists move whenever an op gains a channel.
//!
//! This crate may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`, `gamelib-engine`,
//! `gamelib-info`, `gamelib-wine`, `gamelib-knownfix`, `gamelib-log` and `gamelib-safety`; none of them ever depends
//! on it (`cargo tree -i gamelib-gog` lists only the CLI).

pub mod achievements;
pub mod auth;
pub mod boot;
pub mod census;
pub mod command;
pub mod ctx;
pub mod elevation;
pub mod game;
pub mod http;
pub mod launch;
pub mod library;
pub mod mirror;
pub mod parse;
pub mod playtime;
pub mod presence;
pub mod progress_sink;
pub mod redist;
pub mod runner;
pub mod saves;
pub mod setup;
pub mod stores;
#[cfg(feature = "testing")]
pub mod testing;

use ctx::GogCtx;
use gamelib_launch::runner::call_runner::RunnerHost;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::runtime::{Builder, Handle, Runtime};

/// A boxed future an op slice's `route` answers with, so the slices share one function-pointer type.
pub type RouteFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;

/// One module's share of the op tables. Each op module exports `pub const SLICE: OpSlice` and a `route`.
///
/// `ops` have an app channel, `cli_only_ops` are reachable only from the CLI and tests until their channel lands, and
/// `runner_host_ops` are the ops whose arguments end in the runner host (`RunnerHost`): a subset of the slice's two
/// lists. All three are sorted, `gog_`-prefixed and disjoint from every other slice's names.
#[derive(Clone, Copy)]
pub struct OpSlice {
    /// The module's name, for the scaffold's messages.
    pub module: &'static str,
    pub ops: &'static [&'static str],
    pub cli_only_ops: &'static [&'static str],
    pub runner_host_ops: &'static [&'static str],
    /// Answers an op of this slice. A bad argument is the fixed `<op>:bad-args` and never echoes what was sent.
    pub route: for<'a> fn(&'a str, &'a [Value], &'a GogCtx) -> RouteFuture<'a>,
}

/// Every op slice, sorted by module name. A plan adds no entry here: the eight modules are listed once, in 92-03.
pub const SLICES: &[OpSlice] = &[
    auth::SLICE,
    boot::SLICE,
    game::SLICE,
    launch::SLICE,
    library::SLICE,
    presence::SLICE,
    saves::SLICE,
    setup::SLICE,
];

fn union(pick: impl Fn(&OpSlice) -> &'static [&'static str]) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = SLICES
        .iter()
        .flat_map(|s| pick(s).iter().copied())
        .collect();
    all.sort_unstable();
    all
}

/// Ops that have an app channel (README section 2): the sorted union of every slice's `ops`. An op joins this list in
/// the commit that gives it a channel, and leaves [`cli_only_ops`] in the same commit.
pub fn ops() -> Vec<&'static str> {
    union(|s| s.ops)
}

/// Ops reachable only from the CLI and tests until their channel lands, when each moves into [`ops`]. Sorted.
pub fn cli_only_ops() -> Vec<&'static str> {
    union(|s| s.cli_only_ops)
}

/// The ops whose arguments end in the runner host: the shell appends it for its app channels and the CLI for every op
/// listed here. Sorted; a subset of [`ops`] plus [`cli_only_ops`].
pub fn runner_host_ops() -> Vec<&'static str> {
    union(|s| s.runner_host_ops)
}

/// Ops that exist only for the dispatch-contract tests (`testing` feature). Never part of a release list.
#[cfg(feature = "testing")]
pub const TEST_OPS: &[&str] = &["gog_test_echo", "gog_test_panic"];

/// Runs `op` over `args`. `Err` is only an unknown op, bad arguments, a shutdown, a wrong thread, a panic
/// (`<op>:panic`) or an op's own failure text.
pub async fn dispatch(op: &str, args: &[Value], ctx: &GogCtx) -> Result<Value, String> {
    #[cfg(feature = "testing")]
    if let Some(name) = TEST_OPS.iter().copied().find(|o| *o == op) {
        return guarded(name, ctx, async move { test_route(name, args) }).await;
    }
    let Some(slice) = SLICES
        .iter()
        .find(|s| s.ops.contains(&op) || s.cli_only_ops.contains(&op))
    else {
        return Err(format!("unknown op: {op}"));
    };
    guarded(op, ctx, (slice.route)(op, args, ctx)).await
}

/// The arguments of an op decoded strictly: the whole argument list is the JSON array a struct (or tuple
/// struct) with `deny_unknown_fields` reads, so a missing, extra or mistyped argument fails. The error is the
/// fixed `<op>:bad-args`: what the renderer or the CLI sent never reaches it.
pub fn decode<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    serde_json::from_value(Value::Array(args.to_vec())).map_err(|_| format!("{op}:bad-args"))
}

/// The one object argument of an op, decoded strictly (the arg structs deny unknown fields).
pub fn decode_one<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let [arg] = args else {
        return Err(format!("{op}:bad-args"));
    };
    serde_json::from_value(arg.clone()).map_err(|_| format!("{op}:bad-args"))
}

#[cfg(feature = "testing")]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EchoArgs {
    n: u64,
}

/// The test-only arms: `echo` proves the strict decode and a success, `panic` the `<op>:panic` arm.
#[cfg(feature = "testing")]
fn test_route(op: &str, args: &[Value]) -> Result<Value, String> {
    match op {
        "gog_test_echo" => decode_one::<EchoArgs>(op, args).map(|a| Value::from(a.n)),
        _ => panic!("test panic"),
    }
}

/// The op wrapper (D-17): `work` runs holding a `Shutdown` registrant for exactly its lifetime and is raced
/// against the shutdown token, answering `<op>:shutdown` when cancelled and `<op>:panic` when it panics. Once
/// shutdown has begun, `work` is not started at all.
pub async fn guarded<F>(op: &str, ctx: &GogCtx, work: F) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let shutdown = &ctx.launch.engine.shutdown;
    let _registrant = shutdown.register("gog");
    let token = shutdown.token();
    let work = std::pin::pin!(work);
    let mut work = CatchUnwind(work);
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(format!("{op}:shutdown")),
        done = &mut work => match done {
            Ok(result) => result,
            Err(()) => Err(format!("{op}:panic")),
        },
    }
}

/// `futures::FutureExt::catch_unwind` for one future, without the crate: a panic in `poll` is an
/// `Err(())` and the future is never polled again.
struct CatchUnwind<'a, F>(Pin<&'a mut F>);

impl<F: Future> Future for CatchUnwind<'_, F> {
    type Output = Result<F::Output, ()>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        match catch_unwind(AssertUnwindSafe(|| this.0.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(Err(())),
        }
    }
}

/// The crate-owned runtime the synchronous entry point blocks on. Two workers, like the other service
/// crates': the shell's `rustInvoke` workers may call in concurrently.
fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("gog")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// [`presence::quit_drain`] for the shell's exit drain thread (92.1-11, D-17): blocks on the crate's own runtime, inside `bound`
/// (the drain takes the bound it is handed, Rust shutdown contract rule 3), and answers `true` when the delete overran. Called from
/// inside a tokio runtime, or when the runtime cannot be built, it runs nothing and answers `false` (nothing is in flight to name).
pub fn quit_drain_sync(ctx: &GogCtx, host: &RunnerHost, bound: Duration) -> bool {
    if Handle::try_current().is_ok() {
        return false;
    }
    match runtime() {
        Ok(runtime) => runtime.block_on(presence::quit_drain(ctx, host, bound)),
        Err(_) => false,
    }
}

/// [`dispatch`] for a plain thread: blocks on the crate's own runtime. Called from inside a tokio
/// runtime it answers `<op>:wrong-thread` instead of panicking in `block_on`.
pub fn dispatch_sync(op: &str, args: &[Value], ctx: &GogCtx) -> Result<Value, String> {
    if Handle::try_current().is_ok() {
        return Err(format!("{op}:wrong-thread"));
    }
    runtime()
        .map_err(|e| format!("{op}:no-runtime ({e})"))?
        .block_on(dispatch(op, args, ctx))
}
