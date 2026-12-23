//! `LegendaryUser.logout` (`user.ts` 182-727) in Rust (91.1-09, D-10).
//!
//! The order, as the TS has it and the `golden/logout` replay pins: `auth --delete` (abort id `legendary-logout`, message
//! prefix `Logging out`), the storage step, the cookie step, then the credential cleanup: the stored `userInfo` deleted,
//! the wiki cache and the three legendary caches cleared, `legendary cleanup` started (abort id `legandary-cleanup`, the
//! historical spelling) and the `expired` flag deleted. The library list is the one cache not left empty: the entries of the
//! installed titles are written back, since they need no account (debug/signed-out-installed-games-hidden).
//!
//! The cookie step is the only fatal step: a storage failure, a census failure, a verification failure and a close failure
//! are logged and the run goes on, and a cookie failure is returned after the cleanup, unless `auth --delete` was aborted
//! (the app is exiting then, and the TS resolves). The credential cleanup runs on every path: a missing login window
//! (Phase 39 CR-01), a failed step and a shutdown.
//!
//! Shutdown: the call holds a `legendary-logout` registrant, checks the shutdown token at every step boundary and races
//! each pending window call against it. A cancelled logout stops at the next boundary, closes the window it opened, still
//! runs the credential cleanup, and returns [`LogoutError::Cancelled`].
//!
//! `noteSignedOut('legendary')` is the TS handler's (91.1-12, D-25), not this function's.

use std::sync::Arc;

use gamelib_info::cache_view::CacheParams;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::table::row_for_key;
use tokio::task::JoinHandle;

use super::wipe::{clear_cookies_step, clear_storage_step, StepError};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::library::ReadBounds;
use crate::runner::{run_legendary, RunOptions};
use crate::stores::{self, GAME_INFO, INSTALL_INFO};

/// The abort id of the `auth --delete` run (the app's quit path aborts it).
pub const LOGOUT_ABORT_ID: &str = "legendary-logout";
/// The abort id of the fire-and-forget `cleanup`. The spelling is historical and abort ids are matched by string.
pub const CLEANUP_ABORT_ID: &str = "legandary-cleanup";

/// What a finished logout leaves behind.
#[derive(Debug)]
pub struct LogoutOutcome {
    /// `auth --delete` was aborted (the app is quitting).
    pub aborted: bool,
}

/// Why a logout is reported as failed (after the credential cleanup ran).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogoutError {
    /// The cookie step failed: the TS message of a verdict, or the window's fixed word.
    Cookies(String),
    /// `auth --delete` failed and `user.json` is still there: sign-out must not claim success with the account left.
    CredentialsRemain,
    /// The app began shutting down mid-wipe.
    Cancelled,
    /// A store the cleanup had to change could not be (the account or a cache may remain).
    Store,
}

impl LogoutError {
    /// The text the op answers: fixed, never a path or a value.
    pub fn text(&self) -> String {
        match self {
            LogoutError::Cookies(text) => text.clone(),
            LogoutError::CredentialsRemain => "legendary_logout:credentials-remain".to_string(),
            LogoutError::Cancelled => "legendary_logout:cancelled".to_string(),
            LogoutError::Store => "legendary_logout:store-unavailable".to_string(),
        }
    }
}

/// Deletes `key` from the user-state store `row_key` (`<dir>/config`), as `Origin::Rust` so the sidecar's mirror is told.
pub(super) fn delete_stored(ctx: &LegendaryCtx, row_key: &str, dir: &str, key: &str) -> bool {
    let Some(row) = row_for_key(row_key) else {
        return false;
    };
    let engine = &ctx.launch.engine;
    let path = engine.paths.user_data.join(dir).join("config.json");
    match engine.host.open_row(row, path) {
        Ok(store) => store.remove(key).is_ok(),
        Err(_) => false,
    }
}

fn clear_cache(ctx: &LegendaryCtx, params: CacheParams) -> bool {
    crate::stores::clear(ctx, params).is_ok()
}

/// The run options of `legendary cleanup`: the historical abort id, no log prefix, no observer. The logout's
/// fire-and-forget run and the `legendary_cleanup` op (91.2-10) both start from these, so there is one cleanup spelling.
pub(crate) fn cleanup_options() -> RunOptions {
    RunOptions {
        abort_id: Some(CLEANUP_ABORT_ID.to_string()),
        log_message_prefix: None,
        log_targets: Vec::new(),
        observe: false,
        skip_error_handler: false,
        idle_timeout: Some(ReadBounds::DEFAULT.idle),
        ..Default::default()
    }
}

/// Starts `legendary cleanup` as a task of its own. It holds a `legendary-cleanup` registrant until the run ends, and the
/// run is ended by the shutdown handling of `call_runner`, or when it prints nothing for the D-51 idle bound.
fn start_cleanup(ctx: &LegendaryCtx, host: &RunnerHost) -> JoinHandle<()> {
    let registrant = ctx.launch.engine.shutdown.register("legendary-cleanup");
    let ctx = ctx.clone();
    let host = host.clone();
    tokio::spawn(async move {
        let _registrant = registrant;
        let command = LegendaryCommand::plain("cleanup");
        // Fire and forget: the result is never read, as the TS never read it.
        let _ = run_legendary(&ctx, &command, cleanup_options(), &host, Arc::new(NullSink)).await;
    })
}

/// The credential-side cleanup: the security boundary, run on every path. Answers whether every store change held.
fn credential_cleanup(ctx: &LegendaryCtx, host: &RunnerHost) -> (bool, JoinHandle<()>) {
    let mut stored = delete_stored(ctx, "store/config", "store", "userInfo");
    // `clearCache(deps, 'legendary')`: the wiki cache (Rust's), then the three legendary caches.
    if let Err(error) =
        gamelib_info::wiki::clear_cache(&ctx.launch.info, gamelib_info::wiki::ClearArgs::default())
    {
        ctx.log_as(
            Prefix::Backend,
            Level::Warning,
            &format!("Could not clear the wiki game info cache: {error}"),
        );
    }
    for params in [INSTALL_INFO, GAME_INFO] {
        stored &= clear_cache(ctx, params);
    }
    // The library list is cleared whole and the INSTALLED titles' entries written back: they need no account, and the list
    // is where their title and art live (debug/signed-out-installed-games-hidden). A failed write-back is only a library
    // without them, not an account or cache that remains, so it is logged and does not fail the sign-out.
    match stores::clear_library_keeping_installed(ctx) {
        Ok(stores::LibraryKept::Written) => {}
        Ok(stores::LibraryKept::WriteBackFailed) => ctx.log(
            Level::Warning,
            "Legendary logout: the installed games' library entries could not be kept",
        ),
        Err(_) => stored = false,
    }
    let cleanup = start_cleanup(ctx, host);
    stored &= delete_stored(ctx, "legendary_store/config", "legendary_store", "expired");
    if !stored {
        ctx.log(
            Level::Error,
            "Legendary logout: a stored account or cache could not be cleared",
        );
    }
    (stored, cleanup)
}

/// Signs out of Epic: see the module comment. `host` is the runner host the shell or the CLI hands every runner op. The
/// fire-and-forget `legendary cleanup` is left to run (it holds its own registrant).
pub async fn logout(ctx: &LegendaryCtx, host: &RunnerHost) -> Result<LogoutOutcome, LogoutError> {
    logout_tracked(ctx, host).await.0
}

/// [`logout`], also handing back the `legendary cleanup` task so a caller (a test) can wait for it to end. It is handed back
/// on every path, an error one included.
pub async fn logout_tracked(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
) -> (Result<LogoutOutcome, LogoutError>, JoinHandle<()>) {
    let shutdown = &ctx.launch.engine.shutdown;
    let _registrant = shutdown.register("legendary-logout");
    let token = shutdown.token();

    let command = LegendaryCommand::plain("auth").flag("--delete");
    let ran = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(LOGOUT_ABORT_ID.to_string()),
            log_message_prefix: Some("Logging out".to_string()),
            log_targets: Vec::new(),
            observe: false,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await;
    let (aborted, delete_failed) = match &ran {
        Ok(res) => {
            if let Some(error) = &res.error {
                ctx.log(Level::Error, &format!("Failed to logout: {error}"));
            } else if res.abort == Some(true) {
                ctx.log(Level::Error, "Failed to logout: abort by user");
            }
            (res.abort == Some(true), res.error.is_some())
        }
        // The run could not start: nothing was deleted. The wipe and the cleanup still go on.
        Err(error) => {
            ctx.log(Level::Error, &format!("Failed to logout: {}", error.text()));
            (false, true)
        }
    };

    let mut cancelled = token.is_cancelled();
    let mut fatal: Option<String> = None;
    if !cancelled {
        match clear_storage_step(ctx, &token).await {
            Ok(()) => {}
            Err(StepError::Cancelled) => cancelled = true,
            Err(error) => ctx.log(
                Level::Warning,
                &format!(
                    "Legendary logout cookie-clear step clearEpicStorage failed (continuing): {}",
                    error.text()
                ),
            ),
        }
    }
    if !cancelled {
        match clear_cookies_step(ctx, &token).await {
            Ok(()) => {}
            Err(StepError::Cancelled) => cancelled = true,
            Err(error) => {
                let text = error.text();
                ctx.log(
                    Level::Error,
                    &format!(
                        "Legendary logout step clearEpicCookies FAILED (logout will report failure): {text}"
                    ),
                );
                fatal = Some(text);
            }
        }
    }

    let (stored, cleanup) = credential_cleanup(ctx, host);

    let result = if cancelled {
        Err(LogoutError::Cancelled)
    } else if let Some(text) = fatal.filter(|_| !aborted) {
        // An abort resolves, as the TS does: the app is exiting and nobody observes the rejection.
        Err(LogoutError::Cookies(text))
    } else if delete_failed && !aborted && ctx.paths.user_json.exists() {
        // `auth --delete` failed and legendary's own account file is still there: the account is known to remain.
        Err(LogoutError::CredentialsRemain)
    } else if !stored {
        Err(LogoutError::Store)
    } else {
        Ok(LogoutOutcome { aborted })
    };
    (result, cleanup)
}
