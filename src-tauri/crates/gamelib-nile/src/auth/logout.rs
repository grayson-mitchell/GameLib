//! `NileUser.logout` (`nile/user.ts` 207-250) and its macOS cookie wipe (user.ts 56-100) in Rust (92.2-16, D-13).
//!
//! **Order (the TS's, kept).** `nile auth --logout` runs first (abort id `nile-logout`); an abort by the app quit is
//! logged and the cleanup still runs. Then every credential step, with nothing awaited, so a sign-out whose caller never
//! waits for it still signs out: the leftover `current_user.json`, the wiki game info cache, the sign-in epoch and the
//! `signedOut` frame (the TS `noteSignedOut('nile')`). The only awaits after the run are the cookie step's window calls,
//! last.
//!
//! **The store half (92.2-17).** The TS cleared `userData` and `expired` from `nileConfigStore` and emptied the nile library
//! and install-info stores, putting the installed games' entries back (`clearCache('nile', { keepInstalled })`). The nile
//! stores are declared in `library::stores`, so Rust does the same, in the TS's order: `userData`, the caches, the wiki cache,
//! `expired`, then the `signedOut` frame, which tells the TS owner. (`userData` is the TS owner's copy of the account; Rust's
//! is `current_user.json`.)
//!
//! **Cookie step.** macOS only (the shell's default-data-store fallback is the only live target): per host of
//! [`AMAZON_COOKIE_HOSTS`], a census of the jar and the domain-scoped clear, both with the label
//! [`COOKIE_CLEAR_NO_WINDOW_LABEL`], which can never name a real window and so routes the shell to its default-data-store
//! fallback. The token is checked before each window call and each call is raced against it. Only host names, counts and
//! the seam's fixed words are logged. With no login window installed (the CLI) the step is skipped and says so.
//!
//! **Where Rust differs from the TS** (each a named delta in `golden/auth/deltas.json`):
//!
//! - `nile-logout-error-fixed-words`: the TS logged the JavaScript `Error` text of a rejected window call or a missing
//!   seam; Rust logs the seam's fixed word (`failed`, `no-window`);
//! - `nile-logout-cookie-failure-answers-error`: a cookie clear that failed, or removed nothing from a jar that held
//!   amazon.com cookies (the census's matched count; other sites' cookies are not the store's), was a log line and `null`
//!   in the TS; Rust answers `nile_logout:cookies-remain` after the whole cleanup ran, as gamelib-gog does;
//! - `nile-logout-removes-a-leftover-account-file`: `nile auth --logout` needs the stored token, so with a token nile
//!   cannot decrypt it fails and leaves `current_user.json` behind, which the TS never looked at and which kept the user
//!   unable to sign in again (the `amazon-sign-in-dead-end` todo). Rust removes the file whatever the run did, and answers
//!   `nile_logout:credentials-remain` when it cannot;
//! - `nile-logout-cleanup-runs-after-a-run-that-could-not-start`: a nile that could not start made the TS reject before
//!   any cleanup; Rust logs a fixed line and runs the cleanup.

use std::sync::Arc;

use gamelib_core::login_window::{LoginFuture, LoginWindowError};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use tokio_util::sync::CancellationToken;

use super::login::signed_out;
use super::user;
use crate::command::NileCommand;
use crate::ctx::{NileCtx, Platform};
use crate::library::stores;
use crate::runner::{run_nile, RunOptions};

/// `AMAZON_COOKIE_HOSTS`: the Amazon-owned apex domain. The shell suffix-matches, so it covers `www.amazon.com`, the host
/// Amazon's own login flow runs on. Paired with the shell's `STORE_LOGOUT_COOKIE_DOMAINS`.
pub const AMAZON_COOKIE_HOSTS: [&str; 1] = ["amazon.com"];

/// A label that can never name a real window (`AMAZON_COOKIE_CLEAR_NO_WINDOW_LABEL`): Amazon's login window is closed by
/// the time the sign-out runs, so the shell's `None` window lookup is made explicit and routes the cookie calls to the
/// macOS default-data-store fallback.
pub const COOKIE_CLEAR_NO_WINDOW_LABEL: &str = "amazon-cookie-clear-no-window";

/// Why a finished sign-out is answered as failed (after the cleanup ran).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoutError {
    /// The macOS cookie wipe failed, or removed nothing from a jar that held amazon.com cookies: a session may survive in
    /// the embed.
    CookiesRemain,
    /// `current_user.json` is still on disk: the account is known to remain.
    CredentialsRemain,
    /// The app began shutting down mid-wipe.
    Cancelled,
}

impl LogoutError {
    /// The text the op answers: fixed, never a path or a value.
    pub fn text(&self) -> String {
        match self {
            LogoutError::CookiesRemain => "nile_logout:cookies-remain",
            LogoutError::CredentialsRemain => "nile_logout:credentials-remain",
            LogoutError::Cancelled => "nile_logout:cancelled",
        }
        .to_string()
    }
}

fn log(ctx: &NileCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Nile, level, message);
}

/// Why one window call produced nothing.
enum StepError {
    /// The seam's fixed word (`failed`, `no-window`, ...).
    Window(&'static str),
    /// The app began shutting down.
    Cancelled,
}

impl From<LoginWindowError> for StepError {
    fn from(error: LoginWindowError) -> StepError {
        StepError::Window(error.0)
    }
}

/// Races one window call against the shutdown token. The call was made when its future was created; a cancelled token
/// drops the pending future.
async fn race<T>(token: &CancellationToken, call: LoginFuture<T>) -> Result<T, StepError> {
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(StepError::Cancelled),
        done = call => done.map_err(StepError::from),
    }
}

/// How the cookie step ended when it did not complete.
enum CookieStop {
    /// A session cookie may remain.
    Remain,
    Cancelled,
}

/// `clearAmazonCookiesForLogout`, macOS only: see the module comment.
async fn clear_cookies_step(ctx: &NileCtx, token: &CancellationToken) -> Result<(), CookieStop> {
    if ctx.platform != Platform::Mac {
        return Ok(());
    }
    // `loginWindowSeam.getOrThrow()`: with no window there is nothing to clear and no window call is made.
    if !ctx.has_login_window() {
        log(
            ctx,
            Level::Warning,
            "Amazon logout: cookie clear failed: no-window",
        );
        return Ok(());
    }
    for host in AMAZON_COOKIE_HOSTS {
        if token.is_cancelled() {
            return Err(CookieStop::Cancelled);
        }
        let census = ctx.login_window().cookies_for_domain(
            COOKIE_CLEAR_NO_WINDOW_LABEL.to_string(),
            host.to_string(),
            Vec::new(),
        );
        // Count the matched cookies only: the census's total counts every domain in the app's jar, and only the matched
        // cookies are this store's session (G-92.2-6).
        let before_matched = match race(token, census).await {
            Ok(read) => Some(read.matched.len() as u64),
            Err(StepError::Cancelled) => return Err(CookieStop::Cancelled),
            // A failed BEFORE-census never blocks the clear: it only disables the zero-against-non-empty warning.
            Err(StepError::Window(word)) => {
                log(
                    ctx,
                    Level::Warning,
                    &format!("Amazon logout: cookie census failed for {host}: {word}"),
                );
                None
            }
        };

        if token.is_cancelled() {
            return Err(CookieStop::Cancelled);
        }
        let clear = ctx
            .login_window()
            .clear_cookies(COOKIE_CLEAR_NO_WINDOW_LABEL.to_string(), host.to_string());
        let deleted = match race(token, clear).await {
            Ok(deleted) => deleted,
            Err(StepError::Cancelled) => return Err(CookieStop::Cancelled),
            Err(StepError::Window(word)) => {
                log(
                    ctx,
                    Level::Warning,
                    &format!("Amazon logout: cookie clear failed: {word}"),
                );
                return Err(CookieStop::Remain);
            }
        };
        log(
            ctx,
            Level::Info,
            &format!("Amazon logout: cleared {deleted} cookie(s) for {host}"),
        );
        // wry's cookie delete is known to lie about deletion (WebKit bug #184938): `deleted` is the shell's own
        // before/after re-read. Zero against a non-empty census means the clear silently did nothing.
        if let Some(before) = before_matched.filter(|before| deleted == 0 && *before > 0) {
            log(
                ctx,
                Level::Warning,
                &format!(
                    "Amazon logout: removed 0 cookies for {host} despite a non-empty before-census ({before})"
                ),
            );
            return Err(CookieStop::Remain);
        }
    }
    Ok(())
}

/// The wiki game info cache, cleared with the account (the TS `clearCache`'s Rust clear). A refusal is a warning.
fn clear_wiki_cache(ctx: &NileCtx) {
    if let Err(error) =
        gamelib_info::wiki::clear_cache(&ctx.launch.info, gamelib_info::wiki::ClearArgs::default())
    {
        // `error` is the wiki op's own fixed `info_wiki_cache_clear:<word>`.
        log(
            ctx,
            Level::Warning,
            &format!("Could not clear the wiki game info cache: {error}"),
        );
    }
}

/// Signs out of Amazon: see the module comment.
pub async fn logout(ctx: &NileCtx, host: &RunnerHost) -> Result<(), LogoutError> {
    let shutdown = ctx.shutdown();
    let _registrant = shutdown.register("nile-logout");
    let token = shutdown.token();

    match run_nile(
        ctx,
        &NileCommand::Logout,
        RunOptions::default(),
        host,
        Arc::new(NullSink),
    )
    .await
    {
        Ok(res) if res.abort == Some(true) => log(
            ctx,
            Level::Error,
            "Failed to logout: CLI call aborted by app quit -- credential-side cleanup still ran",
        ),
        Ok(_) => {}
        Err(error) => log(
            ctx,
            Level::Error,
            &format!("Failed to logout: nile could not run: {}", error.text()),
        ),
    }

    // The credential side is the security boundary: run in full whatever the run did, with nothing awaited.
    let account_remains = match user::remove_user_file(ctx) {
        Ok(_) => false,
        Err(_) => {
            log(
                ctx,
                Level::Error,
                "Amazon logout: the stored account file could not be removed",
            );
            true
        }
    };
    // The TS owner's copy of the account goes, and the nile caches are emptied with the installed games' entries put back
    // (`clearCache('nile', { keepInstalled: true })`: an installed game needs no account to launch, and the library list is
    // where its title and art live), then the expiry flag goes.
    stores::delete_config_key(ctx, stores::USER_DATA_KEY);
    if !stores::clear_cache(ctx, true) {
        log(
            ctx,
            Level::Warning,
            "Could not clear the nile library caches",
        );
    }
    clear_wiki_cache(ctx);
    stores::delete_config_key(ctx, stores::EXPIRED_KEY);
    // `noteSignedOut('nile')`: fences any probe that began before the sign-out and returns the outcome to pending.
    signed_out(ctx);

    let cookies = clear_cookies_step(ctx, &token).await;
    match cookies {
        Err(CookieStop::Cancelled) => Err(LogoutError::Cancelled),
        _ if account_remains => Err(LogoutError::CredentialsRemain),
        Err(CookieStop::Remain) => Err(LogoutError::CookiesRemain),
        Ok(()) => Ok(()),
    }
}
