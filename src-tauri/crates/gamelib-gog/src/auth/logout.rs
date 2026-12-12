//! `GOGUser.logout` (`gog/user.ts` 395-430) and its macOS cookie wipe (user.ts 56-100) in Rust (92-17, D-17, D-20).
//!
//! **Order (the TS's, kept).** Every credential step runs first and with nothing awaited, so a sign-out whose caller never
//! waits for it still clears the account: the wiki cache and four gog caches (`clearCache(deps, 'gog', {keepInstalled})`; the
//! playtime queue is not one of them), the config store, gogdl's `auth.json`, the credential cache, the `signedOut` frame
//! (the TS `noteSignedOut('gog')`), then `Logging user out`. The only awaits are the cookie step's window calls, last. That is
//! stronger than legendary's order, which keeps tokens live while window calls are pending.
//!
//! **Cookie step.** macOS only (the shell's default-data-store fallback is the only live target): per host of
//! [`GOG_COOKIE_HOSTS`], a census of the jar (`cookies_for_domain`, a failure only a warning) and the domain-scoped clear
//! (`clear_cookies`), both with the label [`COOKIE_CLEAR_NO_WINDOW_LABEL`], which can never name a real window and so routes
//! the shell to its default-data-store fallback. The token is checked before each window call and each call is raced against
//! it. Only host names, counts and the seam's fixed words are logged, never a cookie or a JS error text (T-92-86).
//!
//! **What Rust reports that the TS did not (D-13).** A cookie wipe that failed or removed nothing from a jar that held
//! cookies is answered as [`LogoutError::CookiesRemain`] after the cleanup (delta `gog-logout-cookie-failure-answers-error`);
//! a step that fails no longer skips the rest, and an `auth.json` or a config store that remains is answered as such (delta
//! `gog-logout-cleanup-runs-every-step`). The answer is chosen after the whole cleanup ran: cancelled, then a remaining
//! `auth.json`, then a store, then cookies.
//!
//! **Shutdown.** The call holds a `gog-logout` registrant. A cancelled token stops the cookie step at its next boundary and
//! answers [`LogoutError::Cancelled`]; the credential side has already run.

use std::collections::HashSet;

use gamelib_core::login_window::{LoginFuture, LoginWindowError};
use gamelib_log::{Level, Prefix};
use gamelib_store::host::Origin;
use gamelib_store::json::Json;
use gamelib_store::ops::Op;
use tokio_util::sync::CancellationToken;

use super::credentials;
use super::frame::{send_sign_in_change, GogSignInChange};
use crate::ctx::{GogCtx, Platform};
use crate::stores::{cache, store, GogCache, GogStore};

/// `GOG_COOKIE_HOSTS`: the GOG-owned apex domain. The shell suffix-matches, so it covers every subdomain that may have set a
/// session cookie against it. Paired with the shell's `STORE_LOGOUT_COOKIE_DOMAINS` (92.1 takes this list for it).
pub const GOG_COOKIE_HOSTS: [&str; 1] = ["gog.com"];

/// A label that can never name a real window (`GOG_COOKIE_CLEAR_NO_WINDOW_LABEL`): GOG's login window is closed by the time
/// the sign-out runs, so the shell's `None` window lookup is made explicit and routes the cookie calls to the macOS
/// default-data-store fallback.
pub const COOKIE_CLEAR_NO_WINDOW_LABEL: &str = "gog-cookie-clear-no-window";

/// Why a finished sign-out is answered as failed (after the credential cleanup ran).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoutError {
    /// The macOS cookie wipe failed, or removed nothing from a jar that held cookies: a session may survive in the embed.
    CookiesRemain,
    /// gogdl's `auth.json` is still on disk: the account is known to remain.
    CredentialsRemain,
    /// A store the cleanup had to empty could not be: the account or a cache may remain.
    Store,
    /// The app began shutting down mid-wipe.
    Cancelled,
}

impl LogoutError {
    /// The text the op answers: fixed, never a path or a value.
    pub fn text(&self) -> String {
        match self {
            LogoutError::CookiesRemain => "gog_logout:cookies-remain",
            LogoutError::CredentialsRemain => "gog_logout:credentials-remain",
            LogoutError::Store => "gog_logout:store-unavailable",
            LogoutError::Cancelled => "gog_logout:cancelled",
        }
        .to_string()
    }
}

fn log(ctx: &GogCtx, prefix: Prefix, level: Level, message: &str) {
    ctx.launch.log_sink.general(prefix, level, message);
}

/// What the credential side left behind.
#[derive(Default)]
struct Remains {
    /// `auth.json` is still on disk.
    auth_json: bool,
    /// A store or cache could not be emptied.
    store: bool,
}

/// `installedGogLibrary`: the library entries whose game is installed. The cache keeps no install data of its own, so the
/// installed-games store names them (`installed.json`, `installed[].appName`; the library's `games[].app_name`).
fn installed_library_entries(ctx: &GogCtx) -> Vec<Json> {
    let installed: HashSet<String> = store(ctx, GogStore::Installed)
        .ok()
        .and_then(|installed| installed.get("installed"))
        .map(|list| match list {
            Json::Arr(games) => games
                .iter()
                .filter_map(|game| match game {
                    Json::Obj(fields) => fields
                        .get("appName")
                        .and_then(Json::as_str)
                        .map(str::to_string),
                    _ => None,
                })
                .collect(),
            _ => HashSet::new(),
        })
        .unwrap_or_default();
    let stored = cache(ctx, GogCache::Library)
        .ok()
        .and_then(|library| library.get_opt("games"));
    match stored {
        Some(Json::Arr(games)) => games
            .into_iter()
            .filter(|game| match game {
                Json::Obj(fields) => fields
                    .get("app_name")
                    .and_then(Json::as_str)
                    .is_some_and(|name| installed.contains(name)),
                _ => false,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `cache.clear()` of one gog cache.
fn clear_one(ctx: &GogCtx, which: GogCache) -> bool {
    cache(ctx, which).is_ok_and(|view| view.clear().is_ok())
}

/// `clearCache(deps, 'gog', { keepInstalled: true })`: the wiki cache and four of the five gog caches (not the playtime
/// queue). The installed games' library entries are read before anything is cleared and written back after the library clear,
/// so the clear still runs whole (a refresh that began earlier checks the clear before it commits) and an installed game,
/// which needs no account to launch, keeps its title and art (debug/signed-out-installed-games-hidden).
fn clear_caches(ctx: &GogCtx, remains: &mut Remains) {
    if let Err(error) =
        gamelib_info::wiki::clear_cache(&ctx.launch.info, gamelib_info::wiki::ClearArgs::default())
    {
        // `error` is the wiki op's own fixed `info_wiki_cache_clear:<word>`.
        log(
            ctx,
            Prefix::Backend,
            Level::Warning,
            &format!("Could not clear the wiki game info cache: {error}"),
        );
    }
    let kept = installed_library_entries(ctx);
    let mut ok = clear_one(ctx, GogCache::ApiInfo);
    ok &= clear_one(ctx, GogCache::Library);
    if !kept.is_empty() {
        // A failed write-back is only a library without the installed titles, not an account or cache that remains.
        let written = cache(ctx, GogCache::Library)
            .is_ok_and(|view| view.set("games", Json::Arr(kept)).is_ok());
        if !written {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                "GOG logout: the installed games' library entries could not be kept",
            );
        }
    }
    ok &= clear_one(ctx, GogCache::InstallInfo);
    ok &= clear_one(ctx, GogCache::Achievements);
    if !ok {
        remains.store = true;
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG logout: a cache could not be cleared",
        );
    }
}

/// `configStore.clear()`: the account, the flags, everything of the config store.
fn clear_config(ctx: &GogCtx, remains: &mut Remains) {
    let cleared = store(ctx, GogStore::Config)
        .is_ok_and(|config| config.apply(Op::Clear, Origin::Rust).is_ok());
    if !cleared {
        remains.store = true;
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG logout: the config store could not be cleared",
        );
    }
}

/// `if (existsSync(gogdlAuthConfig)) unlinkSync(gogdlAuthConfig)`. A failure is a fixed line (no path); whether the file
/// remains is read back from disk.
fn remove_auth_json(ctx: &GogCtx, remains: &mut Remains) {
    let path = &ctx.paths.auth_json;
    if path.exists() && std::fs::remove_file(path).is_err() && path.exists() {
        remains.auth_json = true;
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG logout: the gogdl auth file could not be removed",
        );
    }
}

/// The credential side: the security boundary, run in full whatever one step does, with nothing awaited.
fn clear_credentials(ctx: &GogCtx) -> Remains {
    let mut remains = Remains::default();
    clear_caches(ctx, &mut remains);
    clear_config(ctx, &mut remains);
    remove_auth_json(ctx, &mut remains);
    credentials::clear(ctx);
    // `noteSignedOut('gog')`: fences any probe that began before the sign-out and returns the outcome to pending.
    send_sign_in_change(ctx, GogSignInChange::SignedOut);
    log(ctx, Prefix::Gog, Level::Info, "Logging user out");
    remains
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

/// Races one window call against the shutdown token. The call was made when its future was created; a cancelled token drops
/// the pending future.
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

/// `clearGogCookiesForLogout`, macOS only: see the module comment.
async fn clear_cookies_step(ctx: &GogCtx, token: &CancellationToken) -> Result<(), CookieStop> {
    if ctx.platform != Platform::Mac {
        return Ok(());
    }
    // `loginWindowSeam.getOrThrow()`: with no window it fails before any window call.
    if !ctx.has_login_window() {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "GOG logout: cookie clear failed: no-window",
        );
        return Err(CookieStop::Remain);
    }
    for host in GOG_COOKIE_HOSTS {
        if token.is_cancelled() {
            return Err(CookieStop::Cancelled);
        }
        let census = ctx.login_window().cookies_for_domain(
            COOKIE_CLEAR_NO_WINDOW_LABEL.to_string(),
            host.to_string(),
            Vec::new(),
        );
        let before_total = match race(token, census).await {
            Ok(read) => Some(read.total),
            Err(StepError::Cancelled) => return Err(CookieStop::Cancelled),
            // A failed BEFORE-census never blocks the clear: it only disables the zero-against-non-empty warning.
            Err(StepError::Window(word)) => {
                log(
                    ctx,
                    Prefix::Gog,
                    Level::Warning,
                    &format!("GOG logout: cookie census failed for {host}: {word}"),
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
                    Prefix::Gog,
                    Level::Warning,
                    &format!("GOG logout: cookie clear failed: {word}"),
                );
                return Err(CookieStop::Remain);
            }
        };
        log(
            ctx,
            Prefix::Gog,
            Level::Info,
            &format!("GOG logout: cleared {deleted} cookie(s) for {host}"),
        );
        // wry's cookie delete is known to lie about deletion (WebKit bug #184938): `deleted` is the shell's own before/after
        // re-read. Zero against a non-empty census means the clear silently did nothing and must be surfaced.
        if let Some(before) = before_total.filter(|before| deleted == 0 && *before > 0) {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!(
                    "GOG logout: removed 0 cookies for {host} despite a non-empty before-census ({before})"
                ),
            );
            return Err(CookieStop::Remain);
        }
    }
    Ok(())
}

/// Signs out of GOG: see the module comment. The first poll runs every credential step and starts the first window call
/// before it first yields.
pub async fn logout(ctx: &GogCtx) -> Result<(), LogoutError> {
    let shutdown = ctx.shutdown();
    let _registrant = shutdown.register("gog-logout");
    let token = shutdown.token();

    let remains = clear_credentials(ctx);
    let cookies = clear_cookies_step(ctx, &token).await;

    match cookies {
        Err(CookieStop::Cancelled) => Err(LogoutError::Cancelled),
        _ if remains.auth_json => Err(LogoutError::CredentialsRemain),
        _ if remains.store => Err(LogoutError::Store),
        Err(CookieStop::Remain) => Err(LogoutError::CookiesRemain),
        Ok(()) => Ok(()),
    }
}
