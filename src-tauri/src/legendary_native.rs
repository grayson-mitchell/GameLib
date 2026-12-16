//! The native channels of the `legendary` slice (Phase 91.1, 91.1-20, D-22): Epic's sign-in state reads the renderer asks
//! on every Accounts screen and at boot, answered by the shell from Rust over the installed `LegendaryCtx`. The sidecar
//! registers none of them (one owner, D-12).
//!
//! `isLoggedIn` is whether legendary's `user.json` exists, `getUserInfo` the signed-in account (and the stored `userInfo`
//! kept in step with it), `getEpicGamesStatus` whether the Epic status page says the service is down. 91.1-21 adds
//! `getGameOverride` (the overrides document the install dialog reads), `getGameSdl` (a title's selective-download list)
//! and `egsSync` (the Epic Games Launcher sync toggle), each over the crate's own op.
//! 91.2-06 adds `readConfig` (the renderer's library and user read, research gap 3) and, for the three sign-in state reads above, the D-53
//! once-per-boot "answered on the native path" Info line.
//!
//! The slice is invoke-only for now, so it has no FIFO worker (a send in a later plan adds one). Each handler validates its
//! arguments first, so a bad call is rejected the same way before and after the context is installed, then answers
//! `<op>:not-ready` until [`legendary_dispatch::install`] has run. The renderer's arguments never reach a log line or an
//! error (T-91.1-44): a rejected call is the fixed invalid-args marker.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_log::Level;
use serde_json::{json, Value};

use crate::launch_dispatch::runner_host;
use crate::legendary_dispatch::{legendary_ctx, os_user_name};
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};
use crate::signin_dispatch;

/// D-53 (91.2-06): the line logged, once per boot, the first time a channel answers on the native path, so the app log shows
/// the answer came from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds (T-91.2-14).
const IS_LOGGED_IN_NOTE: &str = "isLoggedIn answered on the native path";
const GET_USER_INFO_NOTE: &str = "getUserInfo answered on the native path";
const GET_EPIC_GAMES_STATUS_NOTE: &str = "getEpicGamesStatus answered on the native path";
const LOGIN_NOTE: &str = "login answered on the native path";
const LOGOUT_LEGENDARY_NOTE: &str = "logoutLegendary answered on the native path";

/// Whether each of the three channels has logged its [`IS_LOGGED_IN_NOTE`] line in this process.
static IS_LOGGED_IN_NOTED: AtomicBool = AtomicBool::new(false);
static GET_USER_INFO_NOTED: AtomicBool = AtomicBool::new(false);
static GET_EPIC_GAMES_STATUS_NOTED: AtomicBool = AtomicBool::new(false);
static LOGIN_NOTED: AtomicBool = AtomicBool::new(false);
static LOGOUT_LEGENDARY_NOTED: AtomicBool = AtomicBool::new(false);

/// Awaits `answer` and, when it is a successful answer (not a rejected argument, a not-ready context or a failure) and `noted`
/// has not been set, sets it and logs `line` at Info under the Legendary prefix through the context. Only the first answer of a
/// process logs; a call with no installed context logs nothing.
async fn noting_first_answer<F>(
    ctx: Option<Arc<LegendaryCtx>>,
    noted: &AtomicBool,
    line: &str,
    answer: F,
) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let result = answer.await;
    if result.is_ok() {
        if let Some(ctx) = ctx {
            if !noted.swap(true, Ordering::SeqCst) {
                ctx.log(Level::Info, line);
            }
        }
    }
    result
}

/// Every channel here takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// The body of the native `isLoggedIn` handler over a given context: whether `<config>/user.json` exists
/// (`LegendaryUser.isLoggedIn`). One file existence check, so it runs inline.
async fn is_logged_in_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("isLoggedIn", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_is_logged_in:not-ready".to_string())?;
    Ok(Value::Bool(gamelib_legendary::disk::user::is_logged_in(
        &ctx.paths,
    )))
}

/// The native `isLoggedIn` handler (slice `legendary`, D-22): `true` when Epic's `user.json` exists.
pub(crate) fn is_logged_in(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(is_logged_in_noting(
        legendary_ctx().cloned(),
        &IS_LOGGED_IN_NOTED,
        args,
    ))
}

/// [`is_logged_in_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn is_logged_in_noting(
    ctx: Option<Arc<LegendaryCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        IS_LOGGED_IN_NOTE,
        is_logged_in_over(ctx, args),
    )
    .await
}

/// The body of the native `getUserInfo` handler over a given context and OS user source: `LegendaryUser.getUserInfo`, which reads
/// `user.json`, stores the account as `userInfo` and answers `{ account_id, displayName, user }`, or answers nothing for a signed-out
/// account (the stored `userInfo` deleted) and for a `user.json` that does not parse (logged, the stored one kept). Nothing is the JSON
/// `null` the renderer reads as `undefined`, as `humbleGetUserInfo` does. The OS user (a passwd lookup) and the file and store work run
/// on the blocking pool, under the crate's shutdown registrant.
async fn user_info_over(
    ctx: Option<Arc<LegendaryCtx>>,
    os_user: fn() -> String,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getUserInfo", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_user_info:not-ready".to_string())?;
    let blocking_ctx = Arc::clone(&ctx);
    gamelib_legendary::guarded("legendary_user_info", &ctx, async move {
        tauri::async_runtime::spawn_blocking(move || {
            let user = os_user();
            gamelib_legendary::auth::user_info::get_user_info(&blocking_ctx, &user)
                .map_or(Value::Null, |info| info.to_value())
        })
        .await
        .map_err(|_| "legendary_user_info:failed".to_string())
    })
    .await
}

/// The native `getUserInfo` handler (slice `legendary`, D-22): the signed-in Epic account, or `null` (the TypeScript's `undefined`).
pub(crate) fn get_user_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(user_info_noting(
        legendary_ctx().cloned(),
        os_user_name,
        &GET_USER_INFO_NOTED,
        args,
    ))
}

/// [`user_info_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn user_info_noting(
    ctx: Option<Arc<LegendaryCtx>>,
    os_user: fn() -> String,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_USER_INFO_NOTE,
        user_info_over(ctx, os_user, args),
    )
    .await
}

/// The body of the native `getEpicGamesStatus` handler over a given context: `isEpicServiceOffline` for the Epic Games Store, through the
/// crate's `EpicStatus` seam (the launch crate's one check). `true` when the app is not online (no request is made), when the status
/// page says `major_outage` (D-27: no other level counts) or cannot be reached; the check shows its own notification and logs its own
/// fixed lines. The one request carries the launch crate's timeout, and the wait is on the async runtime, never `block_on`.
async fn epic_status_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getEpicGamesStatus", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_epic_status:not-ready".to_string())?;
    gamelib_legendary::guarded("legendary_epic_status", &ctx, async {
        Ok(Value::Bool(ctx.epic().offline().await))
    })
    .await
}

/// The native `getEpicGamesStatus` handler (slice `legendary`, D-22): whether Epic is offline.
pub(crate) fn get_epic_games_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(epic_status_noting(
        legendary_ctx().cloned(),
        &GET_EPIC_GAMES_STATUS_NOTED,
        args,
    ))
}

/// [`epic_status_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn epic_status_noting(
    ctx: Option<Arc<LegendaryCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_EPIC_GAMES_STATUS_NOTE,
        epic_status_over(ctx, args),
    )
    .await
}

/// The native `getGameOverride` handler body over a given context: `LegendaryLibraryManager.getGameOverride`, through the crate's
/// `legendary_game_override` op (the `legendary_games_override` cache, seven days, else `heroic.legendary.gl`). Answers the overrides
/// document, or `null` (the TypeScript's `undefined`) when the answer had no `game_overrides`; a failed fetch is the op's fixed
/// `legendary_game_override:failed`, a rejection as the TS's rethrow was. The fetch waits on the async runtime, never `block_on`, and the
/// op holds the crate's shutdown registrant for its lifetime.
async fn game_override_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getGameOverride", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_game_override:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_game_override", &[], &ctx).await
}

/// The native `getGameOverride` handler (slice `legendary`, D-22): the Legendary game-overrides document, or `null`.
pub(crate) fn get_game_override(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(game_override_over(legendary_ctx().cloned(), args))
}

/// The longest text the renderer's schema lets through for an app name or a path, in UTF-16 units (`nonEmptyString()` and
/// `pathString`: `.max(4096)`).
const TEXT_MAX_UTF16: usize = 4096;

/// The one string argument of a channel, as the zod schema it replaces checked it: exactly one string of at most
/// [`TEXT_MAX_UTF16`] UTF-16 units, with at least `min` of them, and with no NUL byte when `no_nul`. A rejection is the fixed
/// invalid-args marker naming the path and the zod code, never the value (T-91.1-44).
fn parse_one_text<'a>(
    channel: &'static str,
    args: &'a [Value],
    min: usize,
    no_nul: bool,
) -> Result<&'a str, String> {
    let [arg] = args else {
        return Err(invalid_args(channel, &["(args)"], &["invalid_type"]));
    };
    let Value::String(text) = arg else {
        return Err(invalid_args(channel, &["0"], &["invalid_type"]));
    };
    let units = text.encode_utf16().count();
    if units < min {
        return Err(invalid_args(channel, &["0"], &["too_small"]));
    }
    if units > TEXT_MAX_UTF16 {
        return Err(invalid_args(channel, &["0"], &["too_big"]));
    }
    if no_nul && text.contains('\0') {
        return Err(invalid_args(channel, &["0"], &["invalid_value"]));
    }
    Ok(text)
}

/// The native `getGameSdl` handler body over a given context: `LegendaryLibraryManager.getGameSdl(appName)`, through the crate's
/// `legendary_game_sdl` op (`heroic.legendary.gl/v1/sdl/<app>.json`). The app name is a non-empty string as the renderer's schema had
/// it; one that would change the request's URL is the op's fixed `legendary_game_sdl:bad-args` (T-91.1-48). Answers the selective-download
/// list, empty for a title with no document or a failed fetch. The fetch waits on the async runtime, never `block_on`.
async fn game_sdl_over(ctx: Option<Arc<LegendaryCtx>>, args: Vec<Value>) -> Result<Value, String> {
    let app_name = parse_one_text("getGameSdl", &args, 1, false)?.to_string();
    let ctx = ctx.ok_or_else(|| "legendary_game_sdl:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_game_sdl",
        &[serde_json::json!({ "appName": app_name })],
        &ctx,
    )
    .await
}

/// The native `getGameSdl` handler (slice `legendary`, D-22): a title's selective-download list.
pub(crate) fn get_game_sdl(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(game_sdl_over(legendary_ctx().cloned(), args))
}

/// The native `egsSync` handler body over a given context and runner host: `LegendaryLibraryManager.toggleGamesSync(path)`, through the
/// crate's `legendary_egl_sync` op. `unlink` (or on Windows any word) turns the Epic Games Launcher sync off or on; off Windows a path is
/// the wine prefix to sync with, one argv element (T-91.1-47). The `egl-sync` run is the crate's runner under the `Helper` spawn class
/// on the async runtime, never `block_on`. Answers `Error` or `<stdout> - <stderr>` as `toggleGamesSync` did. `host` is the shell's own
/// facts (its environment and `PATH`), taken only once the context is there.
async fn egs_sync_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let path = parse_one_text("egsSync", &args, 0, true)?.to_string();
    let ctx = ctx.ok_or_else(|| "legendary_egl_sync:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_egl_sync",
        &[serde_json::json!({ "pathOrAction": path }), host()],
        &ctx,
    )
    .await
}

/// The native `egsSync` handler (slice `legendary`, D-22): turns the Epic Games Launcher sync on or off.
pub(crate) fn egs_sync(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(egs_sync_over(legendary_ctx().cloned(), runner_host, args))
}

/// The native `getEosOverlayStatus` handler body over a given context: `eos_overlay.getStatus()`, through the crate's `legendary_eos_status`
/// op (`overlay_install.json`: whether the overlay is installed and, when it is, the version and install path legendary recorded). Takes no
/// argument. A state file the TS threw on is the op's fixed `legendary_eos_status:failed`.
async fn eos_status_over(
    ctx: Option<Arc<LegendaryCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getEosOverlayStatus", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_eos_status:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_eos_status", &[], &ctx).await
}

/// The native `getEosOverlayStatus` handler (slice `legendary`, D-22): whether the EOS overlay is installed, and its recorded version and path.
pub(crate) fn eos_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_status_over(legendary_ctx().cloned(), args))
}

/// The one optional string argument of a channel, as `optionalArg(nonEmptyString())` checked it: no argument, `null` (what an omitted
/// trailing argument becomes on the wire) or one non-empty string of at most [`TEXT_MAX_UTF16`] UTF-16 units. Anything else is the fixed
/// invalid-args marker, never the value (T-91.1-44).
fn parse_optional_text<'a>(
    channel: &'static str,
    args: &'a [Value],
) -> Result<Option<&'a str>, String> {
    match args {
        [] | [Value::Null] => Ok(None),
        [_] => parse_one_text(channel, args, 1, false).map(Some),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// The native `getLatestEosOverlayVersion` handler body: `eos_overlay.getLatestVersion()`, through the crate's `legendary_eos_latest_version`
/// op (`buildVersion` of `overlay_version.json`, refreshed once with legendary's `status` when the overlay is installed and the file is
/// missing). Takes no argument. The run is the crate's runner under the `Helper` spawn class on the async runtime, never `block_on`.
async fn eos_latest_version_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getLatestEosOverlayVersion", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_eos_latest_version:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_eos_latest_version", &[host()], &ctx).await
}

/// The native `getLatestEosOverlayVersion` handler (slice `legendary`, D-22): the latest EOS overlay version, or an empty text.
pub(crate) fn eos_latest_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_latest_version_over(
        legendary_ctx().cloned(),
        runner_host,
        args,
    ))
}

/// The native `updateEosOverlayInfo` handler body: `eos_overlay.updateInfo()`, through the crate's `legendary_eos_update_info` op (legendary's
/// `status`, run only when the overlay is installed). Takes no argument; answers `null`.
async fn eos_update_info_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("updateEosOverlayInfo", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_eos_update_info:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_eos_update_info", &[host()], &ctx).await
}

/// The native `updateEosOverlayInfo` handler (slice `legendary`, D-22): refreshes the overlay's version record.
pub(crate) fn eos_update_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_update_info_over(
        legendary_ctx().cloned(),
        runner_host,
        args,
    ))
}

/// The native `installEosOverlay` handler body: `eos_overlay.install()`, through the crate's `legendary_eos_install` op (the size probe, then the
/// `-y` install through the install progress sink, with the renderer told `installing` or `updating` and then `done`). Takes no argument;
/// answers the install run's error text, or `null`. The runs are the crate's runner under the `Helper` spawn class on the async runtime.
/// Like the TypeScript, one install is user-initiated at a time and the router gives invokes no ordering.
async fn eos_install_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("installEosOverlay", &args)?;
    let ctx = ctx.ok_or_else(|| "legendary_eos_install:not-ready".to_string())?;
    gamelib_legendary::dispatch("legendary_eos_install", &[host()], &ctx).await
}

/// The native `installEosOverlay` handler (slice `legendary`, D-22): installs or updates the EOS overlay.
pub(crate) fn eos_install(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_install_over(
        legendary_ctx().cloned(),
        runner_host,
        args,
    ))
}

/// The native `removeEosOverlay` handler body: `eos_overlay.remove(confirmed)`, through the crate's `legendary_eos_remove` op. The renderer's
/// schema took exactly one boolean, so that is checked here; the crate then runs `eos-overlay remove -y` only for the literal `true`
/// (T-35-122, T-91-39) and refuses, with a warning, for `false`. Answers whether the overlay was removed.
async fn eos_remove_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let confirmed = match args.as_slice() {
        [Value::Bool(confirmed)] => *confirmed,
        [_] => return Err(invalid_args("removeEosOverlay", &["0"], &["invalid_type"])),
        _ => {
            return Err(invalid_args(
                "removeEosOverlay",
                &["(args)"],
                &["invalid_type"],
            ))
        }
    };
    let ctx = ctx.ok_or_else(|| "legendary_eos_remove:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_eos_remove",
        &[serde_json::json!({ "confirmed": confirmed }), host()],
        &ctx,
    )
    .await
}

/// The native `removeEosOverlay` handler (slice `legendary`, D-22): removes the EOS overlay once the renderer has confirmed.
pub(crate) fn eos_remove(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_remove_over(legendary_ctx().cloned(), runner_host, args))
}

/// The native `enableEosOverlay` handler body: `eos_overlay.enable(appName)`, through the crate's `legendary_eos_enable` op. The app name is a
/// non-empty string as the renderer's schema had it; one that could go on a command line as an option, or that is not a plain app name, is
/// the op's fixed `legendary_eos_enable:bad-args` (T-91.1-50). On Linux the Wine prefix comes from the game's own settings through the shell's
/// settings merge, never `settings-unavailable`. Answers `{ wasEnabled, installNow? }`.
async fn eos_enable_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let app_name = parse_one_text("enableEosOverlay", &args, 1, false)?.to_string();
    let ctx = ctx.ok_or_else(|| "legendary_eos_enable:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_eos_enable",
        &[serde_json::json!({ "appName": app_name }), host()],
        &ctx,
    )
    .await
}

/// The native `enableEosOverlay` handler (slice `legendary`, D-22): turns the EOS overlay on for a game (its prefix on Linux).
pub(crate) fn eos_enable(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_enable_over(legendary_ctx().cloned(), runner_host, args))
}

/// The native `disableEosOverlay` handler body: `eos_overlay.disable(appName)`, through the crate's `legendary_eos_disable` op; the app name is
/// checked as [`eos_enable_over`] checks it. Answers `null`.
async fn eos_disable_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let app_name = parse_one_text("disableEosOverlay", &args, 1, false)?.to_string();
    let ctx = ctx.ok_or_else(|| "legendary_eos_disable:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_eos_disable",
        &[serde_json::json!({ "appName": app_name }), host()],
        &ctx,
    )
    .await
}

/// The native `disableEosOverlay` handler (slice `legendary`, D-22): turns the EOS overlay off for a game (its prefix on Linux).
pub(crate) fn eos_disable(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_disable_over(
        legendary_ctx().cloned(),
        runner_host,
        args,
    ))
}

/// The native `isEosOverlayEnabled` handler body: `eos_overlay.isEnabled(appName?)`, through the crate's `legendary_eos_is_enabled` op (`eos-overlay
/// info`, read until its `Overlay enabled` line and then ended from the output handler). The app name is optional (no argument, or `null`) and
/// only matters on Linux. Answers a boolean.
async fn eos_is_enabled_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let app_name = parse_optional_text("isEosOverlayEnabled", &args)?.map(str::to_string);
    let ctx = ctx.ok_or_else(|| "legendary_eos_is_enabled:not-ready".to_string())?;
    gamelib_legendary::dispatch(
        "legendary_eos_is_enabled",
        &[serde_json::json!({ "appName": app_name }), host()],
        &ctx,
    )
    .await
}

/// The native `isEosOverlayEnabled` handler (slice `legendary`, D-22): whether the EOS overlay is enabled.
pub(crate) fn eos_is_enabled(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(eos_is_enabled_over(
        legendary_ctx().cloned(),
        runner_host,
        args,
    ))
}

/// Which read `readConfig` asks for.
#[derive(Debug, PartialEq, Eq)]
enum ConfigClass {
    Library,
    User,
}

/// The one argument of `readConfig`, as `z.tuple([z.enum(['library', 'user'])])` checked it: exactly the string `library` or the
/// string `user`. Anything else is the fixed invalid-args marker naming the path and the zod code, never the value (T-91.2-13).
fn parse_config_class(args: &[Value]) -> Result<ConfigClass, String> {
    match args {
        [Value::String(word)] if word == "library" => Ok(ConfigClass::Library),
        [Value::String(word)] if word == "user" => Ok(ConfigClass::User),
        [Value::String(_)] => Err(invalid_args("readConfig", &["0"], &["invalid_value"])),
        [_] => Err(invalid_args("readConfig", &["0"], &["invalid_type"])),
        [] => Err(invalid_args("readConfig", &["(args)"], &["invalid_type"])),
        _ => Err(invalid_args("readConfig", &["(args)"], &["too_big"])),
    }
}

/// The native `readConfig` handler body over a given context, runner host and OS user source (91.2-06, research gap 3): the renderer's
/// library and user read. `library` is `await legendary.refresh(); return getListOfGames()`: the crate's `legendary_refresh` (the
/// idle-bounded long read, D-51) and then `legendary_games_list`, never the mirror, so the answer cannot race the frame feed. Two calls
/// in flight each run a refresh and each answer a complete list. `user` is `getUserInfo()?.displayName ?? ''`: the signed-in account's
/// display name, or an empty text signed out. The argument is validated first, so a bad call is rejected the same way before and after
/// the context is installed; the host is the shell's own facts, read only once the context is there. A refresh that failed is its
/// op's text, a rejection as the TypeScript's was. Nothing the read answers is logged (T-91.2-14).
async fn read_config_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    os_user: fn() -> String,
    args: Vec<Value>,
) -> Result<Value, String> {
    let class = parse_config_class(&args)?;
    let ctx = ctx.ok_or_else(|| "legendary_read_config:not-ready".to_string())?;
    match class {
        ConfigClass::Library => {
            gamelib_legendary::dispatch("legendary_refresh", &[host()], &ctx).await?;
            gamelib_legendary::dispatch("legendary_games_list", &[], &ctx).await
        }
        ConfigClass::User => {
            let info = user_info_over(Some(ctx), os_user, vec![]).await?;
            Ok(Value::String(
                info.get("displayName")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ))
        }
    }
}

/// The native `readConfig` handler (slice `legendary`, 91.2-06): Epic's game list after a refresh, or the signed-in account's name.
pub(crate) fn read_config(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(read_config_over(
        legendary_ctx().cloned(),
        runner_host,
        os_user_name,
        args,
    ))
}

/// What an Epic sign-in or sign-out tells the shell's sign-in owner (D-25, Decision E): a completed sign-in proves the session and a
/// sign-out ends it, so the outcome map and the epoch move. Legendary's own frames carry no outcome, so the handlers note it here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EpicNote {
    SignedIn,
    SignedOut,
}

/// The production note: the owner records it (and does nothing while it is not yet on).
fn note_owner(note: EpicNote) {
    match note {
        EpicNote::SignedIn => {
            signin_dispatch::note_sign_in_succeeded(gamelib_signin::SignInStore::Legendary)
        }
        EpicNote::SignedOut => {
            signin_dispatch::note_signed_out(gamelib_signin::SignInStore::Legendary)
        }
    }
}

/// The longest exchange code the sign-in hands legendary (T-91.1-25): Epic issues 32 hex characters, so 512 bytes is generous and a
/// value beyond it is not a code. The renderer's schema bound (4096 UTF-16 units) is checked first; a text between the two is answered
/// as a failed sign-in, as the sidecar's rejected call was.
const LOGIN_CODE_MAX_BYTES: usize = 512;

/// A crate failure text reduced to its fixed word (`legendary_login:<word>`), or `unknown`: nothing else of a failure reaches a log line.
fn login_failure_word(error: &str) -> String {
    match error.strip_prefix("legendary_login:") {
        Some(word)
            if !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '-') =>
        {
            format!("legendary_login:{word}")
        }
        _ => "unknown".to_string(),
    }
}

/// The body of the native `login` handler over a given context, runner host, OS user source and note: the one argument is the Epic
/// authorization code (`nonEmptyString(4096)`), validated first, then the crate's `legendary_login` (`[{ code, osUser }, host]`) runs.
/// Answers the TypeScript's shape, `{ status: "done" | "failed", data? }` (`data` the account, absent for none). A failed call (not an
/// answer: a shutdown, a panic) is `{ status: "failed" }` with one fixed line; a `done` answer is noted to the owner. The code goes to the
/// crate and nothing else: no log line, answer or error holds it (T-92.3-46).
async fn login_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    os_user: fn() -> String,
    note: &(dyn Fn(EpicNote) + Send + Sync),
    args: Vec<Value>,
) -> Result<Value, String> {
    let code = parse_one_text("login", &args, 1, false)?;
    let ctx = ctx.ok_or_else(|| "legendary_login:not-ready".to_string())?;
    if code.len() > LOGIN_CODE_MAX_BYTES {
        ctx.log(
            Level::Warning,
            "login rejected: the code is not an exchange code",
        );
        return Ok(json!({ "status": "failed" }));
    }
    let call = [json!({ "code": code, "osUser": os_user() }), host()];
    let answer = match gamelib_legendary::dispatch("legendary_login", &call, &ctx).await {
        Ok(answer) => answer,
        Err(error) => {
            let line = format!(
                "login: the sign-in call failed: {}",
                login_failure_word(&error)
            );
            ctx.log(Level::Warning, &line);
            return Ok(json!({ "status": "failed" }));
        }
    };
    if answer.get("status") != Some(&json!("done")) {
        return Ok(json!({ "status": "failed" }));
    }
    // D-25: a completed sign-in proves the session, so the owner is told; only a `done` answer counts.
    note(EpicNote::SignedIn);
    match answer.get("data") {
        Some(data) if data.is_object() => Ok(json!({ "status": "done", "data": data })),
        _ => Ok(json!({ "status": "done" })),
    }
}

/// [`login_over`] with the D-53 once-per-boot line, logged on the first completed sign-in (`status` is `done`).
async fn login_noting(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    os_user: fn() -> String,
    note: &(dyn Fn(EpicNote) + Send + Sync),
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    let result = login_over(ctx.clone(), host, os_user, note, args).await;
    if let (Ok(answer), Some(ctx)) = (&result, ctx) {
        if answer.get("status") == Some(&json!("done")) && !noted.swap(true, Ordering::SeqCst) {
            ctx.log(Level::Info, LOGIN_NOTE);
        }
    }
    result
}

/// The native `login` handler (slice `legendary`, Decision E): signs in with the authorization code the Epic login window returned.
pub(crate) fn login(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        login_noting(
            legendary_ctx().cloned(),
            runner_host,
            os_user_name,
            &note_owner,
            &LOGIN_NOTED,
            args,
        )
        .await
    })
}

/// The body of the native `logoutLegendary` handler over a given context, runner host and note: no argument, then the crate's
/// `legendary_logout` (`[host]`) runs `legendary auth --delete`, the storage and cookie wipe and the credential cleanup. The owner is
/// told of the sign-out whether or not the call failed (the TypeScript noted before its rethrow, D-25), and a failure rejects with the
/// crate's fixed text: sign-out never reports success while Epic credentials or session cookies are known to remain (T-91.1-26).
async fn logout_over(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    note: &(dyn Fn(EpicNote) + Send + Sync),
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("logoutLegendary", &args)?;
    let result = match ctx {
        Some(ctx) => gamelib_legendary::dispatch("legendary_logout", &[host()], &ctx).await,
        None => Err("legendary_logout:not-ready".to_string()),
    };
    note(EpicNote::SignedOut);
    result
}

/// [`logout_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn logout_noting(
    ctx: Option<Arc<LegendaryCtx>>,
    host: impl FnOnce() -> Value,
    note: &(dyn Fn(EpicNote) + Send + Sync),
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        LOGOUT_LEGENDARY_NOTE,
        logout_over(ctx, host, note, args),
    )
    .await
}

/// The native `logoutLegendary` handler (slice `legendary`, Decision E): signs out of Epic.
pub(crate) fn logout_legendary(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        logout_noting(
            legendary_ctx().cloned(),
            runner_host,
            &note_owner,
            &LOGOUT_LEGENDARY_NOTED,
            args,
        )
        .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legendary_dispatch::build_ctx;
    use crate::legendary_dispatch::tests::{bare_ctx, launch_over};
    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_legendary::ctx::Platform;
    use gamelib_legendary::testing::{
        Chunk, Pipe, RunnerScriptStep, ScriptedEpicStatus, ScriptedRunner, Transcript,
    };
    use gamelib_log::{Prefix, TargetBatch};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Mutex;
    use tauri::async_runtime::block_on;

    #[test]
    fn is_logged_in_follows_the_user_json_file() {
        let home = FakeHome::new("legendary-native-logged-in-");
        let ctx = bare_ctx(&home);
        assert_eq!(
            block_on(is_logged_in_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(json!(false))
        );
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, "{}").unwrap();
        assert_eq!(
            block_on(is_logged_in_over(Some(ctx), vec![])),
            Ok(json!(true))
        );
    }

    #[test]
    fn is_logged_in_rejects_an_argument_before_and_after_install_and_never_echoes_it() {
        let home = FakeHome::new("legendary-native-logged-in-args-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-native-argument-17";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(is_logged_in_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
    }

    #[test]
    fn is_logged_in_before_install_is_not_ready() {
        assert_eq!(
            block_on(is_logged_in_over(None, vec![])),
            Err("legendary_is_logged_in:not-ready".to_string())
        );
    }

    fn tester() -> String {
        "tester".to_string()
    }

    fn signed_in(ctx: &LegendaryCtx, user_json: &str) {
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, user_json).unwrap();
    }

    #[test]
    fn get_user_info_answers_the_signed_in_account_and_nothing_when_signed_out() {
        let home = FakeHome::new("legendary-native-user-info-");
        let ctx = bare_ctx(&home);
        // Signed out: nothing, as the TS answered `undefined`.
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(Value::Null)
        );
        signed_in(
            &ctx,
            r#"{"account_id":"abc123","displayName":"Ada","other":"ignored"}"#,
        );
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(json!({ "account_id": "abc123", "displayName": "Ada", "user": "tester" }))
        );
        // A file that does not parse answers nothing (the crate logs it and keeps the stored account).
        signed_in(&ctx, "{not json");
        assert_eq!(
            block_on(user_info_over(Some(Arc::clone(&ctx)), tester, vec![])),
            Ok(Value::Null)
        );
        // Signing out again: nothing.
        std::fs::remove_file(&ctx.paths.user_json).unwrap();
        assert_eq!(
            block_on(user_info_over(Some(ctx), tester, vec![])),
            Ok(Value::Null)
        );
    }

    #[test]
    fn get_user_info_answers_a_missing_field_as_absent() {
        let home = FakeHome::new("legendary-native-user-info-fields-");
        let ctx = bare_ctx(&home);
        signed_in(&ctx, r#"{"displayName":"Ada"}"#);
        assert_eq!(
            block_on(user_info_over(Some(ctx), tester, vec![])),
            Ok(json!({ "displayName": "Ada", "user": "tester" }))
        );
    }

    #[test]
    fn get_user_info_rejects_an_argument_before_and_after_install_and_is_not_ready_before() {
        let home = FakeHome::new("legendary-native-user-info-args-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-user-info-argument-5";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(user_info_over(ctx.clone(), tester, args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(user_info_over(None, tester, vec![])),
            Err("legendary_user_info:not-ready".to_string())
        );
    }

    fn status_ctx(home: &FakeHome, offline: bool) -> (Arc<LegendaryCtx>, Arc<ScriptedEpicStatus>) {
        let status = ScriptedEpicStatus::new(offline);
        let ctx = build_ctx(launch_over(home.root()), Platform::Linux, None)
            .with_epic_status(status.clone());
        (Arc::new(ctx), status)
    }

    #[test]
    fn get_epic_games_status_answers_what_the_status_check_answers() {
        let home = FakeHome::new("legendary-native-status-");
        for offline in [false, true] {
            let (ctx, status) = status_ctx(&home, offline);
            assert_eq!(
                block_on(epic_status_over(Some(ctx), vec![])),
                Ok(json!(offline))
            );
            assert_eq!(status.asks(), 1, "one status check per call");
        }
    }

    #[test]
    fn get_epic_games_status_rejects_an_argument_without_asking_and_is_not_ready_before_install() {
        let home = FakeHome::new("legendary-native-status-args-");
        let (installed, status) = status_ctx(&home, false);
        let secret = "SECRET-status-argument-9";
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!(null)]] {
                let err = block_on(epic_status_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(status.asks(), 0, "a rejected call asks nothing");
        assert_eq!(
            block_on(epic_status_over(None, vec![])),
            Err("legendary_epic_status:not-ready".to_string())
        );
    }

    #[test]
    fn get_game_override_answers_the_cached_document_and_rejects_an_argument() {
        let home = FakeHome::new("legendary-native-override-");
        let ctx = bare_ctx(&home);
        let document = json!({ "sdl_config": { "abc": 1 }, "reorder_optimization": {}, "executable_override": {} });
        gamelib_legendary::stores::set_games_override(
            &ctx,
            gamelib_store::json::parse(document.to_string().as_bytes()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            block_on(game_override_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(document)
        );
        let secret = "SECRET-override-argument-3";
        for installed in [None, Some(ctx)] {
            for args in [vec![json!(secret)], vec![json!(null)]] {
                let err = block_on(game_override_over(installed.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(game_override_over(None, vec![])),
            Err("legendary_game_override:not-ready".to_string())
        );
    }

    fn long_text(units: usize) -> Value {
        json!("a".repeat(units))
    }

    #[test]
    fn the_text_channels_reject_what_their_schemas_rejected_without_echoing_it() {
        let secret = "SECRET-text-argument-77";
        // `getGameSdl`: one non-empty string of at most 4096 units.
        for args in [
            vec![],
            vec![json!("")],
            vec![json!(5)],
            vec![json!(null)],
            vec![json!(secret), json!("x")],
            vec![long_text(4097)],
        ] {
            let err = parse_one_text("getGameSdl", &args, 1, false).unwrap_err();
            assert!(err.contains("getGameSdl"), "{err}");
            assert!(!err.contains(secret), "{err}");
        }
        assert!(parse_one_text("getGameSdl", &[long_text(4096)], 1, false).is_ok());
        // `egsSync`: one string of at most 4096 units, empty allowed, no NUL.
        for args in [
            vec![],
            vec![json!(5)],
            vec![json!(format!("{secret}\0x"))],
            vec![long_text(4097)],
            vec![json!("a"), json!("b")],
        ] {
            let err = parse_one_text("egsSync", &args, 0, true).unwrap_err();
            assert!(err.contains("egsSync"), "{err}");
            assert!(!err.contains(secret), "{err}");
        }
        assert_eq!(parse_one_text("egsSync", &[json!("")], 0, true), Ok(""));
        // 4096 astral characters are 8192 UTF-16 units: the bound is in units, as zod counts.
        assert!(parse_one_text("egsSync", &[json!("\u{1F600}".repeat(2049))], 0, true).is_err());
    }

    #[test]
    fn get_game_sdl_validates_first_then_is_not_ready_and_refuses_a_name_that_changes_the_url() {
        let home = FakeHome::new("legendary-native-sdl-");
        let ctx = bare_ctx(&home);
        assert!(block_on(game_sdl_over(None, vec![json!("")]))
            .unwrap_err()
            .contains("too_small"));
        assert_eq!(
            block_on(game_sdl_over(None, vec![json!("Fortnite")])),
            Err("legendary_game_sdl:not-ready".to_string())
        );
        // A name with a `?`, `#`, `%`, a space or a path separator would change the request; nothing is fetched.
        for name in ["a?b", "a#b", "a%2fb", "a b", "a/b"] {
            assert_eq!(
                block_on(game_sdl_over(Some(Arc::clone(&ctx)), vec![json!(name)])),
                Err("legendary_game_sdl:bad-args".to_string()),
                "{name}"
            );
        }
    }

    fn egl_ctx(
        home: &FakeHome,
        steps: Vec<RunnerScriptStep>,
    ) -> (Arc<LegendaryCtx>, Arc<ScriptedRunner>) {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let runner = ScriptedRunner::new(steps, Vec::new());
        let ctx =
            build_ctx(launch_over(home.root()), Platform::Mac, None).with_runner(runner.clone());
        (Arc::new(ctx), runner)
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    fn synced() -> Transcript {
        Transcript {
            case_id: "egs-sync-native-ok".to_string(),
            chunks: vec![Chunk {
                pipe: Pipe::Stdout,
                text: "synced".to_string(),
            }],
            meta: json!({ "exit": { "code": 0 } }),
        }
    }

    #[test]
    fn egs_sync_runs_egl_sync_with_the_path_as_one_argv_element_and_answers_the_text() {
        let home = FakeHome::new("legendary-native-egs-sync-");
        let (ctx, runner) = egl_ctx(
            &home,
            vec![
                RunnerScriptStep::for_subcommand("egl-sync", "egs-sync-native-ok")
                    .with_inline(synced()),
                RunnerScriptStep::for_subcommand("egl-sync", "egl-sync-error"),
            ],
        );
        let prefix = "/Users/me/My Prefix; rm -rf x";
        assert_eq!(
            block_on(egs_sync_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!(prefix)]
            )),
            Ok(json!("synced - "))
        );
        // A failed run answers the fixed word the renderer shows its error dialog for.
        assert_eq!(
            block_on(egs_sync_over(Some(ctx), host, vec![json!("/p")])),
            Ok(json!("Error"))
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        // The prefix is one argv element, whatever it holds.
        assert_eq!(
            calls[0]["commandParts"],
            json!([
                "egl-sync",
                "-y",
                "--enable-sync",
                "--egl-wine-prefix",
                prefix
            ])
        );
        assert_eq!(calls[0]["abortId"], json!("toggle-sync"));
        assert!(runner.misses().is_empty());
    }

    #[test]
    fn egs_sync_with_a_path_that_is_not_absolute_answers_error_and_runs_nothing() {
        let home = FakeHome::new("legendary-native-egs-sync-relative-");
        let (ctx, runner) = egl_ctx(&home, vec![]);
        assert_eq!(
            block_on(egs_sync_over(
                Some(ctx),
                host,
                vec![json!("relative/prefix")]
            )),
            Ok(json!("Error"))
        );
        assert!(runner.calls().is_empty() && runner.misses().is_empty());
    }

    #[test]
    fn get_eos_overlay_status_reads_the_install_record_and_rejects_an_argument() {
        let home = FakeHome::new("legendary-native-eos-status-");
        let ctx = bare_ctx(&home);
        assert_eq!(
            block_on(eos_status_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(json!({ "isInstalled": false }))
        );
        std::fs::create_dir_all(ctx.paths.overlay_install_json.parent().unwrap()).unwrap();
        std::fs::write(
            &ctx.paths.overlay_install_json,
            json!({ "version": "1.2.3", "install_path": "/elsewhere/eos_overlay" }).to_string(),
        )
        .unwrap();
        assert_eq!(
            block_on(eos_status_over(Some(Arc::clone(&ctx)), vec![])),
            Ok(
                json!({ "isInstalled": true, "version": "1.2.3", "install_path": "/elsewhere/eos_overlay" })
            )
        );
        let secret = "SECRET-eos-status-argument-4";
        for installed in [None, Some(ctx)] {
            for args in [vec![json!(secret)], vec![json!(null)]] {
                let err = block_on(eos_status_over(installed.clone(), args)).unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(eos_status_over(None, vec![])),
            Err("legendary_eos_status:not-ready".to_string())
        );
    }

    /// Records the general log lines a context wrote, as `<prefix> <level> <message>`, and drops the structured batches.
    #[derive(Default)]
    struct LinesSink {
        lines: Mutex<Vec<String>>,
    }

    impl LinesSink {
        fn lines(&self) -> Vec<String> {
            self.lines.lock().unwrap().clone()
        }
    }

    impl LaunchLogSink for LinesSink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }

        fn submit(&self, _batches: Vec<TargetBatch>) {}

        fn general(&self, prefix: Prefix, level: Level, msg: &str) {
            self.lines.lock().unwrap().push(format!(
                "{} {} {msg}",
                prefix.as_str(),
                level.as_str()
            ));
        }
    }

    /// The launch context over the fake home, taken out of its `Arc` (nothing else holds it yet) so a test can give it a sink.
    fn unique_launch(home: &FakeHome) -> gamelib_launch::ctx::LaunchCtx {
        match Arc::try_unwrap(launch_over(home.root())) {
            Ok(launch) => launch,
            Err(_) => panic!("the launch context has one owner here"),
        }
    }

    /// A context over a fake home whose general log lines go to the returned sink (a per-test sink: nothing global is shared).
    fn logged_ctx(home: &FakeHome) -> (Arc<LegendaryCtx>, Arc<LinesSink>) {
        let sink = Arc::new(LinesSink::default());
        let launch = unique_launch(home).with_log_sink(sink.clone());
        let ctx = build_ctx(Arc::new(launch), Platform::Linux, None);
        (Arc::new(ctx), sink)
    }

    fn native_lines(sink: &LinesSink) -> Vec<String> {
        sink.lines()
            .into_iter()
            .filter(|line| line.contains("answered on the native path"))
            .collect()
    }

    #[test]
    fn is_logged_in_logs_its_native_path_line_once_per_boot_and_never_per_call() {
        let home = FakeHome::new("legendary-native-note-logged-in-");
        let (ctx, sink) = logged_ctx(&home);
        let noted = AtomicBool::new(false);
        for _ in 0..3 {
            assert_eq!(
                block_on(is_logged_in_noting(Some(Arc::clone(&ctx)), &noted, vec![])),
                Ok(json!(false))
            );
        }
        let lines = native_lines(&sink);
        assert_eq!(
            lines,
            vec!["Legendary INFO isLoggedIn answered on the native path".to_string()],
            "{lines:?}"
        );
    }

    #[test]
    fn get_user_info_logs_its_native_path_line_once_and_never_the_account() {
        let home = FakeHome::new("legendary-native-note-user-info-");
        let (ctx, sink) = logged_ctx(&home);
        signed_in(
            &ctx,
            r#"{"account_id":"abc123","displayName":"SECRET-Ada"}"#,
        );
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            assert!(block_on(user_info_noting(
                Some(Arc::clone(&ctx)),
                tester,
                &noted,
                vec![]
            ))
            .is_ok());
        }
        // A signed-out answer (`null`) is an answer too, but the flag is already set.
        let lines = native_lines(&sink);
        assert_eq!(
            lines,
            vec!["Legendary INFO getUserInfo answered on the native path".to_string()],
            "{lines:?}"
        );
        for line in sink.lines() {
            assert!(
                !line.contains("SECRET-Ada") && !line.contains("abc123"),
                "{line}"
            );
        }
    }

    #[test]
    fn get_epic_games_status_logs_its_native_path_line_once_per_boot() {
        let home = FakeHome::new("legendary-native-note-status-");
        let sink = Arc::new(LinesSink::default());
        let launch = unique_launch(&home).with_log_sink(sink.clone());
        let ctx = Arc::new(
            build_ctx(Arc::new(launch), Platform::Linux, None)
                .with_epic_status(ScriptedEpicStatus::new(false)),
        );
        let noted = AtomicBool::new(false);
        for _ in 0..3 {
            assert_eq!(
                block_on(epic_status_noting(Some(Arc::clone(&ctx)), &noted, vec![])),
                Ok(json!(false))
            );
        }
        let lines = native_lines(&sink);
        assert_eq!(
            lines,
            vec!["Legendary INFO getEpicGamesStatus answered on the native path".to_string()],
            "{lines:?}"
        );
    }

    #[test]
    fn a_call_with_no_ready_context_or_a_bad_argument_logs_no_native_path_line_and_keeps_its_error()
    {
        let home = FakeHome::new("legendary-native-note-not-ready-");
        let (ctx, sink) = logged_ctx(&home);
        let noted = AtomicBool::new(false);
        assert_eq!(
            block_on(is_logged_in_noting(None, &noted, vec![])),
            Err("legendary_is_logged_in:not-ready".to_string())
        );
        assert_eq!(
            block_on(user_info_noting(None, tester, &noted, vec![])),
            Err("legendary_user_info:not-ready".to_string())
        );
        assert_eq!(
            block_on(epic_status_noting(None, &noted, vec![])),
            Err("legendary_epic_status:not-ready".to_string())
        );
        // A rejected argument over a ready context answers the marker and logs nothing either.
        assert!(
            block_on(is_logged_in_noting(Some(ctx), &noted, vec![json!("x")]))
                .unwrap_err()
                .contains("too_big")
        );
        assert!(!noted.load(Ordering::SeqCst), "no answer, no flag");
        assert!(native_lines(&sink).is_empty(), "{:?}", sink.lines());
    }

    fn seed_game(ctx: &LegendaryCtx, app_name: &str) {
        ctx.library().library.insert(
            app_name.to_string(),
            gamelib_store::json::parse(json!({ "app_name": app_name }).to_string().as_bytes())
                .unwrap(),
        );
    }

    fn app_names(answer: &Value) -> Vec<String> {
        answer
            .as_array()
            .expect("a list")
            .iter()
            .map(|game| game["app_name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn read_config_library_refreshes_then_answers_the_games_list() {
        let home = FakeHome::new("legendary-native-read-config-library-");
        let (ctx, sink) = logged_ctx(&home);
        seed_game(&ctx, "Fortnite");
        seed_game(&ctx, "Sugar");
        let answer = block_on(read_config_over(
            Some(ctx),
            host,
            tester,
            vec![json!("library")],
        ))
        .unwrap();
        assert_eq!(app_names(&answer), vec!["Fortnite", "Sugar"]);
        // The refresh ran (a signed-out account answers it without running legendary), and nothing about the list was logged.
        let refreshes = sink
            .lines()
            .iter()
            .filter(|line| line.ends_with("Refreshing library..."))
            .count();
        assert_eq!(refreshes, 1, "{:?}", sink.lines());
        for line in sink.lines() {
            assert!(!line.contains("Fortnite"), "{line}");
        }
    }

    #[test]
    fn read_config_user_answers_the_display_name_or_an_empty_text_signed_out() {
        let home = FakeHome::new("legendary-native-read-config-user-");
        let (ctx, sink) = logged_ctx(&home);
        let ask = |ctx: &Arc<LegendaryCtx>| {
            block_on(read_config_over(
                Some(Arc::clone(ctx)),
                host,
                tester,
                vec![json!("user")],
            ))
        };
        assert_eq!(ask(&ctx), Ok(json!("")));
        signed_in(&ctx, r#"{"account_id":"abc123","displayName":"Ada"}"#);
        assert_eq!(ask(&ctx), Ok(json!("Ada")));
        // A signed-in file with no display name answers the empty text, as `?? ''` did.
        signed_in(&ctx, r#"{"account_id":"abc123"}"#);
        assert_eq!(ask(&ctx), Ok(json!("")));
        for line in sink.lines() {
            assert!(!line.contains("Ada"), "{line}");
        }
    }

    #[test]
    fn read_config_refuses_any_other_argument_with_a_fixed_text_and_never_echoes_it() {
        let home = FakeHome::new("legendary-native-read-config-args-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-read-config-argument-12";
        let never = || -> Value { panic!("the host is read only once the context is there") };
        for ctx in [None, Some(installed)] {
            for args in [
                vec![],
                vec![json!(secret)],
                vec![json!("Library")],
                vec![json!("")],
                vec![json!(1)],
                vec![json!(null)],
                vec![json!({ "x": secret })],
                vec![json!("library"), json!("user")],
            ] {
                let err = block_on(read_config_over(ctx.clone(), never, tester, args)).unwrap_err();
                assert!(err.contains("readConfig"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        // Valid words pass validation and wait for the context.
        for word in ["library", "user"] {
            assert_eq!(
                block_on(read_config_over(None, never, tester, vec![json!(word)])),
                Err("legendary_read_config:not-ready".to_string())
            );
        }
    }

    /// PROBE EDGE (concurrency): two `readConfig('library')` calls in flight each run a refresh and both answer a complete list.
    #[test]
    fn two_read_config_library_calls_in_flight_both_answer_the_complete_list() {
        let home = FakeHome::new("legendary-native-read-config-twice-");
        let (ctx, sink) = logged_ctx(&home);
        for name in ["Fortnite", "Sugar", "Kinglet"] {
            seed_game(&ctx, name);
        }
        let ask = |ctx: Arc<LegendaryCtx>| {
            read_config_over(Some(ctx), host, tester, vec![json!("library")])
        };
        let (first, second) = block_on(async {
            let first = tauri::async_runtime::spawn(ask(Arc::clone(&ctx)));
            let second = tauri::async_runtime::spawn(ask(Arc::clone(&ctx)));
            (first.await.unwrap(), second.await.unwrap())
        });
        let want = vec!["Fortnite", "Sugar", "Kinglet"];
        assert_eq!(app_names(&first.unwrap()), want);
        assert_eq!(app_names(&second.unwrap()), want);
        let refreshes = sink
            .lines()
            .iter()
            .filter(|line| line.ends_with("Refreshing library..."))
            .count();
        assert_eq!(refreshes, 2, "each call ran its own refresh");
    }

    #[test]
    fn egs_sync_validates_first_and_is_not_ready_before_install_and_takes_no_host_then() {
        let never = || -> Value { panic!("the host is read only once the context is there") };
        assert!(block_on(egs_sync_over(None, never, vec![json!(1)]))
            .unwrap_err()
            .contains("invalid_type"));
        assert_eq!(
            block_on(egs_sync_over(None, never, vec![json!("unlink")])),
            Err("legendary_egl_sync:not-ready".to_string())
        );
    }

    /// A context over the scripted runner (nothing is spawned, D-28) on a given platform, with an alternative legendary binary set so the
    /// runner has a program to name.
    fn eos_ctx(
        home: &FakeHome,
        platform: Platform,
        steps: Vec<RunnerScriptStep>,
    ) -> (Arc<LegendaryCtx>, Arc<ScriptedRunner>) {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let runner = ScriptedRunner::new(steps, Vec::new());
        let ctx = build_ctx(launch_over(home.root()), platform, None).with_runner(runner.clone());
        (Arc::new(ctx), runner)
    }

    fn eos_ok(case_id: &str, text: &str) -> RunnerScriptStep {
        RunnerScriptStep::for_subcommand("eos-overlay", case_id).with_inline(Transcript {
            case_id: case_id.to_string(),
            chunks: vec![Chunk {
                pipe: Pipe::Stdout,
                text: text.to_string(),
            }],
            meta: json!({ "exit": { "code": 0 } }),
        })
    }

    /// `overlay_install.json` is there, so the overlay counts as installed.
    fn overlay_installed(ctx: &LegendaryCtx) {
        std::fs::create_dir_all(ctx.paths.overlay_install_json.parent().unwrap()).unwrap();
        std::fs::write(
            &ctx.paths.overlay_install_json,
            json!({ "version": "1.0.0", "install_path": ctx.paths.default_eos_overlay_dir })
                .to_string(),
        )
        .unwrap();
    }

    #[test]
    fn the_eos_channels_validate_as_their_schemas_did_before_the_context_and_never_echo_the_value()
    {
        let secret = "SECRET-eos-argument-31";
        let never = || -> Value { panic!("the host is read only once the context is there") };
        // The four no-argument channels.
        for args in [
            vec![json!(secret)],
            vec![json!(null)],
            vec![json!(1), json!(2)],
        ] {
            for result in [
                block_on(eos_latest_version_over(None, never, args.clone())),
                block_on(eos_update_info_over(None, never, args.clone())),
                block_on(eos_install_over(None, never, args)),
            ] {
                let err = result.unwrap_err();
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        // `removeEosOverlay` takes exactly one boolean.
        for args in [
            vec![],
            vec![json!(secret)],
            vec![json!(1)],
            vec![json!(null)],
            vec![json!(true), json!(false)],
        ] {
            let err = block_on(eos_remove_over(None, never, args)).unwrap_err();
            assert!(err.contains("removeEosOverlay"), "{err}");
            assert!(err.contains("invalid_type"), "{err}");
            assert!(!err.contains(secret), "{err}");
        }
        // `enableEosOverlay` and `disableEosOverlay` take one non-empty string.
        for args in [
            vec![],
            vec![json!("")],
            vec![json!(5)],
            vec![json!(null)],
            vec![json!(secret), json!("x")],
            vec![long_text(4097)],
        ] {
            for result in [
                block_on(eos_enable_over(None, never, args.clone())),
                block_on(eos_disable_over(None, never, args)),
            ] {
                let err = result.unwrap_err();
                assert!(!err.contains(secret), "{err}");
                assert!(err.contains("EosOverlay"), "{err}");
            }
        }
        // `isEosOverlayEnabled` takes an optional non-empty string.
        for args in [
            vec![json!("")],
            vec![json!(5)],
            vec![json!({ "x": secret })],
            vec![json!("a"), json!("b")],
            vec![json!(null), json!(null)],
        ] {
            let err = block_on(eos_is_enabled_over(None, never, args)).unwrap_err();
            assert!(err.contains("isEosOverlayEnabled"), "{err}");
            assert!(!err.contains(secret), "{err}");
        }
        // Valid calls pass validation and wait for the context.
        for (result, op) in [
            (
                block_on(eos_latest_version_over(None, never, vec![])),
                "latest_version",
            ),
            (
                block_on(eos_update_info_over(None, never, vec![])),
                "update_info",
            ),
            (block_on(eos_install_over(None, never, vec![])), "install"),
            (
                block_on(eos_remove_over(None, never, vec![json!(false)])),
                "remove",
            ),
            (
                block_on(eos_enable_over(None, never, vec![json!("Fortnite")])),
                "enable",
            ),
            (
                block_on(eos_disable_over(None, never, vec![json!("Fortnite")])),
                "disable",
            ),
            (
                block_on(eos_is_enabled_over(None, never, vec![])),
                "is_enabled",
            ),
            (
                block_on(eos_is_enabled_over(None, never, vec![json!(null)])),
                "is_enabled",
            ),
            (
                block_on(eos_is_enabled_over(None, never, vec![json!("Fortnite")])),
                "is_enabled",
            ),
        ] {
            assert_eq!(result, Err(format!("legendary_eos_{op}:not-ready")));
        }
    }

    #[test]
    fn remove_eos_overlay_runs_only_for_true_and_refuses_false_without_a_run() {
        let home = FakeHome::new("legendary-native-eos-remove-");
        let (ctx, runner) = eos_ctx(&home, Platform::Mac, vec![eos_ok("eos-remove-native", "")]);
        assert_eq!(
            block_on(eos_remove_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!(false)]
            )),
            Ok(json!(false))
        );
        assert!(runner.calls().is_empty(), "a refused removal runs nothing");
        assert_eq!(
            block_on(eos_remove_over(Some(ctx), host, vec![json!(true)])),
            Ok(json!(true))
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(
            calls[0]["commandParts"],
            json!(["eos-overlay", "remove", "-y"])
        );
        assert!(runner.misses().is_empty());
    }

    #[test]
    fn enable_and_disable_eos_overlay_run_the_overlay_command_for_the_game_without_a_prefix_off_linux(
    ) {
        let home = FakeHome::new("legendary-native-eos-toggle-");
        let (ctx, runner) = eos_ctx(
            &home,
            Platform::Mac,
            vec![
                eos_ok("eos-enable-native", ""),
                eos_ok("eos-disable-native", ""),
            ],
        );
        // Not installed: the renderer is asked to install first, and nothing runs.
        assert_eq!(
            block_on(eos_enable_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!("Fortnite")]
            )),
            Ok(json!({ "wasEnabled": false, "installNow": true }))
        );
        assert!(runner.calls().is_empty());
        overlay_installed(&ctx);
        assert_eq!(
            block_on(eos_enable_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!("Fortnite")]
            )),
            Ok(json!({ "wasEnabled": true }))
        );
        assert_eq!(
            block_on(eos_disable_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!("Fortnite")]
            )),
            Ok(Value::Null)
        );
        // A name that legendary would read as an option is refused before any run (T-91.1-50).
        assert_eq!(
            block_on(eos_enable_over(Some(ctx), host, vec![json!("--evil")])),
            Err("legendary_eos_enable:bad-args".to_string())
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0]["commandParts"], json!(["eos-overlay", "enable"]));
        assert_eq!(calls[1]["commandParts"], json!(["eos-overlay", "disable"]));
        assert!(runner.misses().is_empty());
    }

    #[test]
    fn enable_eos_overlay_on_linux_resolves_the_prefix_from_the_games_own_settings() {
        let home = FakeHome::new("legendary-native-eos-linux-");
        let root = home.root().to_path_buf();
        let (ctx, runner) = eos_ctx(&home, Platform::Linux, vec![eos_ok("eos-enable-linux", "")]);
        overlay_installed(&ctx);
        // A game document with a Wine (not proton) version and a prefix that holds `user.reg`.
        let prefix = root.join("prefixes").join("fortnite");
        std::fs::create_dir_all(&prefix).unwrap();
        std::fs::write(prefix.join("user.reg"), "").unwrap();
        // The settings merge expands a `~` in a game's `winePrefix`, and a Windows runner's temp folder is spelled with one
        // (`C:\Users\RUNNER~1\...`, an 8.3 short name). The canonical path is the long spelling, so the prefix survives the merge.
        let prefix = std::fs::canonicalize(&prefix).unwrap();
        let games = root.join("GamesConfig");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(
            games.join("Fortnite.json"),
            json!({
                "Fortnite": {
                    "wineVersion": { "bin": "/opt/w/wine", "name": "Wine", "type": "wine" },
                    "winePrefix": prefix.to_string_lossy()
                },
                "version": "v2"
            })
            .to_string(),
        )
        .unwrap();
        let answer = block_on(eos_enable_over(Some(ctx), host, vec![json!("Fortnite")]));
        assert_eq!(
            answer,
            Ok(json!({ "wasEnabled": true })),
            "not `settings-unavailable`"
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(
            calls[0]["commandParts"],
            json!([
                "eos-overlay",
                "enable",
                "--prefix",
                prefix.to_string_lossy()
            ])
        );
    }

    #[test]
    fn is_eos_overlay_enabled_reads_the_info_probe_with_and_without_an_app_name() {
        let home = FakeHome::new("legendary-native-eos-enabled-");
        let (ctx, runner) = eos_ctx(
            &home,
            Platform::Mac,
            vec![
                eos_ok("eos-enabled-yes", "Overlay enabled: Yes\n"),
                eos_ok("eos-enabled-no", "Overlay enabled: No\n"),
                eos_ok("eos-enabled-yes-again", "Overlay enabled: Yes\n"),
            ],
        );
        assert_eq!(
            block_on(eos_is_enabled_over(Some(Arc::clone(&ctx)), host, vec![])),
            Ok(json!(true))
        );
        assert_eq!(
            block_on(eos_is_enabled_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!(null)]
            )),
            Ok(json!(false))
        );
        assert_eq!(
            block_on(eos_is_enabled_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![json!("Fortnite")]
            )),
            Ok(json!(true))
        );
        assert_eq!(
            block_on(eos_is_enabled_over(Some(ctx), host, vec![json!("a/b")])),
            Err("legendary_eos_is_enabled:bad-args".to_string())
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 3, "{calls:?}");
        for call in &calls {
            assert_eq!(call["commandParts"], json!(["eos-overlay", "info"]));
        }
        assert!(runner.misses().is_empty());
    }

    #[test]
    fn eos_update_info_and_latest_version_follow_the_install_record_and_the_version_file() {
        let home = FakeHome::new("legendary-native-eos-version-");
        let (ctx, runner) = eos_ctx(
            &home,
            Platform::Mac,
            vec![
                RunnerScriptStep::for_subcommand("status", "eos-status-native").with_inline(
                    Transcript {
                        case_id: "eos-status-native".to_string(),
                        chunks: vec![],
                        meta: json!({ "exit": { "code": 0 } }),
                    },
                ),
            ],
        );
        // Not installed: nothing is run and the version is empty.
        assert_eq!(
            block_on(eos_update_info_over(Some(Arc::clone(&ctx)), host, vec![])),
            Ok(Value::Null)
        );
        assert_eq!(
            block_on(eos_latest_version_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![]
            )),
            Ok(json!(""))
        );
        assert!(runner.calls().is_empty());
        overlay_installed(&ctx);
        std::fs::write(
            &ctx.paths.overlay_version_json,
            json!({ "data": { "buildVersion": "2.0.1" } }).to_string(),
        )
        .unwrap();
        assert_eq!(
            block_on(eos_latest_version_over(
                Some(Arc::clone(&ctx)),
                host,
                vec![]
            )),
            Ok(json!("2.0.1"))
        );
        assert_eq!(
            block_on(eos_update_info_over(Some(ctx), host, vec![])),
            Ok(Value::Null)
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0]["commandParts"], json!(["status"]));
    }

    #[test]
    fn install_eos_overlay_runs_the_size_probe_then_the_install_and_never_a_real_overlay() {
        let home = FakeHome::new("legendary-native-eos-install-");
        let (ctx, runner) = eos_ctx(
            &home,
            Platform::Mac,
            vec![
                eos_ok("eos-install-probe-native", "Download size: 2.00 MiB\n"),
                eos_ok("eos-install-run-native", "done\n"),
            ],
        );
        assert_eq!(
            block_on(eos_install_over(Some(ctx), host, vec![])),
            Ok(Value::Null)
        );
        let calls = runner.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        let probe = calls[0]["commandParts"].as_array().unwrap();
        assert_eq!(probe[..2], [json!("eos-overlay"), json!("install")]);
        assert!(!probe.contains(&json!("-y")), "the probe is run without -y");
        let install = calls[1]["commandParts"].as_array().unwrap();
        assert_eq!(
            install[..3],
            [json!("eos-overlay"), json!("install"), json!("-y")]
        );
        assert!(runner.misses().is_empty());
    }

    /// Every note the handlers made, in order.
    fn recorded_notes() -> (
        Arc<Mutex<Vec<EpicNote>>>,
        impl Fn(EpicNote) + Send + Sync + 'static,
    ) {
        let notes = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&notes);
        (notes, move |note| sink.lock().unwrap().push(note))
    }

    fn auth_step(exit: i64) -> RunnerScriptStep {
        RunnerScriptStep::for_subcommand("auth", "inline").with_inline(Transcript {
            case_id: "inline".to_string(),
            chunks: vec![Chunk {
                pipe: Pipe::Stdout,
                text: "[cli] INFO: done\n".to_string(),
            }],
            meta: json!({ "exit": { "code": exit } }),
        })
    }

    const LOGIN_SECRET: &str = "SECRET-exchange-code-31337";

    #[test]
    fn login_rejects_a_malformed_code_before_and_after_install_and_never_echoes_it() {
        let home = FakeHome::new("legendary-native-login-badargs-");
        let (installed, runner) = egl_ctx(&home, vec![]);
        let (notes, note) = recorded_notes();
        let cases: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!("")],
            vec![json!(5)],
            vec![json!(null)],
            vec![json!({ "code": LOGIN_SECRET })],
            vec![json!(LOGIN_SECRET), json!(LOGIN_SECRET)],
            vec![long_text(4097)],
        ];
        for args in cases {
            for ctx in [None, Some(Arc::clone(&installed))] {
                let err = block_on(login_over(
                    ctx,
                    || panic!("a rejected call asks for no runner host"),
                    tester,
                    &note,
                    args.clone(),
                ))
                .unwrap_err();
                assert!(err.contains("login"), "{err}");
                assert!(!err.contains(LOGIN_SECRET), "{err}");
            }
        }
        assert!(runner.calls().is_empty(), "a rejected call ran legendary");
        assert!(notes.lock().unwrap().is_empty());
        // A valid code with no context is the fixed not-ready word, and asks for no host.
        assert_eq!(
            block_on(login_over(
                None,
                || panic!("not ready asks for no host"),
                tester,
                &note,
                vec![json!(LOGIN_SECRET)],
            )),
            Err("legendary_login:not-ready".to_string())
        );
    }

    #[test]
    fn login_with_a_code_over_the_exchange_code_cap_answers_failed_and_runs_nothing() {
        let home = FakeHome::new("legendary-native-login-cap-");
        let (ctx, runner) = egl_ctx(&home, vec![]);
        let (notes, note) = recorded_notes();
        let answer = block_on(login_over(
            Some(ctx),
            host,
            tester,
            &note,
            vec![long_text(LOGIN_CODE_MAX_BYTES + 1)],
        ))
        .unwrap();
        assert_eq!(answer, json!({ "status": "failed" }));
        assert!(runner.calls().is_empty() && runner.misses().is_empty());
        assert!(notes.lock().unwrap().is_empty());
    }

    #[test]
    fn login_over_a_scripted_runner_answers_done_with_the_account_and_notes_the_sign_in_once() {
        let home = FakeHome::new("legendary-native-login-");
        let (ctx, runner) = egl_ctx(&home, vec![auth_step(0)]);
        signed_in(
            &ctx,
            r#"{"account_id":"acct-1","displayName":"Player One"}"#,
        );
        let (notes, note) = recorded_notes();
        let noted = AtomicBool::new(false);
        let answer = block_on(login_noting(
            Some(Arc::clone(&ctx)),
            host,
            || "the-os-user".to_string(),
            &note,
            &noted,
            vec![json!(LOGIN_SECRET)],
        ))
        .unwrap();
        assert_eq!(answer["status"], json!("done"));
        assert_eq!(answer["data"]["user"], json!("the-os-user"));
        assert_eq!(answer["data"]["account_id"], json!("acct-1"));
        assert!(!answer.to_string().contains(LOGIN_SECRET));
        assert_eq!(*notes.lock().unwrap(), vec![EpicNote::SignedIn]);
        assert_eq!(runner.calls().len(), 1, "{:?}", runner.calls());
        assert!(noted.load(Ordering::SeqCst));
    }

    #[test]
    fn login_that_legendary_refuses_answers_failed_and_notes_nothing() {
        let home = FakeHome::new("legendary-native-login-refused-");
        let (ctx, _runner) = egl_ctx(&home, vec![auth_step(1)]);
        let (notes, note) = recorded_notes();
        let noted = AtomicBool::new(false);
        let answer = block_on(login_noting(
            Some(ctx),
            host,
            tester,
            &note,
            &noted,
            vec![json!(LOGIN_SECRET)],
        ))
        .unwrap();
        assert_eq!(answer["status"], json!("failed"));
        assert!(
            notes.lock().unwrap().is_empty(),
            "a failed sign-in was noted"
        );
        assert!(
            !noted.load(Ordering::SeqCst),
            "no native path line for a refusal"
        );
    }

    #[test]
    fn login_logs_its_native_path_line_once_and_never_the_code() {
        let home = FakeHome::new("legendary-native-login-note-");
        let sink = Arc::new(LinesSink::default());
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let runner = ScriptedRunner::new(vec![auth_step(0), auth_step(0)], Vec::new());
        let launch = unique_launch(&home).with_log_sink(sink.clone());
        let ctx = Arc::new(build_ctx(Arc::new(launch), Platform::Mac, None).with_runner(runner));
        signed_in(&ctx, r#"{"account_id":"acct-1","displayName":"P"}"#);
        let (_notes, note) = recorded_notes();
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            block_on(login_noting(
                Some(Arc::clone(&ctx)),
                host,
                tester,
                &note,
                &noted,
                vec![json!(LOGIN_SECRET)],
            ))
            .unwrap();
        }
        let lines = native_lines(&sink);
        assert_eq!(
            lines,
            vec!["Legendary INFO login answered on the native path".to_string()],
            "{lines:?}"
        );
        for line in sink.lines() {
            assert!(
                !line.contains(LOGIN_SECRET),
                "a log line holds the code: {line}"
            );
        }
    }

    #[test]
    fn logout_rejects_an_argument_and_is_not_ready_before_install() {
        let home = FakeHome::new("legendary-native-logout-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-logout-argument-77";
        let (notes, note) = recorded_notes();
        for ctx in [None, Some(installed)] {
            for args in [vec![json!(secret)], vec![json!({ "appName": secret })]] {
                let err = block_on(logout_over(
                    ctx.clone(),
                    || panic!("a rejected call asks for no runner host"),
                    &note,
                    args,
                ))
                .unwrap_err();
                assert!(err.contains("logoutLegendary"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        // A rejected argument is not a sign-out: nothing is noted.
        assert!(notes.lock().unwrap().is_empty());
        // Not ready: the crate cannot run, the sign-out still ends the session in the owner's books (the TS noted before its rethrow).
        assert_eq!(
            block_on(logout_over(None, || panic!("no host"), &note, vec![])),
            Err("legendary_logout:not-ready".to_string())
        );
        assert_eq!(*notes.lock().unwrap(), vec![EpicNote::SignedOut]);
    }

    /// T-91.1-26: a context with no login window cannot wipe Epic's cookies, so the sign-out rejects with the crate's fixed word
    /// instead of resolving, and the owner is told of the sign-out all the same.
    #[test]
    fn logout_without_a_login_window_rejects_with_the_fixed_word_and_still_notes_the_sign_out() {
        let home = FakeHome::new("legendary-native-logout-nowindow-");
        let (ctx, runner) = egl_ctx(&home, vec![auth_step(0)]);
        let (notes, note) = recorded_notes();
        let err = block_on(logout_over(Some(ctx), host, &note, vec![])).unwrap_err();
        assert_eq!(err, "no-window");
        assert!(
            !runner.calls().is_empty(),
            "the sign-out ran no legendary command"
        );
        assert_eq!(*notes.lock().unwrap(), vec![EpicNote::SignedOut]);
    }
}
