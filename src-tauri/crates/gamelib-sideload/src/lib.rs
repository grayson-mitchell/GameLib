//! The sideloaded-game services (Phase 92.2, STO-03): the `sideload_apps/library.json` library, the uninstall through
//! `gamelib-safety`, `launchGame` and the `ManagerHooks` implementation, ported from the TypeScript sidecar. Its own crate, with
//! no binary and no CLI (operator decision 2026-12-15).
//!
//! Tauri-free, no environment reads, no `keyring`, and a child process only ever through `gamelib-launch`'s runner (so through
//! `gamelib-proc`, a sideloaded game as a `SpawnClass::Game` child, D-17). Everything an op needs arrives in
//! [`ctx::SideloadCtx`]. Every op goes through [`dispatch`], which answers `unknown op: <op>` for a name in no table.
//!
//! In 92.2 every op is shell-less (D-20): [`ops`] is empty and the ops of [`CLI_ONLY_OPS`] wait for 92.3, which routes the
//! sideload arm of `RoutedHooks` and the sideload channels here and deletes the TypeScript. `sideload_stop` (92.3-03) is the op
//! the router's `stop` calls; 92.3-06 gave it and `sideload_uninstall` an app channel, so both moved into [`ops`].
//!
//! This crate may depend on `gamelib-launch`, `gamelib-safety`, `gamelib-store`, `gamelib-proc`, `gamelib-core`,
//! `gamelib-engine`, `gamelib-info`, `gamelib-wine`, `gamelib-knownfix` and `gamelib-log`; none of them ever depends on it.

pub mod ctx;
pub mod launch;
pub mod library;
#[cfg(feature = "testing")]
pub mod testing;
pub mod uninstall;

use ctx::SideloadCtx;
use launch::{GamelibLaunchSteps, LaunchHosts, LaunchSteps};

use serde::de::DeserializeOwned;
use serde_json::Value;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::runtime::{Builder, Handle, Runtime};

/// Ops that have an app channel (the shell's `sideload_dispatch`: `sideload_stop` and `sideload_uninstall` over `rustInvoke`, and
/// `sideload_add_new_app` as the native `addNewApp` send, 92.3-11). Sorted, `sideload_`-prefixed, and disjoint from [`CLI_ONLY_OPS`].
pub fn ops() -> Vec<&'static str> {
    vec![
        "sideload_add_new_app",
        "sideload_stop",
        "sideload_uninstall",
    ]
}

/// The ops reachable only from tests until their channel lands (92.3 moves them into [`ops`]). Sorted, `sideload_`-prefixed.
pub const CLI_ONLY_OPS: &[&str] = &["sideload_game_info", "sideload_list_of_games"];

/// Whether `op` is in [`ops`] or [`CLI_ONLY_OPS`].
fn is_known(op: &str) -> bool {
    CLI_ONLY_OPS.contains(&op) || ops().contains(&op)
}

/// [`CLI_ONLY_OPS`] as a list, beside [`ops`].
pub fn cli_only_ops() -> Vec<&'static str> {
    CLI_ONLY_OPS.to_vec()
}

/// The arguments of an op decoded strictly: the whole argument list is the JSON array a tuple struct reads, so a missing,
/// extra or mistyped argument fails. The error is the fixed `<op>:bad-args`: what the caller sent never reaches it.
pub fn decode<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    serde_json::from_value(Value::Array(args.to_vec())).map_err(|_| format!("{op}:bad-args"))
}

/// The one object argument of an op, decoded strictly.
pub fn decode_one<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let [arg] = args else {
        return Err(format!("{op}:bad-args"));
    };
    serde_json::from_value(arg.clone()).map_err(|_| format!("{op}:bad-args"))
}

/// Runs `op` over `args`. `Err` is only an unknown op, bad arguments, a shutdown, a panic (`<op>:panic`) or an op's own failure
/// text.
///
/// An op that goes through the launcher steps (`sideload_stop`) runs them over [`GamelibLaunchSteps`] with no process facts of
/// its own ([`LaunchHosts::default`]): the shell, which reads them, calls [`dispatch_with_steps`] with the steps it built.
pub async fn dispatch(op: &str, args: &[Value], ctx: &SideloadCtx) -> Result<Value, String> {
    let steps = GamelibLaunchSteps::new(ctx.clone(), LaunchHosts::default());
    dispatch_with_steps(op, args, ctx, &steps).await
}

/// [`dispatch`] over the launcher steps the caller supplies: the shell's own (built from the process facts it read, as
/// `LaunchSource::steps` does for the hooks) or a test's scripted set.
pub async fn dispatch_with_steps(
    op: &str,
    args: &[Value],
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
) -> Result<Value, String> {
    if !is_known(op) {
        return Err(format!("unknown op: {op}"));
    }
    guarded(op, ctx, route(op, args, ctx, steps)).await
}

/// The crate-owned runtime the synchronous entry point blocks on. Two workers, like the other service crates': the shell's
/// `rustInvoke` workers may call in concurrently.
fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("sideload")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// [`dispatch_with_steps`] for a plain thread (the shell's `rustInvoke` worker): blocks on the crate's own runtime. Called from
/// inside a tokio runtime it answers `<op>:wrong-thread` instead of panicking in `block_on`.
pub fn dispatch_sync_with_steps(
    op: &str,
    args: &[Value],
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
) -> Result<Value, String> {
    if Handle::try_current().is_ok() {
        return Err(format!("{op}:wrong-thread"));
    }
    runtime()
        .map_err(|_| format!("{op}:no-runtime"))?
        .block_on(dispatch_with_steps(op, args, ctx, steps))
}

async fn route(
    op: &str,
    args: &[Value],
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
) -> Result<Value, String> {
    match op {
        "sideload_add_new_app" => {
            let game: library::SideloadGameInput = decode_one(op, args)?;
            library::add_new_app(ctx, game).await?;
            Ok(Value::Null)
        }
        "sideload_game_info" => {
            let (app_name,): (String,) = decode(op, args)?;
            Ok(library::game_info(ctx, &app_name))
        }
        "sideload_list_of_games" => {
            if !args.is_empty() {
                return Err(format!("{op}:bad-args"));
            }
            Ok(Value::Array(library::list_of_games(ctx)?))
        }
        // `SideloadGame.stop`: ends the tracked run of the named game (and a wine game's wine run and wineserver). An app the
        // library lacks has no executable, so nothing is touched and the answer is `null` (delta
        // `sideload-stop-unknown-app-is-a-no-op`).
        "sideload_stop" => {
            let (app_name,): (String,) = decode(op, args)?;
            launch::stop(ctx, steps, &app_name).await;
            Ok(Value::Null)
        }
        "sideload_uninstall" => {
            let request: uninstall::UninstallArgs = decode_one(op, args)?;
            let result = uninstall::uninstall(
                ctx,
                &request.app_name,
                request.delete_files,
                request.inputs(),
            )
            .await;
            Ok(result.to_value())
        }
        _ => Err(format!("{op}:unrouted")),
    }
}

/// The op wrapper (D-17): `work` runs holding a `Shutdown` registrant for exactly its lifetime and is raced against the
/// shutdown token, answering `<op>:shutdown` when cancelled and `<op>:panic` when it panics. Once shutdown has begun, `work`
/// is not started at all.
pub async fn guarded<F>(op: &str, ctx: &SideloadCtx, work: F) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let shutdown = ctx.shutdown();
    let _registrant = shutdown.register("sideload");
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

/// `futures::FutureExt::catch_unwind` for one future, without the crate: a panic in `poll` is an `Err(())` and the future is
/// never polled again.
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
