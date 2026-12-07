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
//! maps to the fixed `steamcm:join`. Every function below carries that rule; none derives `Debug`
//! on an argument.

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::facade::{core, http_client};
use crate::refresh::{store_http::STEAM_STORE_API, RefreshArgs};
use crate::runtime::{block_on_guarded, runtime};
use crate::session::{LeaseId, RestoreOutcome, RestoreTrigger};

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

/// `steamcm_configure`. Idempotent: the first folder wins. On macOS it needs the wrap host
/// (`facade::set_wrap_host`) first and answers `steamcm:wrap-host-missing` without it. T-28-04.
pub async fn configure(app_folder: String) -> Result<Value, String> {
    let folder = PathBuf::from(app_folder);
    on_runtime(async move { core().configure(folder) }).await??;
    Ok(json!({}))
}

/// Run `f` on the steamcm runtime and wait for its output on the calling thread (Phase 90.1, A1).
///
/// Legal from a plain thread and from a `spawn_blocking` worker of any runtime, where
/// [`block_on`] answers `steamcm:nested-runtime`: the future is spawned onto the steamcm runtime
/// and the output comes back through a oneshot that the caller waits on with `blocking_recv`.
/// It must never be called from inside an async task (a runtime worker): the wait would block that
/// worker, and tokio panics rather than let it. A dropped sender (the task panicked or the runtime
/// is shutting down) maps to the fixed `steamcm:join`. T-28-04: nothing is formatted.
pub fn call_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    runtime().spawn(async move {
        // The receiver is gone only when the caller's thread died; there is no one left to tell.
        let _ = tx.send(f.await);
    });
    rx.blocking_recv().map_err(|_| JOIN_FAILED.to_string())
}

/// `steamcm_session_acquire`. The refresh token is a secret: never logged (T-28-04).
pub async fn session_acquire(
    refresh_token: String,
    reason: String,
    logon_id: u32,
) -> Result<Value, String> {
    on_runtime(async move {
        core()
            .session_acquire(refresh_token, reason, logon_id)
            .await
    })
    .await
}

/// `steamcm_session_acquire_open`. T-28-04: no argument is logged.
pub async fn session_acquire_open(reason: String) -> Result<Value, String> {
    on_runtime(async move { core().session_acquire_open(reason).await }).await
}

/// `steamcm_session_release`. T-28-04: no argument is logged.
pub async fn session_release(lease: LeaseId) -> Result<Value, String> {
    on_runtime(async move { core().session_release(lease) }).await
}

/// `steamcm_session_ensure_connected`. T-28-04: no argument is logged.
pub async fn session_ensure_connected() -> Result<Value, String> {
    on_runtime(async { core().session_ensure_connected().await }).await
}

/// `steamcm_session_logout`. T-28-04: no argument is logged.
pub async fn session_logout() -> Result<Value, String> {
    on_runtime(async { core().session_logout().await }).await
}

/// `steamcm_session_status`. T-28-04: no argument is logged.
pub async fn session_status() -> Result<Value, String> {
    on_runtime(async { core().session_status().await }).await
}

/// `steamcm_licenses`. T-28-04: no argument is logged.
pub async fn licenses(lease: LeaseId) -> Result<Value, String> {
    on_runtime(async move { core().licenses(lease).await }).await
}

/// `steamcm_product_info` (signed-in PICS). Access tokens in the reply are secrets: nothing is
/// logged or formatted (T-28-04).
pub async fn product_info(
    lease: LeaseId,
    apps: Vec<u32>,
    packages: Vec<u32>,
    incl_tokens: bool,
) -> Result<Value, String> {
    on_runtime(async move {
        core()
            .product_info(lease, apps, packages, incl_tokens)
            .await
    })
    .await
}

/// `steamcm_depot_key`. The key in the reply is a secret: nothing is logged or formatted (T-28-04).
pub async fn depot_key(lease: LeaseId, app_id: u32, depot_id: u32) -> Result<Value, String> {
    on_runtime(async move { core().depot_key(lease, app_id, depot_id).await }).await
}

/// `steamcm_manifest_request_code`. The request code in the reply is a secret: nothing is logged or
/// formatted (T-28-04).
pub async fn manifest_request_code(
    lease: LeaseId,
    app_id: u32,
    depot_id: u32,
    manifest_id: String,
    branch: String,
) -> Result<Value, String> {
    on_runtime(async move {
        core()
            .manifest_request_code(lease, app_id, depot_id, manifest_id, branch)
            .await
    })
    .await
}

/// `steamcm_content_servers`. CDN hosts are never logged (T-28-04).
pub async fn content_servers(lease: LeaseId, app_id: Option<u32>) -> Result<Value, String> {
    on_runtime(async move { core().content_servers(lease, app_id).await }).await
}

/// `steamcm_anon_product_info` (anonymous PICS). T-28-04: no argument is logged.
pub async fn anon_product_info(
    apps: Vec<u32>,
    packages: Vec<u32>,
    incl_tokens: bool,
) -> Result<Value, String> {
    on_runtime(async move { core().anon_product_info(apps, packages, incl_tokens).await }).await
}

/// `steamcm_personas`. T-28-04: no argument is logged.
pub async fn personas(lease: LeaseId, steam_ids: Vec<u64>) -> Result<Value, String> {
    on_runtime(async move { core().personas(lease, steam_ids).await }).await
}

/// `steamcm_redeem_key`. The product key is a secret: never logged (T-28-04). Non-idempotent: after
/// a rebuilt connection the reply is `ambiguous`, never a resend.
pub async fn redeem_key(lease: LeaseId, key: String) -> Result<Value, String> {
    on_runtime(async move { core().redeem_key(lease, key).await }).await
}

/// `steamcm_anon_close`. T-28-04: no argument is logged.
pub async fn anon_close(reason: String) -> Result<Value, String> {
    on_runtime(async move { core().anon_close(&reason) }).await
}

/// `steamcm_signin_qr_start`. T-28-04: no argument is logged.
pub async fn signin_qr_start() -> Result<Value, String> {
    on_runtime(async { core().signin_qr_start().await }).await
}

/// `steamcm_signin_credentials_start`. The password is a secret: never logged (T-28-04).
pub async fn signin_credentials_start(
    account_name: String,
    password: String,
) -> Result<Value, String> {
    on_runtime(async move {
        core()
            .signin_credentials_start(account_name, password)
            .await
    })
    .await
}

/// `steamcm_signin_guard_submit`. The guard code is a secret: never logged (T-28-04).
pub async fn signin_guard_submit(flow_id: String, code: String) -> Result<Value, String> {
    on_runtime(async move { core().signin_guard_submit(flow_id, code).await }).await
}

/// `steamcm_signin_status`. T-28-04: no argument is logged.
pub async fn signin_status(flow_id: String) -> Result<Value, String> {
    on_runtime(async move { core().signin_status(&flow_id) }).await
}

/// `steamcm_signin_cancel`. T-28-04: no argument is logged.
pub async fn signin_cancel(flow_id: String) -> Result<Value, String> {
    on_runtime(async move { core().signin_cancel(&flow_id) }).await
}

/// `steamcm_wrap_restore_if_owed`. T-28-04: no argument is logged.
pub async fn wrap_restore_if_owed(trigger: RestoreTrigger) -> Result<Value, String> {
    on_runtime(async move { core().wrap_restore_if_owed(trigger).await }).await
}

/// `steamcm_refresh`, the whole Refresh (D-12): owned apps, PICS capture and store enrichment. The
/// store client and base URL are the process's, as the sync facade uses. T-28-04.
pub async fn refresh_library(args: RefreshArgs) -> Result<Value, String> {
    on_runtime(async move {
        core()
            .refresh_library(http_client(), STEAM_STORE_API, args)
            .await
    })
    .await
}

/// Cancel the sign-in flows, close the anonymous connection, close the signed-in session and pay any
/// owed go-online, all within `bound`. T-28-04: no argument is logged.
pub async fn shutdown_all(bound: Duration) -> Result<RestoreOutcome, String> {
    on_runtime(async move { core().shutdown_all(bound).await }).await
}
