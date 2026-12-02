//! Awaitable entry points onto the steamcm runtime (Phase 90, P-06).
//!
//! The synchronous facade (`crate::facade`) drives every call with `block_on_guarded`, which
//! refuses (`steamcm:nested-runtime`) from inside any tokio runtime. A native handler runs on a
//! tokio thread, so it cannot use that surface. Each function here spawns the same `Core` call
//! onto the crate's own runtime and awaits the `JoinHandle`, so it is awaitable from any runtime
//! and never blocks the caller's worker. A plain worker thread (the shell's rustInvoke handlers)
//! drives one of these futures with [`block_on`].
//!
//! Secret hygiene (T-28-04): no argument, token, password, guard code or key is ever formatted
//! into a log line or an error. A join error (the task panicked or the runtime is shutting down)
//! maps to the fixed `steamcm:join`.

use std::future::Future;

use serde_json::Value;

use crate::facade::core;
use crate::runtime::{block_on_guarded, runtime};

/// The reply when the spawned task did not complete (a panic, or the runtime shutting down).
pub const JOIN_FAILED: &str = "steamcm:join";

/// Spawn `f` on the steamcm runtime and await its result. T-28-04: nothing is formatted.
async fn on_runtime<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    runtime()
        .spawn(f)
        .await
        .map_err(|_| JOIN_FAILED.to_string())
}

/// Run `f` to completion from a plain thread that is not inside any tokio runtime. From inside one
/// it answers `Err("steamcm:nested-runtime")`, as the sync facade does.
pub fn block_on<F: Future>(f: F) -> Result<F::Output, String> {
    block_on_guarded(f)
}

/// `steamcm_session_status`. T-28-04: no argument is logged.
pub async fn session_status() -> Result<Value, String> {
    on_runtime(async { core().session_status().await }).await
}
