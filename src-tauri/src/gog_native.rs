//! The native channels of the `gog` slice (Phase 92.1, 92.1-04, D-21): the GOG-only channels that need no GOG library state,
//! answered by the shell from Rust over the installed `GogCtx`. The sidecar registers none of them (one owner, D-12).
//!
//! `getGogdlVersion` is `gogdl --version` (the crate's `gog_version`), `getGOGLinuxInstallersLangs` the languages of a title's Linux
//! installers (`gog_linux_installer_languages`), `getPrivateBranchPassword` and `setPrivateBranchPassword` the stored branch password
//! (`gog_branch_password_get` and `_set`) and `getGogDiscounts` the discounts the info crate fetches, with the GOG access token
//! read from the Rust credentials only when a flag asks for the account filters.
//!
//! `authGOG` (92.1-13, D-21) is the sign-in: the authorization code the login window returned goes to the crate's `gog_login` as one
//! argv word and nothing else, and its `{ status, data? }` answer is passed through. `logoutGOG` is the one send of the slice, so the
//! slice has a FIFO worker (G-30-01: the renderer fires it and awaits nothing): it runs the crate's `gog_logout` to the end on that
//! worker, so a second sign-out waits for the first, and logs one fixed line for each error answer (T-91.1-26: a sign-out that left
//! cookies or credentials behind is never silent).
//!
//! Each invoke handler validates its arguments first, so a bad call is rejected the same way before and after the context is
//! installed, then answers `<op>:not-ready` until [`gog_dispatch::install`] has run. The renderer's arguments never reach a log line or
//! an error: a rejected call is the fixed invalid-args marker, and the branch password, the discounts token and the authorization code
//! are never logged or echoed (T-92.1-09, T-92.1-10, T-92.1-11, T-92.1-32).

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::library::reads::is_plain_app_name;
use gamelib_gog::saves::sync_saves::SYNC_FLAGS;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};

use crate::gog_dispatch::gog_ctx;
use crate::info_dispatch::{info_ctx, run_info_op};
use crate::launch_dispatch::runner_host;
use crate::native_router::{invalid_args, NativeCtx, NativeFuture, SendPayload};

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const GET_GOGDL_VERSION_NOTE: &str = "getGogdlVersion answered on the native path";
const GET_GOG_LINUX_INSTALLERS_LANGS_NOTE: &str =
    "getGOGLinuxInstallersLangs answered on the native path";
const GET_PRIVATE_BRANCH_PASSWORD_NOTE: &str =
    "getPrivateBranchPassword answered on the native path";
const SET_PRIVATE_BRANCH_PASSWORD_NOTE: &str =
    "setPrivateBranchPassword answered on the native path";
const GET_GOG_DISCOUNTS_NOTE: &str = "getGogDiscounts answered on the native path";
const SYNC_GOG_SAVES_NOTE: &str = "syncGOGSaves answered on the native path";
const GET_AVAILABLE_CYBERPUNK_MODS_NOTE: &str =
    "getAvailableCyberpunkMods answered on the native path";
const SET_CYBERPUNK_MOD_CONFIG_NOTE: &str = "setCyberpunkModConfig answered on the native path";
const AUTH_GOG_NOTE: &str = "authGOG answered on the native path";
const LOGOUT_GOG_NOTE: &str = "logoutGOG answered on the native path";
const CLEAR_ACHIEVEMENT_CACHE_NOTE: &str = "clearAchievementCache answered on the native path";

/// Whether each channel has logged its note line in this process.
static GET_GOGDL_VERSION_NOTED: AtomicBool = AtomicBool::new(false);
static GET_GOG_LINUX_INSTALLERS_LANGS_NOTED: AtomicBool = AtomicBool::new(false);
static GET_PRIVATE_BRANCH_PASSWORD_NOTED: AtomicBool = AtomicBool::new(false);
static SET_PRIVATE_BRANCH_PASSWORD_NOTED: AtomicBool = AtomicBool::new(false);
static GET_GOG_DISCOUNTS_NOTED: AtomicBool = AtomicBool::new(false);
static SYNC_GOG_SAVES_NOTED: AtomicBool = AtomicBool::new(false);
static GET_AVAILABLE_CYBERPUNK_MODS_NOTED: AtomicBool = AtomicBool::new(false);
static SET_CYBERPUNK_MOD_CONFIG_NOTED: AtomicBool = AtomicBool::new(false);
static AUTH_GOG_NOTED: AtomicBool = AtomicBool::new(false);
static LOGOUT_GOG_NOTED: AtomicBool = AtomicBool::new(false);
static CLEAR_ACHIEVEMENT_CACHE_NOTED: AtomicBool = AtomicBool::new(false);

/// The most UTF-16 units a renderer text argument may hold (`nonEmptyString()`'s default bound).
const TEXT_MAX_UTF16: usize = 4096;

/// The most UTF-16 units a private-branch password may hold (the renderer's schema).
const PASSWORD_MAX_UTF16: usize = 1024;

/// The bounds of the three locale texts of `getGogDiscounts`.
const COUNTRY_CODE_MAX_UTF16: usize = 16;
const LOCALE_MAX_UTF16: usize = 64;
const CURRENCY_CODE_MAX_UTF16: usize = 16;

/// Awaits `answer` and, when it is a successful answer (not a rejected argument, a not-ready context or a failure) and `noted` has
/// not been set, sets it and logs `line` at Info under the Gog prefix through the context. Only the first answer of a process logs;
/// a call with no installed context logs nothing.
async fn noting_first_answer<F>(
    ctx: Option<Arc<GogCtx>>,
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
                ctx.launch.log_sink.general(Prefix::Gog, Level::Info, line);
            }
        }
    }
    result
}

/// A channel that takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// One text, as `z.string().min(min).max(max)` checked it: at least `min` and at most `max` UTF-16 units. A rejection is the fixed
/// invalid-args marker naming the argument's path and the zod code, never the value.
pub(crate) fn check_text<'a>(
    channel: &'static str,
    path: &'static str,
    value: &'a Value,
    min: usize,
    max: usize,
) -> Result<&'a str, String> {
    let Value::String(text) = value else {
        return Err(invalid_args(channel, &[path], &["invalid_type"]));
    };
    let units = text.encode_utf16().count();
    if units < min {
        return Err(invalid_args(channel, &[path], &["too_small"]));
    }
    if units > max {
        return Err(invalid_args(channel, &[path], &["too_big"]));
    }
    Ok(text)
}

/// The one app-name argument of a channel: exactly one non-empty string of at most [`TEXT_MAX_UTF16`] units.
fn parse_app_name<'a>(channel: &'static str, args: &'a [Value]) -> Result<&'a str, String> {
    match args {
        [name] => check_text(channel, "0", name, 1, TEXT_MAX_UTF16),
        [] => Err(invalid_args(channel, &["(args)"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// The body of the native `getGogdlVersion` handler over a given context and runner host: `gogdl --version`, through the crate's
/// `gog_version` op. Takes no argument. Answers gogdl's output as printed (as the TypeScript did), or `invalid` when the run failed or could not start. `host` is the
/// shell's own facts, taken only once the context is there.
async fn gogdl_version_over(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getGogdlVersion", &args)?;
    let ctx = ctx.ok_or_else(|| "gog_version:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_version", &[host()], &ctx).await
}

/// [`gogdl_version_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn gogdl_version_noting(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_GOGDL_VERSION_NOTE,
        gogdl_version_over(ctx, host, args),
    )
    .await
}

/// The native `getGogdlVersion` handler (slice `gog`, D-21): the version `gogdl --version` prints.
pub(crate) fn get_gogdl_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(gogdl_version_noting(
        gog_ctx().cloned(),
        runner_host,
        &GET_GOGDL_VERSION_NOTED,
        args,
    ))
}

/// The body of the native `getGOGLinuxInstallersLangs` handler over a given context: the language of each Linux installer GOG lists for
/// the title (`["en-US"]` when GOG did not answer), through the crate's `gog_linux_installer_languages` op. The app name is a non-empty
/// string and, because it becomes part of a request URL, a plain one (ASCII letters and digits, `-` and `_`): any other is the fixed
/// invalid-args marker, before and after the install, and nothing is fetched.
async fn linux_installers_langs_over(
    ctx: Option<Arc<GogCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    let channel = "getGOGLinuxInstallersLangs";
    let app_name = parse_app_name(channel, &args)?;
    if !is_plain_app_name(app_name) {
        return Err(invalid_args(channel, &["0"], &["invalid_value"]));
    }
    let app_name = app_name.to_string();
    let ctx = ctx.ok_or_else(|| "gog_linux_installer_languages:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_linux_installer_languages", &[json!(app_name)], &ctx).await
}

/// [`linux_installers_langs_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn linux_installers_langs_noting(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_GOG_LINUX_INSTALLERS_LANGS_NOTE,
        linux_installers_langs_over(ctx, args),
    )
    .await
}

/// The native `getGOGLinuxInstallersLangs` handler (slice `gog`, D-21): the Linux installers' languages of a title.
pub(crate) fn get_gog_linux_installers_langs(
    _ctx: Arc<NativeCtx>,
    args: Vec<Value>,
) -> NativeFuture {
    Box::pin(linux_installers_langs_noting(
        gog_ctx().cloned(),
        &GET_GOG_LINUX_INSTALLERS_LANGS_NOTED,
        args,
    ))
}

/// The body of the native `getPrivateBranchPassword` handler over a given context: the password stored for a title, `""` for none,
/// through the crate's `gog_branch_password_get` op. The one answer that holds a password (D-21); it is never logged.
async fn private_branch_password_get_over(
    ctx: Option<Arc<GogCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    let app_name = parse_app_name("getPrivateBranchPassword", &args)?.to_string();
    let ctx = ctx.ok_or_else(|| "gog_branch_password_get:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_branch_password_get", &[json!(app_name)], &ctx).await
}

/// [`private_branch_password_get_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn private_branch_password_get_noting(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_PRIVATE_BRANCH_PASSWORD_NOTE,
        private_branch_password_get_over(ctx, args),
    )
    .await
}

/// The native `getPrivateBranchPassword` handler (slice `gog`, D-21): the stored private-branch password of a title.
pub(crate) fn get_private_branch_password(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(private_branch_password_get_noting(
        gog_ctx().cloned(),
        &GET_PRIVATE_BRANCH_PASSWORD_NOTED,
        args,
    ))
}

/// The two texts of `setPrivateBranchPassword`: a non-empty app name of at most [`TEXT_MAX_UTF16`] units and a password of at most
/// [`PASSWORD_MAX_UTF16`] units (empty allowed). A rejection never carries either value.
fn parse_set_private_branch_password(args: &[Value]) -> Result<(&str, &str), String> {
    let channel = "setPrivateBranchPassword";
    match args {
        [name, password] => Ok((
            check_text(channel, "0", name, 1, TEXT_MAX_UTF16)?,
            check_text(channel, "1", password, 0, PASSWORD_MAX_UTF16)?,
        )),
        [_] | [] => Err(invalid_args(channel, &["(args)"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// The body of the native `setPrivateBranchPassword` handler over a given context: stores the password for a title through the crate's
/// `gog_branch_password_set` op and answers `null`. The password reaches the op and nothing else: no log line and no error holds it.
async fn private_branch_password_set_over(
    ctx: Option<Arc<GogCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    let (app_name, password) = parse_set_private_branch_password(&args)?;
    let call = [json!(app_name), json!(password)];
    let ctx = ctx.ok_or_else(|| "gog_branch_password_set:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_branch_password_set", &call, &ctx).await
}

/// [`private_branch_password_set_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn private_branch_password_set_noting(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        SET_PRIVATE_BRANCH_PASSWORD_NOTE,
        private_branch_password_set_over(ctx, args),
    )
    .await
}

/// The native `setPrivateBranchPassword` handler (slice `gog`, D-21): stores a title's private-branch password.
pub(crate) fn set_private_branch_password(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(private_branch_password_set_noting(
        gog_ctx().cloned(),
        &SET_PRIVATE_BRANCH_PASSWORD_NOTED,
        args,
    ))
}

/// What `getGogDiscounts` asks for, after validation: the catalog locale (kept as the renderer sent it, which the info crate reads
/// strictly again) and the two account filters, each `false` when left out or `null`.
struct DiscountsRequest {
    locale: Value,
    hide_owned: bool,
    wishlist_only: bool,
}

/// One of the two optional booleans of `getGogDiscounts` (`optionalArg(z.boolean())`): absent, `null` or a boolean.
fn optional_flag(
    channel: &'static str,
    path: &'static str,
    value: Option<&Value>,
) -> Result<bool, String> {
    match value {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(invalid_args(channel, &[path], &["invalid_type"])),
    }
}

/// The arguments of `getGogDiscounts`, as `z.tuple([localeSettings, optional boolean, optional boolean])` checked them: a strict
/// `{ countryCode, locale, currencyCode }` object of strings (at most 16, 64 and 16 UTF-16 units) and the two optional booleans. A
/// rejection names the path and the zod code, never a value.
fn parse_get_gog_discounts(args: &[Value]) -> Result<DiscountsRequest, String> {
    let channel = "getGogDiscounts";
    if args.is_empty() {
        return Err(invalid_args(channel, &["(args)"], &["invalid_type"]));
    }
    if args.len() > 3 {
        return Err(invalid_args(channel, &["(args)"], &["too_big"]));
    }
    let Value::Object(locale) = &args[0] else {
        return Err(invalid_args(channel, &["0"], &["invalid_type"]));
    };
    if locale
        .keys()
        .any(|key| !["countryCode", "locale", "currencyCode"].contains(&key.as_str()))
    {
        return Err(invalid_args(channel, &["0"], &["unrecognized_keys"]));
    }
    for (key, path, max) in [
        ("countryCode", "0.countryCode", COUNTRY_CODE_MAX_UTF16),
        ("locale", "0.locale", LOCALE_MAX_UTF16),
        ("currencyCode", "0.currencyCode", CURRENCY_CODE_MAX_UTF16),
    ] {
        match locale.get(key) {
            Some(value) => {
                check_text(channel, path, value, 0, max)?;
            }
            None => return Err(invalid_args(channel, &[path], &["invalid_type"])),
        }
    }
    Ok(DiscountsRequest {
        locale: args[0].clone(),
        hide_owned: optional_flag(channel, "1", args.get(1))?,
        wishlist_only: optional_flag(channel, "2", args.get(2))?,
    })
}

/// The access token of the signed-in GOG account (the Rust credentials, `gogdl auth` behind them), or `None` signed out. Held in memory
/// for the one info call and never logged.
async fn access_token_of(ctx: Arc<GogCtx>) -> Option<String> {
    let host: RunnerHost = serde_json::from_value(runner_host()).ok()?;
    credentials::get(&ctx, &host)
        .await
        .and_then(|credentials| credentials.access_token().map(str::to_string))
}

/// The info crate's discounts op over `args`, in-process (the shell's own `InfoCtx`, on the blocking pool), or the fixed not-ready word.
async fn info_discounts(args: Vec<Value>) -> Result<Value, String> {
    let info = info_ctx().ok_or_else(|| "info_gog_discounts:not-ready".to_string())?;
    run_info_op(
        Arc::clone(info),
        "info_gog_discounts",
        args,
        "info_gog_discounts:failed",
    )
    .await
}

/// The body of the native `getGogDiscounts` handler over a given context, token source and info call: `info/discounts.ts`'s rule. The
/// credentials are read only when `hideOwned` or `wishlistOnly` asks for the account filters (a call with neither spawns no gogdl); a
/// signed-out read sends `token: null`, which the info crate answers by resetting both flags. The token is handed to the info call in
/// memory, in the one argument, and is never logged or answered (T-92.1-09). Answers the catalog's product list as the info op built it.
async fn discounts_over<T, TF, I, IF>(
    ctx: Option<Arc<GogCtx>>,
    token_of: T,
    info: I,
    args: Vec<Value>,
) -> Result<Value, String>
where
    T: FnOnce(Arc<GogCtx>) -> TF,
    TF: Future<Output = Option<String>>,
    I: FnOnce(Vec<Value>) -> IF,
    IF: Future<Output = Result<Value, String>>,
{
    let request = parse_get_gog_discounts(&args)?;
    let ctx = ctx.ok_or_else(|| "info_gog_discounts:not-ready".to_string())?;
    let token = if request.hide_owned || request.wishlist_only {
        token_of(ctx).await
    } else {
        None
    };
    info(vec![json!({
        "locale": request.locale,
        "hideOwned": request.hide_owned,
        "wishlistOnly": request.wishlist_only,
        "token": token,
    })])
    .await
}

/// [`discounts_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn discounts_noting<T, TF, I, IF>(
    ctx: Option<Arc<GogCtx>>,
    token_of: T,
    info: I,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String>
where
    T: FnOnce(Arc<GogCtx>) -> TF,
    TF: Future<Output = Option<String>>,
    I: FnOnce(Vec<Value>) -> IF,
    IF: Future<Output = Result<Value, String>>,
{
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_GOG_DISCOUNTS_NOTE,
        discounts_over(ctx, token_of, info, args),
    )
    .await
}

/// The native `getGogDiscounts` handler (slice `gog`, D-21): the GOG catalog's discounted products, filtered for the account when asked.
pub(crate) fn get_gog_discounts(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(discounts_noting(
        gog_ctx().cloned(),
        access_token_of,
        info_discounts,
        &GET_GOG_DISCOUNTS_NOTED,
        args,
    ))
}

/// The most save locations a `syncGOGSaves` call may carry (the renderer's schema).
const SAVE_LOCATIONS_MAX: usize = 1024;

/// What `syncGOGSaves` asks for, after validation: the app, the direction word (one of the crate's closed set) and the locations as the
/// renderer sent them (each a `{ name, location }` object the crate decodes strictly again).
struct SyncSavesRequest {
    app_name: String,
    direction: String,
    locations: Vec<Value>,
}

/// The argument paths a save-location list reports in a rejection: the list itself, one location, and its two members. A fixed set per
/// channel (the marker names a path, never a value), so a channel that takes the list at another position names that position.
pub(crate) struct SaveLocationPaths {
    pub(crate) list: &'static str,
    pub(crate) location: &'static str,
    pub(crate) name: &'static str,
    pub(crate) path: &'static str,
}

/// `syncGOGSaves` takes the list first.
const SYNC_LOCATION_PATHS: SaveLocationPaths = SaveLocationPaths {
    list: "0",
    location: "0",
    name: "0.name",
    path: "0.location",
};

/// One save location, as `z.strictObject({ name: z.string().max(4096), location: pathString })` checked it: the two members and no
/// other, the name at most [`TEXT_MAX_UTF16`] units, the location at most that many and with no NUL byte. A rejection names a fixed
/// path and the zod code, never a value.
fn check_save_location(
    channel: &'static str,
    location: &Value,
    paths: &SaveLocationPaths,
) -> Result<(), String> {
    let Value::Object(members) = location else {
        return Err(invalid_args(channel, &[paths.location], &["invalid_type"]));
    };
    if members.keys().any(|key| key != "name" && key != "location") {
        return Err(invalid_args(
            channel,
            &[paths.location],
            &["unrecognized_keys"],
        ));
    }
    for (key, path) in [("name", paths.name), ("location", paths.path)] {
        match members.get(key) {
            Some(value) => {
                let text = check_text(channel, path, value, 0, TEXT_MAX_UTF16)?;
                if key == "location" && text.contains('\0') {
                    return Err(invalid_args(channel, &[path], &["custom"]));
                }
            }
            None => return Err(invalid_args(channel, &[path], &["invalid_type"])),
        }
    }
    Ok(())
}

/// A list of save locations, as `z.array(location).max(1024)` checked it: an array of at most [`SAVE_LOCATIONS_MAX`] locations, each
/// one [`check_save_location`] accepts. Answers the locations as the renderer sent them.
pub(crate) fn check_save_locations<'a>(
    channel: &'static str,
    value: &'a Value,
    paths: &SaveLocationPaths,
) -> Result<&'a [Value], String> {
    let Value::Array(locations) = value else {
        return Err(invalid_args(channel, &[paths.list], &["invalid_type"]));
    };
    if locations.len() > SAVE_LOCATIONS_MAX {
        return Err(invalid_args(channel, &[paths.list], &["too_big"]));
    }
    for location in locations {
        check_save_location(channel, location, paths)?;
    }
    Ok(locations)
}

/// The arguments of `syncGOGSaves`, `[locations, appName, direction]`, checked before anything runs: the list of locations (at most
/// [`SAVE_LOCATIONS_MAX`]), a plain app name (it becomes part of a store key and a gogdl argument) and a direction word that is one of
/// the crate's [`SYNC_FLAGS`] and nothing else (T-92.1-22: gogdl takes the word as an argv word, so any other would name any flag it has).
fn parse_sync_gog_saves(args: &[Value]) -> Result<SyncSavesRequest, String> {
    let channel = "syncGOGSaves";
    let [locations, app_name, direction] = args else {
        return Err(if args.len() > 3 {
            invalid_args(channel, &["(args)"], &["too_big"])
        } else {
            invalid_args(channel, &["(args)"], &["invalid_type"])
        });
    };
    let locations = check_save_locations(channel, locations, &SYNC_LOCATION_PATHS)?;
    let app_name = check_text(channel, "1", app_name, 1, TEXT_MAX_UTF16)?;
    if !is_plain_app_name(app_name) {
        return Err(invalid_args(channel, &["1"], &["invalid_value"]));
    }
    let Value::String(direction) = direction else {
        return Err(invalid_args(channel, &["2"], &["invalid_type"]));
    };
    if !SYNC_FLAGS.contains(&direction.as_str()) {
        return Err(invalid_args(channel, &["2"], &["invalid_value"]));
    }
    Ok(SyncSavesRequest {
        app_name: app_name.to_string(),
        direction: direction.clone(),
        locations: locations.to_vec(),
    })
}

/// The body of the native `syncGOGSaves` handler over a given context and runner host: validates the renderer's arguments, then runs the
/// crate's `gog_sync_saves` (`[{ appName, arg, locations }, RunnerHost]`) and answers the text gogdl printed (or one of the op's fixed
/// answers, such as `Unable to sync saves, no credentials`). The direction word is checked first, so a word outside the closed set is the
/// fixed invalid-args marker, before and after the install, and no gogdl run is started. No location, path or gogdl timestamp is logged
/// here (the crate's own lines carry none).
async fn sync_gog_saves_over(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let request = parse_sync_gog_saves(&args)?;
    let ctx = ctx.ok_or_else(|| "gog_sync_saves:not-ready".to_string())?;
    let call = [
        json!({
            "appName": request.app_name,
            "arg": request.direction,
            "locations": request.locations,
        }),
        host(),
    ];
    gamelib_gog::dispatch("gog_sync_saves", &call, &ctx).await
}

/// [`sync_gog_saves_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn sync_gog_saves_noting(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        SYNC_GOG_SAVES_NOTE,
        sync_gog_saves_over(ctx, host, args),
    )
    .await
}

/// The native `syncGOGSaves` handler (slice `gog`, D-21): one `gogdl save-sync` per save location, in the direction asked.
pub(crate) fn sync_gog_saves(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(sync_gog_saves_noting(
        gog_ctx().cloned(),
        runner_host,
        &SYNC_GOG_SAVES_NOTED,
        args,
    ))
}

/// The body of the native `getAvailableCyberpunkMods` handler over a given context: the folders of the installed Cyberpunk 2077's `mods`
/// folder that hold an `info.json`, in name order (`[]` when the game is not installed or has none), through the crate's
/// `gog_cyberpunk_mods` op over the Rust GOG library. Takes no argument and no runner host.
async fn available_cyberpunk_mods_over(
    ctx: Option<Arc<GogCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getAvailableCyberpunkMods", &args)?;
    let ctx = ctx.ok_or_else(|| "gog_cyberpunk_mods:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_cyberpunk_mods", &[], &ctx).await
}

/// [`available_cyberpunk_mods_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn available_cyberpunk_mods_noting(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_AVAILABLE_CYBERPUNK_MODS_NOTE,
        available_cyberpunk_mods_over(ctx, args),
    )
    .await
}

/// The native `getAvailableCyberpunkMods` handler (slice `gog`, D-21): the installed Cyberpunk 2077's REDmod folders.
pub(crate) fn get_available_cyberpunk_mods(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(available_cyberpunk_mods_noting(
        gog_ctx().cloned(),
        &GET_AVAILABLE_CYBERPUNK_MODS_NOTED,
        args,
    ))
}

/// The most mod names a `setCyberpunkModConfig` call may carry (the renderer's schema).
const MODS_TO_LOAD_MAX: usize = 4096;

/// The argument of `setCyberpunkModConfig`, as `z.tuple([z.strictObject({ enabled: z.boolean(), modsToLoad: z.array(z.string().max(4096))
/// .max(4096) })])` checked it: one object with exactly the two members. A rejection names a fixed path and the zod code, never a value.
fn parse_set_cyberpunk_mod_config(args: &[Value]) -> Result<Value, String> {
    let channel = "setCyberpunkModConfig";
    let [config] = args else {
        return Err(if args.len() > 1 {
            invalid_args(channel, &["(args)"], &["too_big"])
        } else {
            invalid_args(channel, &["(args)"], &["invalid_type"])
        });
    };
    let Value::Object(members) = config else {
        return Err(invalid_args(channel, &["0"], &["invalid_type"]));
    };
    if members
        .keys()
        .any(|key| key != "enabled" && key != "modsToLoad")
    {
        return Err(invalid_args(channel, &["0"], &["unrecognized_keys"]));
    }
    let Some(Value::Bool(enabled)) = members.get("enabled") else {
        return Err(invalid_args(channel, &["0.enabled"], &["invalid_type"]));
    };
    let Some(Value::Array(mods)) = members.get("modsToLoad") else {
        return Err(invalid_args(channel, &["0.modsToLoad"], &["invalid_type"]));
    };
    if mods.len() > MODS_TO_LOAD_MAX {
        return Err(invalid_args(channel, &["0.modsToLoad"], &["too_big"]));
    }
    for name in mods {
        check_text(channel, "0.modsToLoad", name, 0, TEXT_MAX_UTF16)?;
    }
    Ok(json!({ "enabled": enabled, "modsToLoad": mods }))
}

/// The body of the native `setCyberpunkModConfig` handler over a given context: records whether the REDmod mods are switched on and which
/// to load in the installed Cyberpunk 2077's record (a game that is not installed is left alone), through the crate's
/// `gog_set_cyberpunk_mod_config` op. An extra member is the fixed invalid-args marker. Answers `null`.
async fn set_cyberpunk_mod_config_over(
    ctx: Option<Arc<GogCtx>>,
    args: Vec<Value>,
) -> Result<Value, String> {
    let config = parse_set_cyberpunk_mod_config(&args)?;
    let ctx = ctx.ok_or_else(|| "gog_set_cyberpunk_mod_config:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_set_cyberpunk_mod_config", &[config], &ctx).await
}

/// [`set_cyberpunk_mod_config_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn set_cyberpunk_mod_config_noting(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        SET_CYBERPUNK_MOD_CONFIG_NOTE,
        set_cyberpunk_mod_config_over(ctx, args),
    )
    .await
}

/// The native `setCyberpunkModConfig` handler (slice `gog`, D-21): saves the installed Cyberpunk 2077's REDmod configuration.
pub(crate) fn set_cyberpunk_mod_config(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(set_cyberpunk_mod_config_noting(
        gog_ctx().cloned(),
        &SET_CYBERPUNK_MOD_CONFIG_NOTED,
        args,
    ))
}

/// The one argument of `authGOG`, as `z.tuple([nonEmptyString(4096)])` checked it: exactly one non-empty text of at most
/// [`TEXT_MAX_UTF16`] units. It is an OAuth authorization code, so a rejection names a fixed path and the zod code, never the value.
fn parse_auth_gog(args: &[Value]) -> Result<&str, String> {
    let channel = "authGOG";
    match args {
        [code] => check_text(channel, "0", code, 1, TEXT_MAX_UTF16),
        [] => Err(invalid_args(channel, &["(args)"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

/// The body of the native `authGOG` handler over a given context and runner host: validates the code, then runs the crate's `gog_login`
/// (`[code, RunnerHost]`) and answers its `{ status: "done" | "error", data? }` as it is. The code reaches the op and nothing else (it is
/// argv behind a secret in the crate, T-92.1-32): no log line, answer or error here holds it. An exchange gogdl accepted without a token
/// and a run that could not start are the op's `{ status: "error" }`, which the renderer reads as a failed sign-in.
async fn auth_gog_over(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let code = parse_auth_gog(&args)?;
    let ctx = ctx.ok_or_else(|| "gog_login:not-ready".to_string())?;
    let call = [json!(code), host()];
    gamelib_gog::dispatch("gog_login", &call, &ctx).await
}

/// [`auth_gog_over`] with the D-53 once-per-boot line, logged on the first completed sign-in (`status` is `done`), not on a refused code.
async fn auth_gog_noting(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    let result = auth_gog_over(ctx.clone(), host, args).await;
    if let (Ok(answer), Some(ctx)) = (&result, ctx) {
        if answer.get("status") == Some(&json!("done")) && !noted.swap(true, Ordering::SeqCst) {
            ctx.launch
                .log_sink
                .general(Prefix::Gog, Level::Info, AUTH_GOG_NOTE);
        }
    }
    result
}

/// The native `authGOG` handler (slice `gog`, D-21): signs in with the authorization code the login window returned.
pub(crate) fn auth_gog(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(auth_gog_noting(
        gog_ctx().cloned(),
        runner_host,
        &AUTH_GOG_NOTED,
        args,
    ))
}

/// The fixed line each error answer of `gog_logout` leaves in the log, with its level: the word and nothing else (no cookie, host
/// count or path). A word the crate does not name (a shutdown, a panic) is `failed`.
fn logout_error_line(answer: &str) -> (Level, &'static str) {
    match answer {
        "gog_logout:cookies-remain" => (Level::Error, "GOG logout: cookies-remain"),
        "gog_logout:credentials-remain" => (Level::Error, "GOG logout: credentials-remain"),
        "gog_logout:store-unavailable" => (Level::Error, "GOG logout: store-unavailable"),
        "gog_logout:cancelled" => (Level::Warning, "GOG logout: cancelled"),
        _ => (Level::Error, "GOG logout: failed"),
    }
}

/// The body of the native `logoutGOG` send over a given context: runs the crate's `gog_logout` (no argument, no runner host) to the end
/// on the calling thread, which is the gog slice's worker, so a second sign-out waits for the first. The answer is dropped, as a send has
/// no reply: an error answer is one fixed line ([`logout_error_line`], T-91.1-26) and the first sign-out that completes cleanly logs
/// the D-53 line. A call before the context is installed is the fixed `gog_logout:not-ready` the worker logs by channel only.
fn logout_gog_over(ctx: Option<Arc<GogCtx>>, noted: &AtomicBool) -> Result<(), String> {
    let ctx = ctx.ok_or_else(|| "gog_logout:not-ready".to_string())?;
    // The worker is a plain thread, so the runtime can be driven from it; the op runs its own task holding its own registrant.
    match tauri::async_runtime::block_on(gamelib_gog::dispatch("gog_logout", &[], &ctx)) {
        Ok(_) => {
            if !noted.swap(true, Ordering::SeqCst) {
                ctx.launch
                    .log_sink
                    .general(Prefix::Gog, Level::Info, LOGOUT_GOG_NOTE);
            }
        }
        Err(answer) => {
            let (level, line) = logout_error_line(&answer);
            ctx.launch.log_sink.general(Prefix::Gog, level, line);
        }
    }
    Ok(())
}

/// The native `logoutGOG` send (slice `gog`, D-21; G-30-01: a send, never an invoke): signs out of GOG on the slice's FIFO worker.
pub(crate) fn logout_gog() -> Result<(), String> {
    logout_gog_over(gog_ctx().cloned(), &LOGOUT_GOG_NOTED)
}

/// The longest app name a `clearAchievementCache` send takes, in UTF-16 units (the TS schema's bound).
const APP_NAME_MAX_UTF16: usize = 4096;

/// Validate the args of a `clearAchievementCache` send: exactly one non-empty app name.
pub(crate) fn parse_clear_achievement_cache(args: &[Value]) -> Result<SendPayload, &'static str> {
    match args {
        [Value::String(app)] if app.is_empty() => Err("too_small"),
        [Value::String(app)] if app.encode_utf16().count() > APP_NAME_MAX_UTF16 => Err("too_big"),
        [Value::String(app)] => Ok(SendPayload::GogClearAchievements(app.clone())),
        _ => Err("bad-args"),
    }
}

/// The body of the native `clearAchievementCache` send over a given context: the crate's `gog_achievements_clear` for one
/// app, run to the end on the gog slice's worker. A send has no reply, so the outcome is one fixed log line (the app name is
/// the renderer's argument, so no line holds it). A call before the context is installed is a failure like any other.
fn clear_achievement_cache_over(
    ctx: Option<Arc<GogCtx>>,
    noted: &AtomicBool,
    app: &str,
    log: impl FnOnce(Level, &'static str),
) {
    let answer = ctx
        .ok_or_else(|| "gog_achievements_clear:not-ready".to_string())
        .and_then(|ctx| {
            tauri::async_runtime::block_on(gamelib_gog::dispatch(
                "gog_achievements_clear",
                &[json!(app)],
                &ctx,
            ))?;
            if !noted.swap(true, Ordering::SeqCst) {
                ctx.launch
                    .log_sink
                    .general(Prefix::Gog, Level::Info, CLEAR_ACHIEVEMENT_CACHE_NOTE);
            }
            Ok(())
        });
    match answer {
        Ok(()) => log(Level::Info, "Achievement cache was cleared"),
        Err(_) => log(Level::Warning, "Could not clear the GOG achievement cache"),
    }
}

/// The native `clearAchievementCache` send (slice `gog`).
pub(crate) fn clear_achievement_cache(app: &str) -> Result<(), String> {
    clear_achievement_cache_over(
        gog_ctx().cloned(),
        &CLEAR_ACHIEVEMENT_CACHE_NOTED,
        app,
        |level, line| gamelib_log::log(Prefix::Backend, level, line),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    use gamelib_gog::ctx::Platform;
    use gamelib_gog::http::{Http, HttpError, HttpFuture, Request, Response};
    use gamelib_gog::runner::{GogRunner, SeamFuture};
    use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs};
    use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use tauri::async_runtime::block_on;

    use crate::ipc_contract::IPC_INVALID_ARGS_MARKER;

    use crate::gog_dispatch::build_ctx;
    use crate::gog_dispatch::tests::bare_ctx;
    use crate::legendary_dispatch::tests::launch_over;

    /// What a context logged, as the message text only.
    #[derive(Default)]
    struct RecordingLogSink {
        lines: Mutex<Vec<String>>,
    }

    impl LaunchLogSink for RecordingLogSink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<gamelib_log::TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.lines.lock().unwrap().push(msg.to_string());
        }
    }

    /// A runner that answers every gogdl call with `stdout` and counts the calls.
    struct CountingRunner {
        stdout: String,
        calls: AtomicUsize,
    }

    impl GogRunner for CountingRunner {
        fn run<'a>(
            &'a self,
            _args: RunnerCallArgs,
            _host: &'a RunnerHost,
            _sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let stdout = self.stdout.clone();
            Box::pin(async move {
                ExecResult {
                    stdout,
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                }
            })
        }
    }

    /// An HTTP seam that answers every request with one body and records the URLs it was asked for.
    struct FixedHttp {
        body: String,
        urls: Mutex<Vec<String>>,
    }

    impl Http for FixedHttp {
        fn send(&self, request: Request) -> HttpFuture<'_> {
            self.urls.lock().unwrap().push(request.url);
            let body = self.body.clone().into_bytes();
            Box::pin(async move {
                if body.is_empty() {
                    Err(HttpError::Network("no answer".to_string()))
                } else {
                    Ok(Response {
                        status: 200,
                        headers: Vec::new(),
                        body,
                    })
                }
            })
        }
    }

    /// A context over a fake home whose log sink is `sink`, whose gogdl runner is `runner` and whose HTTP seam is `http`.
    fn test_ctx(
        home: &FakeHome,
        sink: &Arc<RecordingLogSink>,
        runner: Arc<CountingRunner>,
        http: Arc<FixedHttp>,
    ) -> Arc<GogCtx> {
        test_ctx_on(Platform::Linux, home, sink, runner, http)
    }

    /// [`test_ctx`] for a given platform (a Mac context has the cookie step, and no login window here).
    fn test_ctx_on(
        platform: Platform,
        home: &FakeHome,
        sink: &Arc<RecordingLogSink>,
        runner: Arc<CountingRunner>,
        http: Arc<FixedHttp>,
    ) -> Arc<GogCtx> {
        // The gogdl binary the runner is asked for: the alternative-binary setting names one, so no bundled binary is looked for.
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altGogdlBin": "/opt/gogdl/gogdl" } })
                .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over(home.root()))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink.clone());
        Arc::new(
            build_ctx(Arc::new(launch), platform)
                .with_runner(runner)
                .with_http(http),
        )
    }

    fn runner(stdout: &str) -> Arc<CountingRunner> {
        Arc::new(CountingRunner {
            stdout: stdout.to_string(),
            calls: AtomicUsize::new(0),
        })
    }

    fn http(body: &str) -> Arc<FixedHttp> {
        Arc::new(FixedHttp {
            body: body.to_string(),
            urls: Mutex::new(Vec::new()),
        })
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    fn never_host() -> Value {
        panic!("a rejected call takes no runner host")
    }

    fn locale() -> Value {
        json!({ "countryCode": "US", "locale": "en-US", "currencyCode": "USD" })
    }

    #[test]
    fn gogdl_version_is_rejected_with_an_argument_and_is_not_ready_before_install() {
        let secret = "SECRET-gogdl-version-argument-5";
        let home = FakeHome::new("gog-native-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(gogdl_version_over(ctx.clone(), never_host, args)).unwrap_err();
                assert!(err.contains("getGogdlVersion"), "{err}");
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(gogdl_version_over(None, never_host, vec![])),
            Err("gog_version:not-ready".to_string())
        );
    }

    #[test]
    fn gogdl_version_answers_the_runs_text_and_logs_the_native_path_line_once() {
        let home = FakeHome::new("gog-native-version-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner("1.3.0\n");
        let ctx = test_ctx(&home, &sink, fake.clone(), http(""));
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            let answer = block_on(gogdl_version_noting(
                Some(Arc::clone(&ctx)),
                host,
                &noted,
                vec![],
            ))
            .unwrap();
            assert_eq!(answer, json!("1.3.0\n"));
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![GET_GOGDL_VERSION_NOTE.to_string()],
            "once per boot, not once per call"
        );
    }

    #[test]
    fn a_rejected_or_not_ready_answer_logs_no_native_path_line() {
        let home = FakeHome::new("gog-native-no-note-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        let noted = AtomicBool::new(false);
        // A rejected argument.
        assert!(block_on(gogdl_version_noting(
            Some(Arc::clone(&ctx)),
            never_host,
            &noted,
            vec![json!(1)]
        ))
        .is_err());
        // No installed context.
        assert!(block_on(gogdl_version_noting(None, never_host, &noted, vec![])).is_err());
        assert!(sink.lines.lock().unwrap().is_empty());
        assert!(!noted.load(Ordering::SeqCst), "the flag stays unset");
    }

    #[test]
    fn linux_installers_langs_validates_first_refuses_a_name_that_changes_the_url_and_reaches_the_op(
    ) {
        let secret = "SECRET/../name";
        let home = FakeHome::new("gog-native-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in [
                vec![],
                vec![json!("")],
                vec![json!(5)],
                vec![json!(null)],
                vec![json!("a"), json!("b")],
                vec![json!("x".repeat(4097))],
                // Not a plain name: it would become part of the request URL.
                vec![json!(secret)],
                vec![json!("a b")],
                vec![json!("a?b")],
                vec![json!("-flag")],
            ] {
                let err = block_on(linux_installers_langs_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("getGOGLinuxInstallersLangs"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(linux_installers_langs_over(None, vec![json!("123")])),
            Err("gog_linux_installer_languages:not-ready".to_string())
        );
        // Over an installed context the op's own answer: the Linux installers' languages from the product answer.
        let home = FakeHome::new("gog-native-langs-");
        let sink = Arc::new(RecordingLogSink::default());
        let product = r#"{"downloads":{"installers":[
            {"os":"windows","language":"en-US"},
            {"os":"linux","language":"en-US"},
            {"os":"linux","language":"de-DE"}]}}"#;
        let fixed = http(product);
        let ctx = test_ctx(&home, &sink, runner(""), fixed.clone());
        let noted = AtomicBool::new(false);
        assert_eq!(
            block_on(linux_installers_langs_noting(
                Some(Arc::clone(&ctx)),
                &noted,
                vec![json!("1207658924")]
            )),
            Ok(json!(["en-US", "de-DE"]))
        );
        assert_eq!(fixed.urls.lock().unwrap().len(), 1);
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![GET_GOG_LINUX_INSTALLERS_LANGS_NOTE.to_string()]
        );
        // GOG not answering is the op's `["en-US"]`.
        let silent = test_ctx(&home, &sink, runner(""), http(""));
        assert_eq!(
            block_on(linux_installers_langs_over(
                Some(silent),
                vec![json!("1207658924")]
            )),
            Ok(json!(["en-US"]))
        );
    }

    #[test]
    fn the_branch_password_round_trips_and_no_log_line_or_error_holds_it() {
        let home = FakeHome::new("gog-native-branch-password-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        let password = "pw-SECRET-branch-8841";
        let get_noted = AtomicBool::new(false);
        let set_noted = AtomicBool::new(false);
        // Nothing stored yet: the empty text.
        assert_eq!(
            block_on(private_branch_password_get_noting(
                Some(Arc::clone(&ctx)),
                &get_noted,
                vec![json!("123")]
            )),
            Ok(json!(""))
        );
        assert_eq!(
            block_on(private_branch_password_set_noting(
                Some(Arc::clone(&ctx)),
                &set_noted,
                vec![json!("123"), json!(password)]
            )),
            Ok(Value::Null)
        );
        assert_eq!(
            block_on(private_branch_password_get_noting(
                Some(Arc::clone(&ctx)),
                &get_noted,
                vec![json!("123")]
            )),
            Ok(json!(password))
        );
        // An empty password is stored as none.
        assert_eq!(
            block_on(private_branch_password_set_over(
                Some(Arc::clone(&ctx)),
                vec![json!("123"), json!("")]
            )),
            Ok(Value::Null)
        );
        assert_eq!(
            block_on(private_branch_password_get_over(
                Some(Arc::clone(&ctx)),
                vec![json!("123")]
            )),
            Ok(json!(""))
        );
        let lines = sink.lines.lock().unwrap();
        assert!(
            lines.iter().all(|line| !line.contains(password)),
            "a log line holds the password: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.as_str() == GET_PRIVATE_BRANCH_PASSWORD_NOTE)
                .count(),
            1
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.as_str() == SET_PRIVATE_BRANCH_PASSWORD_NOTE)
                .count(),
            1
        );
    }

    #[test]
    fn the_branch_password_channels_validate_first_and_never_echo_a_value() {
        let secret = "SECRET-branch-argument-61";
        let home = FakeHome::new("gog-native-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in [
                vec![],
                vec![json!("")],
                vec![json!(5)],
                vec![json!("a"), json!("b")],
                vec![json!({ "x": secret })],
            ] {
                let err =
                    block_on(private_branch_password_get_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("getPrivateBranchPassword"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
            for args in [
                vec![],
                vec![json!("123")],
                vec![json!(""), json!("pw")],
                vec![json!(5), json!("pw")],
                vec![json!("123"), json!(5)],
                vec![json!("123"), json!(secret.repeat(100))],
                vec![json!("123"), json!("pw"), json!(secret)],
            ] {
                let err =
                    block_on(private_branch_password_set_over(ctx.clone(), args)).unwrap_err();
                assert!(err.contains("setPrivateBranchPassword"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(private_branch_password_get_over(None, vec![json!("123")])),
            Err("gog_branch_password_get:not-ready".to_string())
        );
        assert_eq!(
            block_on(private_branch_password_set_over(
                None,
                vec![json!("123"), json!("pw")]
            )),
            Err("gog_branch_password_set:not-ready".to_string())
        );
        // 1024 units pass, one more does not; the bound is in UTF-16 units, as zod counts.
        assert!(parse_set_private_branch_password(&[json!("a"), json!("x".repeat(1024))]).is_ok());
        assert!(parse_set_private_branch_password(&[json!("a"), json!("x".repeat(1025))]).is_err());
        assert!(
            parse_set_private_branch_password(&[json!("a"), json!("\u{1F600}".repeat(513))])
                .is_err()
        );
    }

    /// A token source that records whether it was asked and answers `token`.
    fn token_source(
        asked: &Arc<AtomicUsize>,
        token: Option<&'static str>,
    ) -> impl FnOnce(Arc<GogCtx>) -> std::future::Ready<Option<String>> {
        let asked = Arc::clone(asked);
        move |_ctx| {
            asked.fetch_add(1, Ordering::SeqCst);
            std::future::ready(token.map(str::to_string))
        }
    }

    /// An info call that records the one argument it was handed and answers a fixed product list.
    fn info_recording(
        seen: &Arc<Mutex<Vec<Value>>>,
    ) -> impl FnOnce(Vec<Value>) -> std::future::Ready<Result<Value, String>> {
        let seen = Arc::clone(seen);
        move |args| {
            seen.lock().unwrap().extend(args);
            std::future::ready(Ok(json!([{ "id": "1" }])))
        }
    }

    #[test]
    fn discounts_without_a_filter_flag_reads_no_credentials_and_sends_a_null_token() {
        let home = FakeHome::new("gog-native-discounts-plain-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner("");
        let ctx = test_ctx(&home, &sink, fake.clone(), http(""));
        for args in [
            vec![locale()],
            vec![locale(), json!(false), json!(false)],
            vec![locale(), Value::Null, Value::Null],
        ] {
            let asked = Arc::new(AtomicUsize::new(0));
            let seen = Arc::new(Mutex::new(Vec::new()));
            let answer = block_on(discounts_over(
                Some(Arc::clone(&ctx)),
                token_source(&asked, Some("TOKEN-never-read")),
                info_recording(&seen),
                args,
            ));
            assert_eq!(answer, Ok(json!([{ "id": "1" }])));
            assert_eq!(asked.load(Ordering::SeqCst), 0, "no credentials read");
            assert_eq!(
                *seen.lock().unwrap(),
                vec![json!({
                    "locale": locale(),
                    "hideOwned": false,
                    "wishlistOnly": false,
                    "token": null
                })]
            );
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0, "no gogdl spawned");
    }

    #[test]
    fn discounts_with_a_filter_flag_reads_the_credentials_once_and_hands_the_token_to_the_info_call_only(
    ) {
        let home = FakeHome::new("gog-native-discounts-token-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        let token = "TOKEN-SECRET-gog-access-3391";
        let noted = AtomicBool::new(false);
        for (hide, wish) in [(true, false), (false, true), (true, true)] {
            let asked = Arc::new(AtomicUsize::new(0));
            let seen = Arc::new(Mutex::new(Vec::new()));
            let answer = block_on(discounts_noting(
                Some(Arc::clone(&ctx)),
                token_source(&asked, Some(token)),
                info_recording(&seen),
                &noted,
                vec![locale(), json!(hide), json!(wish)],
            ));
            assert_eq!(answer, Ok(json!([{ "id": "1" }])), "{hide} {wish}");
            assert_eq!(asked.load(Ordering::SeqCst), 1, "{hide} {wish}");
            assert_eq!(
                *seen.lock().unwrap(),
                vec![json!({
                    "locale": locale(),
                    "hideOwned": hide,
                    "wishlistOnly": wish,
                    "token": token
                })]
            );
            assert!(!answer.unwrap().to_string().contains(token));
        }
        // A signed-out read sends `null`, which the info crate answers by resetting both flags.
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        block_on(discounts_over(
            Some(Arc::clone(&ctx)),
            token_source(&asked, None),
            info_recording(&seen),
            vec![locale(), json!(true)],
        ))
        .unwrap();
        assert_eq!(seen.lock().unwrap()[0]["token"], Value::Null);
        // T-92.1-09: no log line holds the token.
        let lines = sink.lines.lock().unwrap();
        assert!(
            lines.iter().all(|line| !line.contains(token)),
            "a log line holds the token: {lines:?}"
        );
        assert_eq!(*lines, vec![GET_GOG_DISCOUNTS_NOTE.to_string()]);
    }

    #[test]
    fn discounts_validates_first_is_not_ready_and_never_echoes_a_value() {
        let secret = "SECRET-discounts-argument-47";
        let never_token = |_ctx: Arc<GogCtx>| -> std::future::Ready<Option<String>> {
            panic!("a rejected call reads no credentials")
        };
        let never_info = |_args: Vec<Value>| -> std::future::Ready<Result<Value, String>> {
            panic!("a rejected call asks no info op")
        };
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({})],
            vec![json!({ "countryCode": "US", "locale": "en-US" })],
            vec![json!({ "countryCode": 1, "locale": "en-US", "currencyCode": "USD" })],
            vec![
                json!({ "countryCode": "US", "locale": "en-US", "currencyCode": "USD", "x": secret }),
            ],
            vec![
                json!({ "countryCode": secret.repeat(2), "locale": "en-US", "currencyCode": "USD" }),
            ],
            vec![json!({ "countryCode": "US", "locale": secret.repeat(3), "currencyCode": "USD" })],
            vec![json!({ "countryCode": "US", "locale": "en-US", "currencyCode": secret })],
            vec![locale(), json!(secret)],
            vec![locale(), json!(false), json!(1)],
            vec![locale(), json!(false), json!(false), json!(secret)],
        ];
        let home = FakeHome::new("gog-native-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in &bad {
                let err = block_on(discounts_over(
                    ctx.clone(),
                    never_token,
                    never_info,
                    args.clone(),
                ))
                .unwrap_err();
                assert!(err.contains("getGogDiscounts"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        assert_eq!(
            block_on(discounts_over(
                None,
                token_source(&asked, Some("t")),
                info_recording(&seen),
                vec![locale(), json!(true)]
            )),
            Err("info_gog_discounts:not-ready".to_string())
        );
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        assert!(seen.lock().unwrap().is_empty());
        // A locale text of exactly the bound passes.
        assert!(parse_get_gog_discounts(&[json!({
            "countryCode": "x".repeat(16),
            "locale": "x".repeat(64),
            "currencyCode": ""
        })])
        .is_ok());
    }

    fn save_location() -> Value {
        json!({ "name": "Saves", "location": "/home/u/.config/game/saves" })
    }

    #[test]
    fn sync_gog_saves_refuses_a_direction_outside_the_closed_set_before_any_gogdl_run() {
        // T-92.1-22: the direction word is checked first, so a fifth word starts no run, whether or not the context is there.
        let secret = "SECRET-direction-word-77";
        let home = FakeHome::new("gog-native-sync-closed-set-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner("");
        let ctx = test_ctx(&home, &sink, fake.clone(), http(""));
        for ctx in [None, Some(Arc::clone(&ctx))] {
            for direction in [
                json!("--skip-everything"),
                json!(""),
                json!("--skip-upload --force-upload"),
                json!("--SKIP-UPLOAD"),
                json!(secret),
                json!(5),
                json!(null),
            ] {
                let err = block_on(sync_gog_saves_over(
                    ctx.clone(),
                    never_host,
                    vec![json!([save_location()]), json!("123"), direction],
                ))
                .unwrap_err();
                assert!(err.contains("syncGOGSaves"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0, "no gogdl run");
        assert!(sink.lines.lock().unwrap().is_empty());
    }

    #[test]
    fn sync_gog_saves_validates_every_argument_first_and_never_echoes_a_value() {
        let secret = "SECRET-sync-argument-31";
        let home = FakeHome::new("gog-native-sync-validate-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner("");
        let ctx = test_ctx(&home, &sink, fake.clone(), http(""));
        let word = || json!("--skip-upload");
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!([]), json!("123")],
            vec![json!([]), json!("123"), word(), json!(secret)],
            vec![json!(secret), json!("123"), word()],
            vec![json!({ "name": secret }), json!("123"), word()],
            vec![json!([secret]), json!("123"), word()],
            vec![json!([{ "name": "n" }]), json!("123"), word()],
            vec![json!([{ "location": "/p" }]), json!("123"), word()],
            vec![
                json!([{ "name": 1, "location": "/p" }]),
                json!("123"),
                word(),
            ],
            vec![
                json!([{ "name": "n", "location": null }]),
                json!("123"),
                word(),
            ],
            vec![
                json!([{ "name": "n", "location": "/p", "x": secret }]),
                json!("123"),
                word(),
            ],
            vec![
                json!([{ "name": "n", "location": "/p\u{0}x" }]),
                json!("123"),
                word(),
            ],
            vec![
                json!([{ "name": "x".repeat(4097), "location": "/p" }]),
                json!("123"),
                word(),
            ],
            vec![
                json!([{ "name": "n", "location": secret.repeat(200) }]),
                json!("123"),
                word(),
            ],
            vec![json!(vec![save_location(); 1025]), json!("123"), word()],
            vec![json!([]), json!(""), word()],
            vec![json!([]), json!(5), word()],
            // Not a plain name: it would become part of a store key and a gogdl argument.
            vec![json!([]), json!("a b"), word()],
            vec![json!([]), json!("../x"), word()],
            vec![json!([]), json!("-flag"), word()],
            vec![json!([]), json!(format!("{secret}/x")), word()],
        ];
        for ctx in [None, Some(Arc::clone(&ctx))] {
            for args in &bad {
                let err = block_on(sync_gog_saves_over(ctx.clone(), never_host, args.clone()))
                    .unwrap_err();
                assert!(err.contains("syncGOGSaves"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0, "no gogdl run");
        // The bounds themselves pass: 1024 locations, texts of exactly 4096 units, each of the four words.
        for word in SYNC_FLAGS {
            assert!(parse_sync_gog_saves(&[json!([]), json!("123"), json!(word)]).is_ok());
        }
        assert!(parse_sync_gog_saves(&[
            json!(vec![save_location(); 1024]),
            json!("x".repeat(128)),
            word(),
        ])
        .is_ok());
        assert!(parse_sync_gog_saves(&[
            json!([{ "name": "x".repeat(4096), "location": "y".repeat(4096) }]),
            json!("123"),
            word(),
        ])
        .is_ok());
    }

    #[test]
    fn sync_gog_saves_not_ready_before_install_and_reaches_the_op_with_the_renderers_arguments() {
        let args = || {
            vec![
                json!([save_location()]),
                json!("123"),
                json!("--skip-upload"),
            ]
        };
        assert_eq!(
            block_on(sync_gog_saves_over(None, never_host, args())),
            Err("gog_sync_saves:not-ready".to_string())
        );
        // Over an installed context the op answers: no signed-in account here, so its fixed text, and the one native-path line.
        let home = FakeHome::new("gog-native-sync-answer-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            assert_eq!(
                block_on(sync_gog_saves_noting(
                    Some(Arc::clone(&ctx)),
                    host,
                    &noted,
                    args()
                )),
                Ok(json!("Unable to sync saves, no credentials"))
            );
        }
        // The crate logs its own credentials line (no path in it); the native-path line is once per boot, and no log line holds a location.
        let lines = sink.lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.as_str() == SYNC_GOG_SAVES_NOTE)
                .count(),
            1,
            "{lines:?}"
        );
        assert!(
            lines.iter().all(|l| !l.contains("/home/u")),
            "a log line holds a save location: {lines:?}"
        );
    }

    #[test]
    fn available_cyberpunk_mods_takes_no_argument_and_answers_the_crates_list() {
        let secret = "SECRET-cyberpunk-argument-52";
        let home = FakeHome::new("gog-native-cyberpunk-mods-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        for installed in [None, Some(Arc::clone(&ctx))] {
            for args in [
                vec![json!(secret)],
                vec![json!({ "x": secret })],
                vec![json!(1), json!(2)],
            ] {
                let err =
                    block_on(available_cyberpunk_mods_over(installed.clone(), args)).unwrap_err();
                assert!(err.contains("getAvailableCyberpunkMods"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(available_cyberpunk_mods_over(None, vec![])),
            Err("gog_cyberpunk_mods:not-ready".to_string())
        );
        // Over an installed context with no Cyberpunk 2077 installed the crate's list is empty, and the native-path line is logged once.
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            assert_eq!(
                block_on(available_cyberpunk_mods_noting(
                    Some(Arc::clone(&ctx)),
                    &noted,
                    vec![]
                )),
                Ok(json!([]))
            );
        }
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![GET_AVAILABLE_CYBERPUNK_MODS_NOTE.to_string()]
        );
    }

    #[test]
    fn set_cyberpunk_mod_config_is_strict_and_answers_null() {
        let secret = "SECRET-cyberpunk-config-83";
        let config = || json!({ "enabled": true, "modsToLoad": ["a", "b"] });
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![config(), config()],
            vec![json!(secret)],
            vec![json!(null)],
            vec![json!([])],
            vec![json!({ "enabled": true })],
            vec![json!({ "modsToLoad": [] })],
            vec![json!({ "enabled": "yes", "modsToLoad": [] })],
            vec![json!({ "enabled": true, "modsToLoad": secret })],
            vec![json!({ "enabled": true, "modsToLoad": [1] })],
            vec![json!({ "enabled": true, "modsToLoad": ["x".repeat(4097)] })],
            vec![json!({ "enabled": true, "modsToLoad": vec!["m"; 4097] })],
            // An extra member is the invalid-args marker, never a silent drop.
            vec![json!({ "enabled": true, "modsToLoad": [], "extra": secret })],
        ];
        let home = FakeHome::new("gog-native-cyberpunk-config-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        for installed in [None, Some(Arc::clone(&ctx))] {
            for args in &bad {
                let err = block_on(set_cyberpunk_mod_config_over(
                    installed.clone(),
                    args.clone(),
                ))
                .unwrap_err();
                assert!(err.contains("setCyberpunkModConfig"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert!(sink.lines.lock().unwrap().is_empty());
        assert_eq!(
            block_on(set_cyberpunk_mod_config_over(None, vec![config()])),
            Err("gog_set_cyberpunk_mod_config:not-ready".to_string())
        );
        // The bounds pass: 4096 names of 4096 units, none at all.
        assert!(parse_set_cyberpunk_mod_config(&[json!({
            "enabled": false,
            "modsToLoad": vec!["x".repeat(4096); 4096]
        })])
        .is_ok());
        assert!(
            parse_set_cyberpunk_mod_config(&[json!({ "enabled": false, "modsToLoad": [] })])
                .is_ok()
        );
        // Over an installed context with no Cyberpunk 2077 installed the crate leaves everything alone and answers null.
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            assert_eq!(
                block_on(set_cyberpunk_mod_config_noting(
                    Some(Arc::clone(&ctx)),
                    &noted,
                    vec![config()]
                )),
                Ok(Value::Null)
            );
        }
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![SET_CYBERPUNK_MOD_CONFIG_NOTE.to_string()]
        );
    }

    /// The authorization code the sign-in tests send, and the access token the stub gogdl answers. Neither may reach a log line or an answer.
    const LOGIN_CODE: &str = "code-SECRET-4471";
    const LOGIN_TOKEN: &str = "token-SECRET-9035";

    /// What `gogdl auth --code` prints for a completed exchange.
    fn exchange() -> String {
        format!(
            "{{\"access_token\": \"{LOGIN_TOKEN}\", \"expires_in\": 3600, \"refresh_token\": \"refresh-{LOGIN_TOKEN}\", \"user_id\": \"42\"}}\n"
        )
    }

    #[test]
    fn auth_gog_validates_first_and_never_echoes_the_code() {
        let secret = "SECRET-auth-argument-23";
        let home = FakeHome::new("gog-native-auth-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in [
                vec![],
                vec![json!("")],
                vec![json!(5)],
                vec![json!(null)],
                vec![json!({ "code": secret })],
                vec![json!(secret), json!(secret)],
                vec![json!(secret.repeat(1000))],
            ] {
                let err = block_on(auth_gog_over(ctx.clone(), never_host, args)).unwrap_err();
                assert!(err.contains("authGOG"), "{err}");
                assert!(err.contains(IPC_INVALID_ARGS_MARKER), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(auth_gog_over(None, never_host, vec![json!("a-code")])),
            Err("gog_login:not-ready".to_string())
        );
        // 4096 units pass, one more does not; the bound is in UTF-16 units, as zod counts.
        assert!(parse_auth_gog(&[json!("x".repeat(4096))]).is_ok());
        assert!(parse_auth_gog(&[json!("x".repeat(4097))]).is_err());
    }

    #[test]
    fn auth_gog_over_a_stub_login_answers_done_logs_the_native_path_line_once_and_no_line_holds_the_code(
    ) {
        let home = FakeHome::new("gog-native-auth-done-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner(&exchange());
        let ctx = test_ctx(&home, &sink, fake.clone(), http(r#"{"username":"Player"}"#));
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            let answer = block_on(auth_gog_noting(
                Some(Arc::clone(&ctx)),
                host,
                &noted,
                vec![json!(LOGIN_CODE)],
            ))
            .unwrap();
            assert_eq!(answer["status"], "done", "{answer}");
            assert_eq!(answer["data"]["username"], "Player", "{answer}");
            let text = answer.to_string();
            assert!(
                !text.contains(LOGIN_CODE),
                "the answer holds the code: {text}"
            );
            assert!(
                !text.contains(LOGIN_TOKEN),
                "the answer holds the token: {text}"
            );
        }
        let lines = sink.lines.lock().unwrap();
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(LOGIN_CODE) && !line.contains(LOGIN_TOKEN)),
            "a log line holds the code or the token: {lines:?}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.as_str() == AUTH_GOG_NOTE)
                .count(),
            1,
            "once per boot, not once per sign-in: {lines:?}"
        );
    }

    #[test]
    fn auth_gog_answers_error_for_an_exchange_without_a_token_and_logs_no_native_path_line() {
        let home = FakeHome::new("gog-native-auth-error-");
        let sink = Arc::new(RecordingLogSink::default());
        // gogdl accepted the code and printed an object holding no access token.
        let ctx = test_ctx(&home, &sink, runner("{}\n"), http(""));
        let noted = AtomicBool::new(false);
        let answer = block_on(auth_gog_noting(
            Some(Arc::clone(&ctx)),
            host,
            &noted,
            vec![json!(LOGIN_CODE)],
        ))
        .unwrap();
        assert_eq!(answer, json!({ "status": "error" }));
        // A rejected argument is the marker, and neither it nor the failed sign-in logs the native-path line.
        assert!(block_on(auth_gog_noting(
            Some(Arc::clone(&ctx)),
            never_host,
            &noted,
            vec![json!(1)]
        ))
        .is_err());
        let lines = sink.lines.lock().unwrap();
        assert!(!noted.load(Ordering::SeqCst), "the flag stays unset");
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(LOGIN_CODE) && line != AUTH_GOG_NOTE),
            "{lines:?}"
        );
    }

    #[test]
    fn logout_gog_signs_out_answers_nothing_and_logs_the_native_path_line_once() {
        let home = FakeHome::new("gog-native-logout-done-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(
            &home,
            &sink,
            runner(&exchange()),
            http(r#"{"username":"Player"}"#),
        );
        // Signed in through the native sign-in, so the sign-out has an account to clear.
        let signed_in = block_on(auth_gog_noting(
            Some(Arc::clone(&ctx)),
            host,
            &AtomicBool::new(false),
            vec![json!(LOGIN_CODE)],
        ))
        .unwrap();
        assert_eq!(signed_in["status"], "done", "{signed_in}");
        assert!(gamelib_gog::auth::user::is_logged_in(&ctx));
        let noted = AtomicBool::new(false);
        // The send has no reply: `Ok(())`, twice, and the second sign-out of a signed-out account is the same.
        for _ in 0..2 {
            assert_eq!(logout_gog_over(Some(Arc::clone(&ctx)), &noted), Ok(()));
        }
        assert!(
            !gamelib_gog::auth::user::is_logged_in(&ctx),
            "still signed in"
        );
        let lines = sink.lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.as_str() == LOGOUT_GOG_NOTE)
                .count(),
            1,
            "once per boot, not once per sign-out: {lines:?}"
        );
        assert!(lines.iter().any(|line| line == "Logging user out"));
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(LOGIN_CODE) && !line.contains(LOGIN_TOKEN)),
            "a log line holds the code or the token: {lines:?}"
        );
    }

    #[test]
    fn logout_gog_logs_one_fixed_line_for_an_error_answer_and_no_native_path_line() {
        let home = FakeHome::new("gog-native-logout-error-");
        let sink = Arc::new(RecordingLogSink::default());
        // A Mac context with no login window: the cookie wipe cannot start, so the sign-out answers `cookies-remain` after the
        // credential side ran.
        let ctx = test_ctx_on(Platform::Mac, &home, &sink, runner(""), http(""));
        let noted = AtomicBool::new(false);
        assert_eq!(logout_gog_over(Some(Arc::clone(&ctx)), &noted), Ok(()));
        let lines = sink.lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.starts_with("GOG logout: cookies-remain"))
                .collect::<Vec<_>>(),
            vec!["GOG logout: cookies-remain"],
            "{lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line == LOGOUT_GOG_NOTE),
            "{lines:?}"
        );
        assert!(!noted.load(Ordering::SeqCst), "the flag stays unset");
        drop(lines);
        // Before the context is installed the worker is told the fixed not-ready word and nothing is logged.
        sink.lines.lock().unwrap().clear();
        assert_eq!(
            logout_gog_over(None, &noted),
            Err("gog_logout:not-ready".to_string())
        );
        assert!(sink.lines.lock().unwrap().is_empty());
    }

    #[test]
    fn parse_clear_achievement_cache_takes_exactly_one_non_empty_app_name() {
        assert_eq!(
            parse_clear_achievement_cache(&[json!("1207658924")]),
            Ok(SendPayload::GogClearAchievements("1207658924".to_string()))
        );
        for args in [
            vec![],
            vec![json!("")],
            vec![json!("a".repeat(APP_NAME_MAX_UTF16 + 1))],
            vec![json!(1)],
            vec![Value::Null],
            vec![json!("1"), json!("2")],
        ] {
            assert!(parse_clear_achievement_cache(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn clear_achievement_cache_logs_one_fixed_line_for_each_outcome() {
        let home = FakeHome::new("gog-native-clear-achievements-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""), http(""));
        let lines = Mutex::new(Vec::new());
        let log = |level: Level, line: &'static str| lines.lock().unwrap().push((level, line));
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            clear_achievement_cache_over(Some(Arc::clone(&ctx)), &noted, "123", log);
        }
        clear_achievement_cache_over(None, &noted, "123", log);
        assert_eq!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .filter(|line| line.as_str() == CLEAR_ACHIEVEMENT_CACHE_NOTE)
                .count(),
            1,
            "once per boot, not once per clear"
        );
        assert_eq!(
            lines.into_inner().unwrap(),
            vec![
                (Level::Info, "Achievement cache was cleared"),
                (Level::Info, "Achievement cache was cleared"),
                (Level::Warning, "Could not clear the GOG achievement cache"),
            ]
        );
    }

    #[test]
    fn logout_error_line_is_the_word_alone_for_each_answer_the_crate_names() {
        for (answer, line) in [
            ("gog_logout:cookies-remain", "GOG logout: cookies-remain"),
            (
                "gog_logout:credentials-remain",
                "GOG logout: credentials-remain",
            ),
            (
                "gog_logout:store-unavailable",
                "GOG logout: store-unavailable",
            ),
            ("gog_logout:cancelled", "GOG logout: cancelled"),
            // A shutdown or a panic is no word the crate names; whatever text the answer carries stays out of the log.
            ("gog_logout:shutdown", "GOG logout: failed"),
            ("gog_logout:panic", "GOG logout: failed"),
            (
                "a path /Users/x/.config and a cookie value",
                "GOG logout: failed",
            ),
        ] {
            assert_eq!(logout_error_line(answer).1, line, "{answer}");
        }
    }

    #[test]
    fn two_logout_sends_run_in_order_on_the_one_gog_worker() {
        use crate::native_router::{spawn_slice_worker, NativeSendJob, SendPayload, GOG_SLICE};
        use gamelib_core::shutdown::Shutdown;

        let sink = Arc::new(RecordingLogSink::default());
        let first_home = FakeHome::new("gog-native-logout-fifo-1-");
        let second_home = FakeHome::new("gog-native-logout-fifo-2-");
        // The first send ends on the error line (a Mac context with no window), the second cleanly (a Linux one, so the native-path line).
        let contexts = [
            test_ctx_on(Platform::Mac, &first_home, &sink, runner(""), http("")),
            test_ctx_on(Platform::Linux, &second_home, &sink, runner(""), http("")),
        ];
        let noted = Arc::new(AtomicBool::new(false));
        let ran = Arc::new(AtomicUsize::new(0));
        let worker_noted = Arc::clone(&noted);
        let worker_ran = Arc::clone(&ran);
        let queue = spawn_slice_worker(GOG_SLICE, Shutdown::new(), move |job| {
            assert_eq!(job.channel, "logoutGOG");
            let index = worker_ran.fetch_add(1, Ordering::SeqCst);
            logout_gog_over(Some(Arc::clone(&contexts[index])), &worker_noted)
        });
        for _ in 0..2 {
            queue
                .enqueue(NativeSendJob {
                    channel: "logoutGOG",
                    payload: SendPayload::GogLogout,
                })
                .unwrap();
        }
        let start = std::time::Instant::now();
        while ran.load(Ordering::SeqCst) < 2 || !noted.load(Ordering::SeqCst) {
            assert!(start.elapsed().as_secs() < 30, "the worker did not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let lines = sink.lines.lock().unwrap();
        let position = |wanted: &str| lines.iter().position(|line| line == wanted);
        let (failed, noted_at) = (
            position("GOG logout: cookies-remain").expect("the first send's error line"),
            position(LOGOUT_GOG_NOTE).expect("the second send's native-path line"),
        );
        assert!(failed < noted_at, "the sends ran out of order: {lines:?}");
    }

    #[test]
    fn the_production_source_never_formats_an_argument_a_token_or_a_password_into_a_log_line() {
        let source = include_str!("gog_native.rs");
        let production = &source[..source.find("#[cfg(test)]").unwrap()];
        assert!(!production.contains("format!("));
        assert!(!production.contains("shell_log"));
        assert!(!production.contains("println!"));
        // `syncGOGSaves` logs only through the once-per-boot helper: its handler region holds no log call of its own (T-92.1-22 prohibition:
        // no save path, location or gogdl timestamp is logged from it).
        let sync_from = production.find("async fn sync_gog_saves_over").unwrap();
        let sync_to = production.find("pub(crate) fn sync_gog_saves").unwrap();
        let sync_region = &production[sync_from..sync_to];
        assert!(!sync_region.contains("general("));
        assert!(!sync_region.contains("log_sink"));
        assert!(!sync_region.contains("Prefix::"));
        // The token is read from the Rust credentials, only inside the one filter branch.
        assert!(production.contains("if request.hide_owned || request.wishlist_only"));
        assert!(production.contains("credentials::get(&ctx, &host)"));
    }
}
