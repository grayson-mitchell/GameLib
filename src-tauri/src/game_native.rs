//! The game page's renderer channels, answered by the Rust native router (Phase 98, 98-10, 98-11, 98-12): `getGameInfo` for every runner,
//! `setGameMetadataOverride`, (98-11) `getExtraInfo`, `getInstallInfo` and `getLaunchOptions`, and (98-12) `isNative`, `isGameAvailable`,
//! `changeInstallPath` and the `changeGameVersionPinnedStatus` send.
//!
//! The decisions are `gamelib_app::game` (pure, pinned to goldens recorded from the real TypeScript dispatch over the five production
//! library managers); this file is the courier `src/backend/gamedetails/dispatch.ts` was. Each runner's library is read through the
//! [`RunnerReads`] seam: production reads the four runner crates' in-memory libraries and the Steam library owner, and the metadata
//! overrides are attached in process through the `info_overrides_attach` op (the retired `rpc_info_overrides_attach` ran the same body), so a test
//! runs the whole flow over a fake and no app.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is described, and its accept/reject
//! vectors are pinned, in `src/common/types/ipc/nativeChannels.json`.
//!
//! **Rust shutdown contract.** A read that may touch a file runs on the blocking pool holding a `gamelib_core::shutdown::global()`
//! `Registrant` for exactly that long. The Steam enrichment a page view may start runs on its own spawned task, never delaying the
//! answer; the task holds a registrant only while the enrichment is in flight and drops it the moment exit begins (the op itself is
//! tracked by the launch op registry, which the exit reaches). Nothing here spawns a child process.
//!
//! T-98-28: the manifest admits only the five runner words and the handler matches a closed list. T-98-31: a refusal is a fixed
//! category, never the renderer's text; the log lines are the TypeScript's own (an app id, never a path or a credential).

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use gamelib_app::game::{
    change_install_path_op, extra_info_is_skipped, extra_info_op, extra_info_source,
    finish_availability, finish_game_info, info_or_stub, install_info_op,
    is_native as host_is_native, launch_options_op, native_needs_read, pinned_status_op,
    read_install_platform, shape_change_install_path, shape_extra_info, shape_install_info,
    shape_launch_options, shape_pinned_status, stage_availability, stage_game_info,
    steam_enrich_failed_line, steam_needs_enrichment, ExtraRead, ExtraSource, GameLog, HostOs,
    InfoRead, LogLevel, Next, DEFAULT_LAUNCH_NAME, DEFAULT_LAUNCH_NAME_KEY, INSTALL_PLATFORMS,
    RUNNERS,
};
use gamelib_i18n::Catalog;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

/// The longest app name a game channel takes, in UTF-16 code units (the sidecar's zod `nonEmptyString()` default).
const APP_NAME_MAX_UTF16: usize = 4096;

/// How many Steam app ids the once-per-app-id miss warning remembers. A renderer that sends more distinct names than this gets the
/// answer without the warning, so the set cannot grow without bound.
const STEAM_MISS_MEMORY: usize = 10_000;

/// A fixed, category-only answer for a read that cannot start yet (the runner's library is not installed).
const NOT_READY: &str = "game page: not ready";

type ReadFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the `getGameInfo` flow reads and does outside the pure shaping. Production is [`ProdReads`]; a test hands a fake.
pub(crate) trait RunnerReads: Send + Sync {
    /// Epic only: whether the account holds the title.
    fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>>;
    /// The runner's own library entry for the title, `None` for one it lacks.
    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>>;
    /// The Steam metadata cache's entry for the app (the depot signal).
    fn steam_metadata(&self, app_id: &str) -> Option<Value>;
    /// Starts the background metadata enrichment for a Steam app; never blocks and never fails the answer.
    fn start_enrichment(&self, app_id: &str);
    /// Whether this is the first Steam library miss for the app id in this process.
    fn first_steam_miss(&self, app_id: &str) -> bool;
    /// The metadata overrides attached to `info`, in process.
    fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>>;
    /// Writes the lines the flow produced.
    fn log(&self, lines: &[GameLog]);
    /// Epic and GOG: the runner's own extra info for the title (its description, requirements and store link), fetched by the crate.
    fn extra_info(&self, runner: &'static str, app_name: &str)
        -> ReadFuture<Result<Value, String>>;
    /// Epic, GOG and Amazon: the runner's install info for the title on `platform` (Epic ignores `build` and `branch`, Amazon also the
    /// platform), run off the router's worker. A runner with no install info (a sideloaded or Steam title) is never asked.
    fn install_info(&self, request: &InstallRequest) -> ReadFuture<Result<Value, String>>;
    /// Epic and GOG: the runner's own launch options for the title (a list), fetched by the crate. Amazon, a sideloaded and a Steam title
    /// have none and are never asked.
    fn launch_options(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Value, String>>;
    /// The name of the basic launch option, in the user's current language.
    fn default_launch_name(&self) -> ReadFuture<String>;
    /// Notes that a Steam game page opened (the deliberate-trigger label later keyring reads are recorded under). Best effort: a
    /// failure to note it never fails the answer.
    fn note_game_page(&self);
    /// Whether `path` exists on disk (a library entry's install path or a sideloaded game's executable), checked on the blocking pool.
    fn path_exists(&self, path: &str) -> ReadFuture<Result<bool, String>>;
    /// Epic, GOG and Amazon: records `path` as the game's install path through the runner's crate, in process. Never asked for another
    /// runner.
    fn change_install_path(
        &self,
        runner: &'static str,
        app_name: &str,
        path: &str,
    ) -> ReadFuture<Result<Value, String>>;
}

/// One validated `getGameInfo` call: the app name and one of the five runner words.
pub(crate) type GameInfoArgs = (String, &'static str);

/// A refused renderer argument: the zod path and code the sidecar's tuple answered, never the value.
type Rejection = (&'static str, &'static str);

/// Decodes `[appName, runner]`: a non-empty app name of at most 4096 UTF-16 units and one of the five runner words.
pub(crate) fn parse_get_game_info(args: &[Value]) -> Result<GameInfoArgs, Rejection> {
    if args.len() > 2 {
        return Err(("(args)", "too_big"));
    }
    let app_name = app_name_arg(args.first())?;
    let runner = runner_arg(args.get(1))?;
    Ok((app_name, runner))
}

/// The one runner argument (position 1): one of the five runner words.
fn runner_arg(arg: Option<&Value>) -> Result<&'static str, Rejection> {
    match arg {
        Some(Value::String(word)) => RUNNERS
            .iter()
            .find(|runner| **runner == word)
            .copied()
            .ok_or(("1", "invalid_value")),
        _ => Err(("1", "invalid_type")),
    }
}

/// The one app name argument: a string of 1 to 4096 UTF-16 units.
pub(crate) fn app_name_arg(arg: Option<&Value>) -> Result<String, Rejection> {
    let Some(Value::String(name)) = arg else {
        return Err(("0", "invalid_type"));
    };
    let units = name.encode_utf16().count();
    if units == 0 {
        return Err(("0", "too_small"));
    }
    if units > APP_NAME_MAX_UTF16 {
        return Err(("0", "too_big"));
    }
    Ok(name.clone())
}

/// The runner's library entry for the title (`None` for a miss), and whether this is the first Steam miss for the id in this process. A
/// Steam entry whose art or platforms were never captured starts the background metadata enrichment, which never delays the answer.
async fn read_entry(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<(Option<Value>, bool), String> {
    let found = reads.library_entry(runner, app_name).await?;
    if runner == "steam" {
        if let Some(entry) = &found {
            if steam_needs_enrichment(entry, reads.steam_metadata(app_name).as_ref()) {
                reads.start_enrichment(app_name);
            }
        }
    }
    let first_miss = runner == "steam" && found.is_none() && reads.first_steam_miss(app_name);
    Ok((found, first_miss))
}

/// Whether `info` names no title: the miss stub Epic, GOG and Amazon answer for a title their library lacks carries `app_name: ""`.
fn has_no_app_name(info: &Value) -> bool {
    !info
        .get("app_name")
        .and_then(Value::as_str)
        .is_some_and(|name| !name.is_empty())
}

/// The whole `getGameInfo` flow over `reads`: the Epic fast path, the runner's read (with the Steam enrichment and the once-per-id miss
/// warning), the empty check and the override attach.
///
/// A read that came back as the miss stub (a title the account holds whose library entry could not be read, so the one
/// `Could not get game info` line was written) answers `null`, as it does for an Epic title the account lacks, and attaches nothing: the
/// stub's empty `app_name` made the renderer adopt it as the card's info and then call `isGameAvailable` and `getPlaytimeFromRunner` with
/// an empty name (debug/epic-at-boot, the 2026-12-11 empty-app-name todo).
pub(crate) async fn get_game_info_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<Value, String> {
    let has_game = if runner == "legendary" {
        reads.has_game(app_name).await?
    } else {
        true
    };
    let stage = if has_game {
        let (found, first_miss) = read_entry(reads, runner, app_name).await?;
        stage_game_info(true, || info_or_stub(runner, app_name, found, first_miss))
    } else {
        stage_game_info(false, || InfoRead {
            info: json!({}),
            logs: vec![],
        })
    };
    reads.log(&stage.logs);
    match stage.next {
        Next::Null => Ok(Value::Null),
        Next::Attach(info) if has_no_app_name(&info) => Ok(Value::Null),
        Next::Attach(info) => {
            let attached = reads.attach_overrides(info.clone()).await;
            let shaped = finish_game_info(vec![], info, attached);
            reads.log(&shaped.logs);
            Ok(shaped.reply)
        }
    }
}

/// `getGameInfo` (invoke, slice `app-shell`): a game's info for any runner, with its metadata overrides attached, or `null` for a title
/// the library does not hold.
pub(crate) fn get_game_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getGameInfo", &[path], &[code]))?;
        get_game_info_with(&ProdReads, runner, &app_name).await
    })
}

/// One validated `getInstallInfo` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallRequest {
    pub(crate) app_name: String,
    pub(crate) runner: &'static str,
    pub(crate) platform: String,
    pub(crate) build: Option<String>,
    pub(crate) branch: Option<String>,
}

/// The longest build or branch the renderer may send, in UTF-16 code units (the sidecar's zod bound).
const INSTALL_OPTION_MAX_UTF16: usize = 1024;

/// An optional string argument: absent or `null` is none; otherwise a string of at most [`INSTALL_OPTION_MAX_UTF16`] UTF-16 units.
fn optional_option_arg(
    arg: Option<&Value>,
    path: &'static str,
) -> Result<Option<String>, Rejection> {
    match arg {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            if text.encode_utf16().count() > INSTALL_OPTION_MAX_UTF16 {
                Err((path, "too_big"))
            } else {
                Ok(Some(text.clone()))
            }
        }
        Some(_) => Err((path, "invalid_type")),
    }
}

/// Decodes `[appName, runner, installPlatform, build?, branch?]`: a non-empty app name, one of the five runner words, one of the install
/// platform words, and the two optional strings (build first, then branch).
pub(crate) fn parse_get_install_info(args: &[Value]) -> Result<InstallRequest, Rejection> {
    if args.len() > 5 {
        return Err(("(args)", "too_big"));
    }
    let app_name = app_name_arg(args.first())?;
    let runner = runner_arg(args.get(1))?;
    let platform = match args.get(2) {
        Some(Value::String(word)) => INSTALL_PLATFORMS
            .iter()
            .find(|platform| **platform == word)
            .map(|platform| platform.to_string())
            .ok_or(("2", "invalid_value"))?,
        _ => return Err(("2", "invalid_type")),
    };
    let build = optional_option_arg(args.get(3), "3")?;
    let branch = optional_option_arg(args.get(4), "4")?;
    Ok(InstallRequest {
        app_name,
        runner,
        platform,
        build,
        branch,
    })
}

/// The whole `getInstallInfo` flow over `reads`: the runner's read (when it has install info), then the shaping. It never rejects: a
/// failed read answers `null`, or `{ "failure": "certificate" }` for a refused server certificate, with one line in the runner's own
/// log category.
pub(crate) async fn get_install_info_with(
    reads: &dyn RunnerReads,
    request: &InstallRequest,
) -> Value {
    let has_info = install_info_op(
        request.runner,
        &request.app_name,
        &request.platform,
        request.build.as_deref(),
        request.branch.as_deref(),
    )
    .is_some();
    let answer = if has_info {
        Some(reads.install_info(request).await)
    } else {
        None
    };
    let shaped = shape_install_info(request.runner, answer);
    reads.log(&shaped.logs);
    shaped.reply
}

/// `getInstallInfo` (invoke, slice `app-shell`): a runner's install size and manifest for a platform, or `null` when it has none or the
/// read failed; `{ "failure": "certificate" }` when it failed for a refused server certificate.
pub(crate) fn get_install_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let request = parse_get_install_info(&args)
            .map_err(|(path, code)| invalid_args("getInstallInfo", &[path], &[code]))?;
        Ok(get_install_info_with(&ProdReads, &request).await)
    })
}

/// The whole `getLaunchOptions` flow over `reads`: the runner's read (when it has options), then the picker's basic default in front of
/// a non-empty list that has none. A rejection is the crate's own fixed text.
pub(crate) async fn get_launch_options_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<Value, String> {
    let answer = if launch_options_op(runner, app_name).is_some() {
        Some(reads.launch_options(runner, app_name).await)
    } else {
        None
    };
    // The language is read only when there is a list to add the name to.
    let default_name = match &answer {
        Some(Ok(Value::Array(options))) if !options.is_empty() => reads.default_launch_name().await,
        _ => DEFAULT_LAUNCH_NAME.to_string(),
    };
    shape_launch_options(answer, &default_name)
}

/// `getLaunchOptions` (invoke, slice `app-shell`): the launch options the game page offers for a game, a basic Default (named in the
/// user's language) first when there are others and none is the default.
pub(crate) fn get_launch_options(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getLaunchOptions", &[path], &[code]))?;
        get_launch_options_with(&ProdReads, runner, &app_name).await
    })
}

/// The whole `getExtraInfo` flow over `reads`: the Epic fast path, the Steam game-page note, the runner's read and the shaping. A
/// rejection is the crate's own fixed text.
pub(crate) async fn get_extra_info_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<Value, String> {
    let has_game = if runner == "legendary" {
        reads.has_game(app_name).await?
    } else {
        true
    };
    if extra_info_is_skipped(runner, has_game) {
        return Ok(Value::Null);
    }
    if runner == "steam" {
        reads.note_game_page();
    }
    let read = match extra_info_source(runner) {
        ExtraSource::Op => ExtraRead::Op(reads.extra_info(runner, app_name).await),
        ExtraSource::Entry => {
            let (found, first_steam_miss) = read_entry(reads, runner, app_name).await?;
            ExtraRead::Entry {
                found,
                first_steam_miss,
            }
        }
        ExtraSource::Nothing => ExtraRead::Nothing,
    };
    let shaped = shape_extra_info(runner, app_name, read);
    reads.log(&shaped.logs);
    shaped.reply
}

/// `getExtraInfo` (invoke, slice `app-shell`): a game's description, requirements and store link for any runner, or `null` for an Epic
/// title the account does not hold.
pub(crate) fn get_extra_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getExtraInfo", &[path], &[code]))?;
        get_extra_info_with(&ProdReads, runner, &app_name).await
    })
}

// ---------------------------------------------------------------------------------------------
// isNative, isGameAvailable and changeInstallPath (98-12)
// ---------------------------------------------------------------------------------------------

/// The one object argument of these channels: exactly one argument, a plain object.
fn one_object(args: &[Value]) -> Result<&serde_json::Map<String, Value>, Rejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [Value::Object(map)] => Ok(map),
        [_] => Err(("0", "invalid_type")),
        _ => Err(("(args)", "too_big")),
    }
}

/// The object's `appName`: a string of 1 to 4096 UTF-16 units.
fn object_app_name(map: &serde_json::Map<String, Value>) -> Result<String, Rejection> {
    let Some(Value::String(name)) = map.get("appName") else {
        return Err(("0.appName", "invalid_type"));
    };
    match name.encode_utf16().count() {
        0 => Err(("0.appName", "too_small")),
        units if units > APP_NAME_MAX_UTF16 => Err(("0.appName", "too_big")),
        _ => Ok(name.clone()),
    }
}

/// The object's `runner`: one of the five runner words.
fn object_runner(map: &serde_json::Map<String, Value>) -> Result<&'static str, Rejection> {
    match map.get("runner") {
        Some(Value::String(word)) => RUNNERS
            .iter()
            .find(|runner| **runner == word)
            .copied()
            .ok_or(("0.runner", "invalid_value")),
        _ => Err(("0.runner", "invalid_type")),
    }
}

/// Decodes `[{ appName, runner }]`, the sidecar's strict object (`isNative` and `isGameAvailable`): no other key is allowed.
pub(crate) fn parse_game_object(args: &[Value]) -> Result<GameInfoArgs, Rejection> {
    let map = one_object(args)?;
    if map.keys().any(|key| key != "appName" && key != "runner") {
        return Err(("0", "unrecognized_keys"));
    }
    Ok((object_app_name(map)?, object_runner(map)?))
}

/// One validated `changeInstallPath` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathChange {
    pub(crate) app_name: String,
    pub(crate) path: String,
    pub(crate) runner: &'static str,
}

/// The longest new install path the renderer may send, in UTF-16 code units (the sidecar's `absolutePathArg`).
const PATH_MAX_UTF16: usize = 4096;

/// Whether `path` is shaped like an absolute path on any host: a leading `/`, a drive letter and a separator, or a UNC `\\` prefix.
fn looks_absolute(path: &str) -> bool {
    let mut chars = path.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some('/'), _, _) => true,
        (Some('\\'), Some('\\'), _) => true,
        (Some(drive), Some(':'), Some('/' | '\\')) => drive.is_ascii_alphabetic(),
        _ => false,
    }
}

/// Decodes `[{ appName, path, runner }]`, the sidecar's strict object: the path is shape-only (1 to 4096 UTF-16 units, no NUL, absolute);
/// containment stays with the crate that records it.
pub(crate) fn parse_change_install_path(args: &[Value]) -> Result<PathChange, Rejection> {
    let map = one_object(args)?;
    if map
        .keys()
        .any(|key| !["appName", "path", "runner"].contains(&key.as_str()))
    {
        return Err(("0", "unrecognized_keys"));
    }
    let app_name = object_app_name(map)?;
    let path = match map.get("path") {
        Some(Value::String(path)) => path,
        _ => return Err(("0.path", "invalid_type")),
    };
    match path.encode_utf16().count() {
        0 => return Err(("0.path", "too_small")),
        units if units > PATH_MAX_UTF16 => return Err(("0.path", "too_big")),
        _ => {}
    }
    if path.contains('\0') || !looks_absolute(path) {
        return Err(("0.path", "custom"));
    }
    let runner = object_runner(map)?;
    Ok(PathChange {
        app_name,
        path: path.clone(),
        runner,
    })
}

/// The whole `isNative` flow over `reads` on `os`: Steam asks its metadata (`gamelib_steamlaunch::route::is_native`; a title with no entry
/// is native); the other four read the install platform when their rule decides by it (a miss logs the runner's own lines) and answer.
pub(crate) async fn is_native_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
    os: HostOs,
) -> Result<bool, String> {
    if runner == "steam" {
        return Ok(gamelib_steamlaunch::route::is_native(
            os == HostOs::Mac,
            reads.steam_metadata(app_name).as_ref(),
        ));
    }
    let platform = if native_needs_read(runner, os) {
        let found = reads.library_entry(runner, app_name).await?;
        let read = read_install_platform(runner, app_name, found);
        reads.log(&read.logs);
        read.platform
    } else {
        None
    };
    Ok(host_is_native(runner, os, platform.as_deref()))
}

/// `isNative` (invoke, slice `app-shell`): whether a game runs as it is on this host.
pub(crate) fn is_native(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_game_object(&args)
            .map_err(|(path, code)| invalid_args("isNative", &[path], &[code]))?;
        is_native_with(&ProdReads, runner, &app_name, HostOs::current())
            .await
            .map(Value::Bool)
    })
}

/// The whole `isGameAvailable` flow over `reads`: the runner's read (a Steam entry with art or platforms never captured starts the
/// background enrichment; an Amazon or Steam miss writes the runner's lines), then the existence check of the install path (or a sideloaded
/// game's executable) on the blocking pool.
pub(crate) async fn is_game_available_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<bool, String> {
    let (found, first_miss) = read_entry(reads, runner, app_name).await?;
    let stage = stage_availability(runner, app_name, found, first_miss);
    reads.log(&stage.logs);
    match &stage.check {
        gamelib_app::game::Availability::PathExists(path) => reads.path_exists(path).await,
        known => Ok(finish_availability(known, |_| false)),
    }
}

/// `isGameAvailable` (invoke, slice `app-shell`): whether a game is installed and its files are on disk.
pub(crate) fn is_game_available(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_game_object(&args)
            .map_err(|(path, code)| invalid_args("isGameAvailable", &[path], &[code]))?;
        is_game_available_with(&ProdReads, runner, &app_name)
            .await
            .map(Value::Bool)
    })
}

/// The whole `changeInstallPath` flow over `reads`: Epic, GOG and Amazon record the path through their crate, the other runners change nothing
/// and say so. A rejection is the crate's own fixed text.
pub(crate) async fn change_install_path_with(
    reads: &dyn RunnerReads,
    change: &PathChange,
) -> Result<Value, String> {
    let answer = if change_install_path_op(change.runner, &change.app_name, &change.path).is_some()
    {
        Some(
            reads
                .change_install_path(change.runner, &change.app_name, &change.path)
                .await,
        )
    } else {
        None
    };
    let shaped = shape_change_install_path(change.runner, answer);
    reads.log(&shaped.logs);
    shaped.reply
}

/// `changeInstallPath` (invoke, slice `app-shell`): records a game's new install path (Epic, GOG and Amazon only).
pub(crate) fn change_install_path(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let change = parse_change_install_path(&args)
            .map_err(|(path, code)| invalid_args("changeInstallPath", &[path], &[code]))?;
        change_install_path_with(&ProdReads, &change).await
    })
}

// ---------------------------------------------------------------------------------------------
// Production reads
// ---------------------------------------------------------------------------------------------

/// Which app ids have already had their Steam library miss logged.
fn steam_misses() -> &'static Mutex<HashSet<String>> {
    static MISSES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    MISSES.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Records a Steam miss for `app_id` in `set` and says whether it was the first. A full set answers `false` (no warning) and grows no more.
fn note_first_miss(set: &Mutex<HashSet<String>>, app_id: &str) -> bool {
    let mut seen = set.lock().unwrap_or_else(|e| e.into_inner());
    if seen.contains(app_id) || seen.len() >= STEAM_MISS_MEMORY {
        return false;
    }
    seen.insert(app_id.to_string());
    true
}

fn prefix_of(word: &str) -> Prefix {
    match word {
        "Legendary" => Prefix::Legendary,
        "Gog" => Prefix::Gog,
        "Nile" => Prefix::Nile,
        "Steam" => Prefix::Steam,
        "Sideload" => Prefix::Sideload,
        // The TypeScript wrote some lines with no prefix at all.
        "" => Prefix::General,
        _ => Prefix::Backend,
    }
}

fn level_of(level: LogLevel) -> Level {
    match level {
        LogLevel::Info => Level::Info,
        LogLevel::Warning => Level::Warning,
        LogLevel::Error => Level::Error,
    }
}

/// Writes `lines` to `gamelib.log` under the prefixes the TypeScript wrote them under. Best-effort: with no writer yet, nothing is
/// written.
fn write_lines(lines: &[GameLog]) {
    let Some(logger) = gamelib_log::global() else {
        return;
    };
    for line in lines {
        logger.log(prefix_of(line.prefix), level_of(line.level), &line.text);
    }
}

/// Runs `work` on the blocking pool holding a shutdown registrant for exactly as long as it runs.
async fn blocking<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let registrant = gamelib_core::shutdown::global().register(name);
    let answer = tauri::async_runtime::spawn_blocking(work).await;
    drop(registrant);
    answer.map_err(|_| "getGameInfo: the read did not finish".to_string())
}

/// Runs one runner op (`rpc_legendary_op`, `rpc_gog_op` or `rpc_nile_op`: the same body the `rustInvoke` arm runs) on a plain thread, which
/// is what those bodies require (they drive the crate's own sync dispatch and refuse a tokio context). Holds a shutdown registrant for
/// exactly as long as the op runs; the crate keeps its own request timeout.
async fn run_runner_op(
    runner: &'static str,
    op: &'static str,
    args: Vec<Value>,
) -> Result<Value, String> {
    let registrant = gamelib_core::shutdown::global().register("game-runner-op");
    let answer = on_plain_thread(op, move || match runner {
        "legendary" => crate::legendary_dispatch::rpc_legendary_op(op, &args),
        "gog" => crate::gog_dispatch::rpc_gog_op(op, &args),
        "nile" => crate::nile_dispatch::rpc_nile_op(op, &args),
        _ => Err([op, ":not-ready"].concat()),
    })
    .await;
    drop(registrant);
    answer?
}

/// The locales folder the launch option's name is read from, set once at boot by [`install`].
static LOCALES_DIR: OnceLock<PathBuf> = OnceLock::new();

/// The catalog last loaded and the language it was loaded for.
type CatalogCache = Mutex<Option<(String, Arc<Catalog>)>>;

/// Records where the app's locales are (the same folder the notifications render from). Reads nothing and starts nothing; before it
/// has run the launch option's name is its English text.
pub(crate) fn install(app: &tauri::AppHandle) {
    let (app_root, asset_dir) = crate::steampoll_dispatch::app_root_and_asset_dir(app);
    let _ = LOCALES_DIR.set(app_root.join(asset_dir).join("locales"));
}

/// The catalog for `language`, loaded from `dir` and reloaded only when the language has changed since the last call.
fn catalog_for(cache: &CatalogCache, dir: &Path, language: &str) -> Arc<Catalog> {
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cached, catalog)) = cache.as_ref() {
        if cached == language {
            return Arc::clone(catalog);
        }
    }
    let catalog = Arc::new(Catalog::load(dir, language));
    *cache = Some((language.to_string(), Arc::clone(&catalog)));
    catalog
}

/// The basic launch option's name in `language`: the catalog's text, the English text for a language the catalog lacks it in.
fn launch_default_name(cache: &CatalogCache, dir: &Path, language: &str) -> String {
    catalog_for(cache, dir, language).t_unescaped(
        DEFAULT_LAUNCH_NAME_KEY,
        DEFAULT_LAUNCH_NAME,
        &serde_json::Map::new(),
    )
}

/// The real libraries.
pub(crate) struct ProdReads;

impl RunnerReads for ProdReads {
    fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>> {
        let app_name = app_name.to_string();
        Box::pin(async move {
            let ctx = crate::legendary_dispatch::legendary_ctx()
                .cloned()
                .ok_or_else(|| NOT_READY.to_string())?;
            blocking("game-info-has-game", move || {
                ctx.library().all_games.contains(&app_name)
            })
            .await
        })
    }

    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>> {
        let app_name = app_name.to_string();
        Box::pin(async move {
            match runner {
                "legendary" => {
                    let ctx = crate::legendary_dispatch::legendary_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-legendary", move || {
                        // A metadata file the crate could not read is a title with no loaded entry: the TypeScript mirror had none either.
                        gamelib_legendary::library::game_info(&ctx, &app_name, false)
                            .ok()
                            .flatten()
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "gog" => {
                    let ctx = crate::gog_dispatch::gog_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-gog", move || {
                        gamelib_gog::library::overlay::game_info(&ctx, &app_name)
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "nile" => {
                    let ctx = crate::nile_dispatch::nile_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    // The in-memory library only, as the TypeScript mirror read it: the crate's own `get_game_info` reloads from disk on a miss.
                    blocking("game-info-nile", move || {
                        ctx.library()
                            .lock()
                            .library
                            .get(&app_name)
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "sideload" => {
                    let ctx = crate::sideload_dispatch::sideload_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-sideload", move || {
                        let info = gamelib_sideload::library::game_info(&ctx, &app_name);
                        info.as_object()
                            .is_some_and(|map| !map.is_empty())
                            .then_some(info)
                    })
                    .await
                }
                _ => {
                    let owner = gamelib_steamlib::dispatch::facade::current()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    Ok(owner.get(&app_name).map(|entry| entry.to_value()))
                }
            }
        })
    }

    fn steam_metadata(&self, app_id: &str) -> Option<Value> {
        let owner = gamelib_steamlib::dispatch::facade::current()?;
        owner.metadata_entry(app_id).map(|entry| entry.to_value())
    }

    fn start_enrichment(&self, app_id: &str) {
        let app_id = app_id.to_string();
        let shutdown = gamelib_core::shutdown::global();
        let registrant = shutdown.register("game-info-enrich");
        let token = shutdown.token();
        tauri::async_runtime::spawn(async move {
            let started = app_id.clone();
            let work = on_plain_thread("steamlaunch_enrich", move || {
                crate::steamlaunch_dispatch::rpc_steamlaunch_enrich(&[json!({ "appId": started })])
            });
            let outcome = tokio::select! {
                _ = token.cancelled() => None,
                outcome = work => Some(outcome),
            };
            // The registrant is held only while the enrichment is in flight; exit never waits on it.
            drop(registrant);
            if let Some(failure) = match outcome {
                Some(Ok(Err(error))) | Some(Err(error)) => Some(error),
                _ => None,
            } {
                write_lines(&[steam_enrich_failed_line(&app_id, &failure)]);
            }
        });
    }

    fn first_steam_miss(&self, app_id: &str) -> bool {
        note_first_miss(steam_misses(), app_id)
    }

    fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>> {
        Box::pin(async move {
            let args = vec![json!({ "gameInfo": info })];
            // The same shape check the rustInvoke arm made, then the crate (which validates again).
            crate::inprocess_args::InfoOverridesAttachArgs::from_args(&args)?;
            let ctx = crate::info_dispatch::info_ctx().ok_or_else(|| NOT_READY.to_string())?;
            crate::info_dispatch::run_info_op(
                Arc::clone(ctx),
                "info_overrides_attach",
                args,
                "getGameInfo: the override attach did not finish",
            )
            .await
        })
    }

    fn log(&self, lines: &[GameLog]) {
        write_lines(lines);
    }

    fn extra_info(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Value, String>> {
        let call = extra_info_op(runner, app_name);
        Box::pin(async move {
            let (op, args) = call.ok_or_else(|| NOT_READY.to_string())?;
            run_runner_op(runner, op, args).await
        })
    }

    fn install_info(&self, request: &InstallRequest) -> ReadFuture<Result<Value, String>> {
        let runner = request.runner;
        let call = install_info_op(
            runner,
            &request.app_name,
            &request.platform,
            request.build.as_deref(),
            request.branch.as_deref(),
        );
        Box::pin(async move {
            let (op, args) = call.ok_or_else(|| NOT_READY.to_string())?;
            run_runner_op(runner, op, args).await
        })
    }

    fn launch_options(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Value, String>> {
        let call = launch_options_op(runner, app_name);
        Box::pin(async move {
            let (op, args) = call.ok_or_else(|| NOT_READY.to_string())?;
            run_runner_op(runner, op, args).await
        })
    }

    fn default_launch_name(&self) -> ReadFuture<String> {
        Box::pin(async move {
            // Read on each call, so a language changed while GameLib runs applies at once; the catalog is reloaded only when it changes.
            let named = blocking("game-launch-default", || {
                static CACHE: CatalogCache = Mutex::new(None);
                let dir = LOCALES_DIR.get()?;
                let language = gamelib_steampoll::profile::SidecarProfile::current()
                    .and_then(|profile| profile.language())
                    .unwrap_or_else(|| "en".to_string());
                Some(launch_default_name(&CACHE, dir, &language))
            })
            .await;
            named
                .ok()
                .flatten()
                .unwrap_or_else(|| DEFAULT_LAUNCH_NAME.to_string())
        })
    }

    fn note_game_page(&self) {
        // The note only labels later keyring reads; a Steam that is not up yet leaves it unnoted and the page answers all the same.
        let _ = crate::steamsvc_dispatch::rpc_steamsvc_note_auth_trigger(&[
            json!({ "trigger": "game-page" }),
        ]);
    }

    fn path_exists(&self, path: &str) -> ReadFuture<Result<bool, String>> {
        let path = path.to_string();
        Box::pin(async move {
            blocking("game-available-exists", move || Path::new(&path).exists()).await
        })
    }

    fn change_install_path(
        &self,
        runner: &'static str,
        app_name: &str,
        path: &str,
    ) -> ReadFuture<Result<Value, String>> {
        let call = change_install_path_op(runner, app_name, path);
        Box::pin(async move {
            let (op, args) = call.ok_or_else(|| NOT_READY.to_string())?;
            run_runner_op(runner, op, args).await
        })
    }
}

// ---------------------------------------------------------------------------------------------
// setGameMetadataOverride (98-10 task 2)
// ---------------------------------------------------------------------------------------------

/// The longest title the renderer may send, in UTF-16 code units (the sidecar's zod `title` bound).
const TITLE_MAX_UTF16: usize = 4096;

/// The longest cover or square art value (a URL or a data URL), in UTF-16 code units.
const ART_MAX_UTF16: usize = 65_536;

/// One validated `setGameMetadataOverride`: the app name and the override fields the renderer sent (`title`, `art_cover`, `art_square`;
/// an empty string clears that field and an empty set clears the game's overrides).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MetadataOverrideWrite {
    app_name: String,
    data: serde_json::Map<String, Value>,
}

/// A string no longer than `max` UTF-16 units; the empty string is valid (it clears the field).
fn bounded_string(value: &Value, max: usize) -> Result<String, &'static str> {
    let Value::String(text) = value else {
        return Err("invalid_type");
    };
    if text.encode_utf16().count() > max {
        return Err("too_big");
    }
    Ok(text.clone())
}

/// Decodes `[{ appName, title?, art_cover?, art_square? }]`, the sidecar's strict object: a non-empty `appName` of at most 4096 UTF-16
/// units, the three optional strings with their bounds, and no other key.
pub(crate) fn parse_set_game_metadata_override(
    args: &[Value],
) -> Result<crate::native_router::SendPayload, &'static str> {
    let [Value::Object(object)] = args else {
        return Err("bad-args");
    };
    let mut app_name = None;
    let mut data = serde_json::Map::new();
    for (key, value) in object {
        match key.as_str() {
            "appName" => {
                let name = bounded_string(value, APP_NAME_MAX_UTF16)?;
                if name.is_empty() {
                    return Err("too_small");
                }
                app_name = Some(name);
            }
            "title" => {
                data.insert(
                    key.clone(),
                    Value::String(bounded_string(value, TITLE_MAX_UTF16)?),
                );
            }
            "art_cover" | "art_square" => {
                data.insert(
                    key.clone(),
                    Value::String(bounded_string(value, ART_MAX_UTF16)?),
                );
            }
            _ => return Err("unrecognized_keys"),
        }
    }
    let app_name = app_name.ok_or("invalid_type")?;
    Ok(crate::native_router::SendPayload::GameMetadataOverride(
        MetadataOverrideWrite { app_name, data },
    ))
}

/// What the override write reads and does outside the decisions: production is the in-process `gamelib-info` overrides ops.
pub(crate) trait OverrideOps {
    /// `info_overrides_set` over `[{ appName, overrideData }]`: `true` when the store took the write.
    fn set(&self, args: Vec<Value>) -> Result<Value, String>;
    /// `info_overrides_get_all`: the whole override map.
    fn get_all(&self) -> Result<Value, String>;
    /// Writes one `Backend` line.
    fn log(&self, level: LogLevel, text: &str);
}

/// Writes the override, then pushes the full map as `metadataChanged`. A failed write logs one fixed line and pushes nothing (no
/// override changed, so no listener has anything to learn); a map that cannot be read after a good write logs one line and pushes
/// nothing. No line names the app, a title or an art value.
pub(crate) fn set_and_push(
    ops: &dyn OverrideOps,
    emitter: &dyn gamelib_core::emitter::FrontendEmitter,
    write: &MetadataOverrideWrite,
) {
    let args = vec![json!({
        "appName": write.app_name,
        "overrideData": Value::Object(write.data.clone()),
    })];
    match ops.set(args) {
        Ok(Value::Bool(true)) => ops.log(
            LogLevel::Info,
            "setGameMetadataOverride: saved the overrides for a game",
        ),
        _ => {
            ops.log(
                LogLevel::Error,
                "setGameMetadataOverride: the overrides for a game could not be saved",
            );
            return;
        }
    }
    match ops.get_all() {
        Ok(map) => emitter.emit("metadataChanged", vec![map]),
        Err(_) => ops.log(
            LogLevel::Warning,
            "setGameMetadataOverride: the override list could not be read, so no metadataChanged push was sent",
        ),
    }
}

/// The production override ops: the installed `InfoCtx`, called on the slice worker (a plain thread, so the crate's sync facade is legal).
struct ProdOverrideOps;

impl OverrideOps for ProdOverrideOps {
    fn set(&self, args: Vec<Value>) -> Result<Value, String> {
        crate::info_dispatch::rpc_info_overrides_set(&args)
    }

    fn get_all(&self) -> Result<Value, String> {
        crate::info_dispatch::rpc_info_overrides_get_all(&[])
    }

    fn log(&self, level: LogLevel, text: &str) {
        if let Some(logger) = gamelib_log::global() {
            logger.log(Prefix::Backend, level_of(level), text);
        }
    }
}

/// Runs one validated `setGameMetadataOverride` on the `app-shell` slice worker, holding a shutdown registrant while the write runs.
pub(crate) fn run_set_game_metadata_override(
    ctx: &NativeCtx,
    write: &MetadataOverrideWrite,
) -> Result<(), String> {
    let _held = gamelib_core::shutdown::global().register("game-overrides-set");
    set_and_push(&ProdOverrideOps, ctx.emitter.as_ref(), write);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// changeGameVersionPinnedStatus (98-12)
// ---------------------------------------------------------------------------------------------

/// One validated `changeGameVersionPinnedStatus`: the app name, one of the five runner words and the flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinnedWrite {
    app_name: String,
    runner: &'static str,
    status: bool,
}

/// Decodes `[appName, runner, status]`: a non-empty app name of at most 4096 UTF-16 units, one of the five runner words and a boolean.
pub(crate) fn parse_change_pinned_status(
    args: &[Value],
) -> Result<crate::native_router::SendPayload, &'static str> {
    if args.len() != 3 {
        return Err("bad-args");
    }
    let (app_name, runner) = parse_get_game_info(&args[..2]).map_err(|(_, code)| code)?;
    let Value::Bool(status) = args[2] else {
        return Err("invalid_type");
    };
    Ok(crate::native_router::SendPayload::GamePinned(PinnedWrite {
        app_name,
        runner,
        status,
    }))
}

/// What the pin write does outside the decisions: production is the in-process GOG and Amazon ops.
pub(crate) trait PinOps {
    /// Runs the runner's op on the slice worker (a plain thread, so the crates' sync dispatch is legal).
    fn run(
        &self,
        runner: &'static str,
        op: &'static str,
        args: Vec<Value>,
    ) -> Result<Value, String>;
    /// Writes the lines the flow produced.
    fn log(&self, lines: &[GameLog]);
}

/// Sets the version-pinned flag: GOG and Amazon through their crate, Epic and sideload say they have no pinning, Steam does nothing. A
/// failure is one warning and never an error (a send has nobody to tell).
pub(crate) fn set_pinned_status(ops: &dyn PinOps, write: &PinnedWrite) {
    let answer = pinned_status_op(write.runner, &write.app_name, write.status)
        .map(|(op, args)| ops.run(write.runner, op, args));
    ops.log(&shape_pinned_status(write.runner, &write.app_name, answer));
}

struct ProdPinOps;

impl PinOps for ProdPinOps {
    fn run(
        &self,
        runner: &'static str,
        op: &'static str,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        match runner {
            "gog" => crate::gog_dispatch::rpc_gog_op(op, &args),
            "nile" => crate::nile_dispatch::rpc_nile_op(op, &args),
            _ => Err([op, ":not-ready"].concat()),
        }
    }

    fn log(&self, lines: &[GameLog]) {
        write_lines(lines);
    }
}

/// Runs one validated `changeGameVersionPinnedStatus` on the `app-shell` slice worker, holding a shutdown registrant while the op runs.
pub(crate) fn run_change_pinned_status(write: &PinnedWrite) -> Result<(), String> {
    let _held = gamelib_core::shutdown::global().register("game-pinned-status");
    set_pinned_status(&ProdPinOps, write);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_app::game::miss_stub;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A scripted set of reads that records what the flow asked of it.
    struct FakeReads {
        account: Vec<&'static str>,
        entries: Vec<(&'static str, Value)>,
        metadata: Option<Value>,
        attach: Result<Value, String>,
        entry_reads: AtomicUsize,
        enrichments: Mutex<Vec<String>>,
        attached: Mutex<Vec<Value>>,
        logged: Mutex<Vec<GameLog>>,
        misses: Mutex<HashSet<String>>,
        extra: Result<Value, String>,
        extra_calls: Mutex<Vec<(&'static str, String)>>,
        notes: AtomicUsize,
        install: Result<Value, String>,
        install_calls: Mutex<Vec<InstallRequest>>,
        launch: Result<Value, String>,
        launch_calls: Mutex<Vec<(&'static str, String)>>,
        launch_name: String,
        name_reads: AtomicUsize,
        existing: Vec<String>,
        path_checks: Mutex<Vec<String>>,
        change: Result<Value, String>,
        change_calls: Mutex<Vec<(&'static str, String, String)>>,
    }

    impl FakeReads {
        fn new() -> FakeReads {
            FakeReads {
                account: Vec::new(),
                entries: Vec::new(),
                metadata: None,
                attach: Ok(json!({ "title": "attached" })),
                entry_reads: AtomicUsize::new(0),
                enrichments: Mutex::new(Vec::new()),
                attached: Mutex::new(Vec::new()),
                logged: Mutex::new(Vec::new()),
                misses: Mutex::new(HashSet::new()),
                extra: Ok(json!({ "reqs": [] })),
                extra_calls: Mutex::new(Vec::new()),
                notes: AtomicUsize::new(0),
                install: Ok(json!({ "manifest": { "download_size": 1 } })),
                install_calls: Mutex::new(Vec::new()),
                launch: Ok(json!([])),
                launch_calls: Mutex::new(Vec::new()),
                launch_name: "Standard".to_string(),
                name_reads: AtomicUsize::new(0),
                existing: Vec::new(),
                path_checks: Mutex::new(Vec::new()),
                change: Ok(Value::Null),
                change_calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl RunnerReads for FakeReads {
        fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>> {
            let held = self.account.contains(&app_name);
            Box::pin(async move { Ok(held) })
        }

        fn library_entry(
            &self,
            _runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Option<Value>, String>> {
            self.entry_reads.fetch_add(1, Ordering::SeqCst);
            let found = self
                .entries
                .iter()
                .find(|(name, _)| *name == app_name)
                .map(|(_, entry)| entry.clone());
            Box::pin(async move { Ok(found) })
        }

        fn steam_metadata(&self, _app_id: &str) -> Option<Value> {
            self.metadata.clone()
        }

        fn start_enrichment(&self, app_id: &str) {
            self.enrichments.lock().unwrap().push(app_id.to_string());
        }

        fn first_steam_miss(&self, app_id: &str) -> bool {
            note_first_miss(&self.misses, app_id)
        }

        fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>> {
            self.attached.lock().unwrap().push(info);
            let answer = self.attach.clone();
            Box::pin(async move { answer })
        }

        fn log(&self, lines: &[GameLog]) {
            self.logged.lock().unwrap().extend_from_slice(lines);
        }

        fn extra_info(
            &self,
            runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Value, String>> {
            self.extra_calls
                .lock()
                .unwrap()
                .push((runner, app_name.to_string()));
            let answer = self.extra.clone();
            Box::pin(async move { answer })
        }

        fn launch_options(
            &self,
            runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Value, String>> {
            self.launch_calls
                .lock()
                .unwrap()
                .push((runner, app_name.to_string()));
            let answer = self.launch.clone();
            Box::pin(async move { answer })
        }

        fn default_launch_name(&self) -> ReadFuture<String> {
            self.name_reads.fetch_add(1, Ordering::SeqCst);
            let name = self.launch_name.clone();
            Box::pin(async move { name })
        }

        fn install_info(&self, request: &InstallRequest) -> ReadFuture<Result<Value, String>> {
            self.install_calls.lock().unwrap().push(request.clone());
            let answer = self.install.clone();
            Box::pin(async move { answer })
        }

        fn note_game_page(&self) {
            self.notes.fetch_add(1, Ordering::SeqCst);
        }

        fn path_exists(&self, path: &str) -> ReadFuture<Result<bool, String>> {
            self.path_checks.lock().unwrap().push(path.to_string());
            let found = self.existing.iter().any(|existing| existing == path);
            Box::pin(async move { Ok(found) })
        }

        fn change_install_path(
            &self,
            runner: &'static str,
            app_name: &str,
            path: &str,
        ) -> ReadFuture<Result<Value, String>> {
            self.change_calls.lock().unwrap().push((
                runner,
                app_name.to_string(),
                path.to_string(),
            ));
            let answer = self.change.clone();
            Box::pin(async move { answer })
        }
    }

    fn run(reads: &FakeReads, runner: &'static str, app: &str) -> Result<Value, String> {
        tauri::async_runtime::block_on(get_game_info_with(reads, runner, app))
    }

    #[test]
    fn an_epic_title_the_account_lacks_answers_null_and_reads_no_entry() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "legendary", "Missing"), Ok(Value::Null));
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
        assert!(reads.attached.lock().unwrap().is_empty());
    }

    #[test]
    fn a_held_epic_title_is_read_and_answers_its_attached_info() {
        let mut reads = FakeReads::new();
        reads.account = vec!["Held"];
        reads.entries = vec![("Held", json!({ "app_name": "Held", "title": "t" }))];
        assert_eq!(
            run(&reads, "legendary", "Held"),
            Ok(json!({ "title": "attached" }))
        );
        assert_eq!(
            reads.attached.lock().unwrap().as_slice(),
            [json!({ "app_name": "Held", "title": "t" })]
        );
    }

    /// The miss stub's empty `app_name` is what the renderer used to adopt as a card's info and then send to `isGameAvailable` and
    /// `getPlaytimeFromRunner` (debug/epic-at-boot): the stub is never a reply and is never attached.
    #[test]
    fn a_title_held_but_not_loaded_answers_null_attaches_nothing_and_logs_one_error() {
        for (runner, held) in [
            ("legendary", "Held"),
            ("gog", "1"),
            ("nile", "amzn1.adg.product.X"),
        ] {
            let mut reads = FakeReads::new();
            reads.account = vec![held];
            assert_eq!(run(&reads, runner, held), Ok(Value::Null), "{runner}");
            assert!(reads.attached.lock().unwrap().is_empty(), "{runner}");
            let logged = reads.logged.lock().unwrap();
            let errors: Vec<_> = logged
                .iter()
                .filter(|line| line.level == LogLevel::Error)
                .collect();
            assert!(
                errors.iter().any(|line| line
                    .text
                    .starts_with(&format!("Could not get game info for {held}"))),
                "{runner}: the miss line is still written: {logged:?}"
            );
        }
    }

    #[test]
    fn the_miss_stub_has_no_app_name_and_a_real_entry_has_one() {
        assert!(has_no_app_name(&miss_stub("legendary")));
        assert!(has_no_app_name(&json!({ "title": "t" })));
        assert!(!has_no_app_name(&json!({ "app_name": "Held" })));
    }

    #[test]
    fn a_failed_attach_answers_the_bare_info_with_one_warning() {
        let mut reads = FakeReads::new();
        reads.entries = vec![("1", json!({ "app_name": "1", "title": "t" }))];
        reads.attach = Err("info_overrides_attach:failed".to_string());
        assert_eq!(
            run(&reads, "gog", "1"),
            Ok(json!({ "app_name": "1", "title": "t" }))
        );
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].level, LogLevel::Warning);
        assert!(logged[0].text.starts_with("attachOverrides failed"));
    }

    #[test]
    fn an_empty_sideload_entry_answers_null_without_attaching() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "sideload", "Missing"), Ok(Value::Null));
        assert!(reads.attached.lock().unwrap().is_empty());
        assert!(reads.logged.lock().unwrap().is_empty());
    }

    #[test]
    fn a_steam_entry_without_art_answers_at_once_and_starts_one_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![("220", json!({ "app_name": "220", "art_cover": "" }))];
        assert_eq!(
            run(&reads, "steam", "220"),
            Ok(json!({ "title": "attached" }))
        );
        assert_eq!(reads.enrichments.lock().unwrap().as_slice(), ["220"]);
    }

    #[test]
    fn a_complete_steam_entry_starts_no_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![(
            "220",
            json!({ "app_name": "220", "art_cover": "https://x.invalid/c.png" }),
        )];
        reads.metadata = Some(json!({ "platformsCaptured": true, "is_windows_native": true }));
        run(&reads, "steam", "220").unwrap();
        assert!(reads.enrichments.lock().unwrap().is_empty());
    }

    #[test]
    fn a_delisted_steam_entry_starts_no_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![(
            "220",
            json!({ "app_name": "220", "art_cover": "", "is_delisted": true }),
        )];
        run(&reads, "steam", "220").unwrap();
        assert!(reads.enrichments.lock().unwrap().is_empty());
    }

    #[test]
    fn a_second_steam_miss_for_one_app_id_logs_no_second_warning() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "steam", "220"), Ok(Value::Null));
        assert_eq!(run(&reads, "steam", "220"), Ok(Value::Null));
        assert_eq!(run(&reads, "steam", "221"), Ok(Value::Null));
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 2, "one warning per app id, not per call");
        assert!(logged.iter().all(|line| line.prefix == "Steam"));
    }

    #[test]
    fn the_miss_memory_is_bounded() {
        let set = Mutex::new(HashSet::new());
        for n in 0..STEAM_MISS_MEMORY {
            assert!(note_first_miss(&set, &n.to_string()));
        }
        assert!(!note_first_miss(&set, "one-more"));
        assert_eq!(set.lock().unwrap().len(), STEAM_MISS_MEMORY);
    }

    fn extra(reads: &FakeReads, runner: &'static str, app: &str) -> Result<Value, String> {
        tauri::async_runtime::block_on(get_extra_info_with(reads, runner, app))
    }

    #[test]
    fn an_epic_title_the_account_lacks_answers_null_with_no_read() {
        let reads = FakeReads::new();
        assert_eq!(extra(&reads, "legendary", "Missing"), Ok(Value::Null));
        assert!(reads.extra_calls.lock().unwrap().is_empty());
        assert_eq!(reads.notes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn epic_and_gog_pass_their_crates_answer_or_rejection_through() {
        let mut reads = FakeReads::new();
        reads.account = vec!["Held"];
        reads.extra = Ok(json!({ "reqs": [{ "title": "Minimum" }] }));
        assert_eq!(
            extra(&reads, "legendary", "Held"),
            Ok(json!({ "reqs": [{ "title": "Minimum" }] }))
        );
        assert_eq!(
            extra(&reads, "gog", "1"),
            Ok(json!({ "reqs": [{ "title": "Minimum" }] }))
        );
        reads.extra = Err("gog_extra_info:timeout".to_string());
        assert_eq!(
            extra(&reads, "gog", "1"),
            Err("gog_extra_info:timeout".to_string())
        );
        assert_eq!(
            reads.extra_calls.lock().unwrap().as_slice(),
            [
                ("legendary", "Held".to_string()),
                ("gog", "1".to_string()),
                ("gog", "1".to_string())
            ]
        );
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_steam_game_page_notes_the_trigger_once_per_call_before_reading() {
        let mut reads = FakeReads::new();
        reads.entries = vec![(
            "220",
            json!({ "app_name": "220", "art_cover": "https://x.invalid/c.png", "extra": { "reqs": [] } }),
        )];
        reads.metadata = Some(json!({ "platformsCaptured": true, "is_windows_native": true }));
        assert_eq!(extra(&reads, "steam", "220"), Ok(json!({ "reqs": [] })));
        assert_eq!(reads.notes.load(Ordering::SeqCst), 1);
        extra(&reads, "steam", "220").unwrap();
        assert_eq!(reads.notes.load(Ordering::SeqCst), 2);
        assert!(reads.enrichments.lock().unwrap().is_empty());
        // The other runners never note it.
        extra(&reads, "gog", "1").unwrap();
        extra(&reads, "nile", "a").unwrap();
        extra(&reads, "sideload", "s").unwrap();
        assert_eq!(reads.notes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_steam_extra_info_read_with_no_art_starts_one_enrichment_and_a_miss_logs_once() {
        let mut reads = FakeReads::new();
        reads.entries = vec![("220", json!({ "app_name": "220", "art_cover": "" }))];
        extra(&reads, "steam", "220").unwrap();
        assert_eq!(reads.enrichments.lock().unwrap().as_slice(), ["220"]);
        extra(&reads, "steam", "221").unwrap();
        extra(&reads, "steam", "221").unwrap();
        assert_eq!(reads.logged.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_sideloaded_title_answers_the_canned_info_with_one_warning_and_reads_nothing() {
        let reads = FakeReads::new();
        let reply = extra(&reads, "sideload", "S").unwrap();
        assert_eq!(reply["storeUrl"], "");
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
        assert_eq!(reads.logged.lock().unwrap().len(), 1);
    }

    fn install(reads: &FakeReads, args: &[Value]) -> Value {
        let request = parse_get_install_info(args).expect("valid arguments");
        tauri::async_runtime::block_on(get_install_info_with(reads, &request))
    }

    #[test]
    fn install_info_is_read_for_epic_gog_and_amazon_and_passes_through() {
        let reads = FakeReads::new();
        for runner in ["legendary", "gog", "nile"] {
            assert_eq!(
                install(&reads, &[json!("a"), json!(runner), json!("Windows")]),
                json!({ "manifest": { "download_size": 1 } })
            );
        }
        assert_eq!(reads.install_calls.lock().unwrap().len(), 3);
        assert!(reads.logged.lock().unwrap().is_empty());
    }

    #[test]
    fn a_sideloaded_or_steam_title_is_never_asked_for_install_info() {
        let reads = FakeReads::new();
        assert_eq!(
            install(&reads, &[json!("a"), json!("steam"), json!("Windows")]),
            Value::Null
        );
        assert!(reads.logged.lock().unwrap().is_empty());
        assert_eq!(
            install(&reads, &[json!("a"), json!("sideload"), json!("Windows")]),
            Value::Null
        );
        assert_eq!(reads.logged.lock().unwrap().len(), 1);
        assert!(reads.install_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_failed_install_info_read_answers_null_and_logs_one_line_under_the_runners_category() {
        let mut reads = FakeReads::new();
        reads.install = Err("nile_install_info:not-run".to_string());
        assert_eq!(
            install(&reads, &[json!("a"), json!("nile"), json!("Windows")]),
            Value::Null
        );
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].prefix, "Nile");
        assert_eq!(logged[0].level, LogLevel::Error);
        assert!(!logged[0].text.contains('"'));
    }

    #[test]
    fn a_rejected_certificate_passes_through_as_the_typed_reply_with_one_line() {
        let mut reads = FakeReads::new();
        reads.install = Err("nile_install_info:certificate-rejected".to_string());
        assert_eq!(
            install(&reads, &[json!("a"), json!("nile"), json!("Windows")]),
            json!({ "failure": "certificate" })
        );
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].prefix, "Nile");
        assert_eq!(logged[0].level, LogLevel::Error);
    }

    #[test]
    fn the_install_validator_takes_the_five_positional_arguments() {
        let ok = parse_get_install_info(&[
            json!("a"),
            json!("gog"),
            json!("Windows"),
            json!("build-1"),
            json!("branch-1"),
        ])
        .unwrap();
        assert_eq!(ok.build.as_deref(), Some("build-1"));
        assert_eq!(ok.branch.as_deref(), Some("branch-1"));
        let nulls = parse_get_install_info(&[
            json!("a"),
            json!("gog"),
            json!("linux"),
            Value::Null,
            Value::Null,
        ])
        .unwrap();
        assert_eq!((nulls.build, nulls.branch), (None, None));
        for platform in INSTALL_PLATFORMS {
            assert!(parse_get_install_info(&[json!("a"), json!("gog"), json!(platform)]).is_ok());
        }
        let err = |args: &[Value]| parse_get_install_info(args).unwrap_err();
        assert_eq!(err(&[]), ("0", "invalid_type"));
        assert_eq!(err(&[json!("")]), ("0", "too_small"));
        assert_eq!(err(&[json!("a")]), ("1", "invalid_type"));
        assert_eq!(err(&[json!("a"), json!("epic")]), ("1", "invalid_value"));
        assert_eq!(err(&[json!("a"), json!("gog")]), ("2", "invalid_type"));
        assert_eq!(
            err(&[json!("a"), json!("gog"), json!("Solaris")]),
            ("2", "invalid_value")
        );
        assert_eq!(
            err(&[json!(""), json!("gog"), json!("Windows")]),
            ("0", "too_small")
        );
        assert_eq!(
            err(&[json!("a"), json!("gog"), json!("Windows"), json!(1)]),
            ("3", "invalid_type")
        );
        assert_eq!(
            err(&[
                json!("a"),
                json!("gog"),
                json!("Windows"),
                Value::Null,
                json!(true)
            ]),
            ("4", "invalid_type")
        );
        assert!(parse_get_install_info(&[
            json!("a"),
            json!("gog"),
            json!("Windows"),
            json!("x".repeat(1024)),
        ])
        .is_ok());
        assert_eq!(
            err(&[
                json!("a"),
                json!("gog"),
                json!("Windows"),
                json!("x".repeat(1025))
            ]),
            ("3", "too_big")
        );
        assert_eq!(
            err(&[
                json!("a"),
                json!("gog"),
                json!("Windows"),
                Value::Null,
                Value::Null,
                json!(1)
            ]),
            ("(args)", "too_big")
        );
    }

    fn launch(reads: &FakeReads, runner: &'static str) -> Result<Value, String> {
        tauri::async_runtime::block_on(get_launch_options_with(reads, runner, "app"))
    }

    #[test]
    fn a_non_empty_list_without_a_default_gets_the_translated_default_in_front() {
        let mut reads = FakeReads::new();
        reads.launch = Ok(json!([{ "name": "Safe mode", "parameters": "-safe" }]));
        for runner in ["legendary", "gog"] {
            assert_eq!(
                launch(&reads, runner),
                Ok(json!([
                    { "name": "Standard", "parameters": "", "type": "basic" },
                    { "name": "Safe mode", "parameters": "-safe" }
                ])),
                "{runner}"
            );
        }
        assert_eq!(reads.launch_calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn an_empty_list_reads_no_language_and_one_with_a_default_is_left_alone() {
        let mut reads = FakeReads::new();
        assert_eq!(launch(&reads, "gog"), Ok(json!([])));
        reads.launch = Ok(json!([{ "name": "Default", "parameters": "", "type": "basic" }]));
        assert_eq!(
            launch(&reads, "legendary"),
            Ok(json!([{ "name": "Default", "parameters": "", "type": "basic" }]))
        );
        // The language is read once a non-empty list is in hand (so for the list that already has a default), never for the empty one.
        assert_eq!(reads.name_reads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn amazon_sideload_and_steam_answer_an_empty_list_without_asking_the_crate() {
        let reads = FakeReads::new();
        for runner in ["nile", "sideload", "steam"] {
            assert_eq!(launch(&reads, runner), Ok(json!([])), "{runner}");
        }
        assert!(reads.launch_calls.lock().unwrap().is_empty());
        assert_eq!(reads.name_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_launch_options_rejection_is_the_crates_text() {
        let mut reads = FakeReads::new();
        reads.launch = Err("gog_launch_options:timeout".to_string());
        assert_eq!(
            launch(&reads, "gog"),
            Err("gog_launch_options:timeout".to_string())
        );
        reads.launch = Ok(json!({ "not": "a list" }));
        assert!(launch(&reads, "gog").is_err());
    }

    #[test]
    fn the_launch_default_follows_the_language_and_reloads_only_when_it_changes() {
        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/locales");
        let cache: CatalogCache = Mutex::new(None);
        assert_eq!(launch_default_name(&cache, &locales, "en"), "Default");
        let german = launch_default_name(&cache, &locales, "de");
        assert_eq!(german, "Standard");
        let first = catalog_for(&cache, &locales, "de");
        let second = catalog_for(&cache, &locales, "de");
        assert!(
            Arc::ptr_eq(&first, &second),
            "the same language reloads nothing"
        );
        assert_eq!(launch_default_name(&cache, &locales, "en"), "Default");
        // A language the catalog lacks the key in, and one that is not shipped, answer English.
        assert_eq!(launch_default_name(&cache, &locales, "xx"), "Default");
        // With no catalog on disk the inline English text answers.
        assert_eq!(
            launch_default_name(&cache, Path::new("/nonexistent"), "de"),
            "Default"
        );
    }

    #[test]
    fn the_validator_takes_a_name_and_one_of_the_five_runner_words() {
        for runner in RUNNERS {
            assert_eq!(
                parse_get_game_info(&[json!("abc"), json!(runner)]),
                Ok(("abc".to_string(), runner))
            );
        }
        assert_eq!(parse_get_game_info(&[]), Err(("0", "invalid_type")));
        assert_eq!(
            parse_get_game_info(&[json!("abc")]),
            Err(("1", "invalid_type"))
        );
        assert_eq!(
            parse_get_game_info(&[json!(""), json!("gog")]),
            Err(("0", "too_small"))
        );
        assert_eq!(
            parse_get_game_info(&[json!(1), json!("gog")]),
            Err(("0", "invalid_type"))
        );
        assert_eq!(
            parse_get_game_info(&[json!("abc"), json!("epic")]),
            Err(("1", "invalid_value"))
        );
        assert_eq!(
            parse_get_game_info(&[json!("abc"), json!("gog"), json!("x")]),
            Err(("(args)", "too_big"))
        );
        assert!(parse_get_game_info(&[json!("x".repeat(4096)), json!("gog")]).is_ok());
        assert_eq!(
            parse_get_game_info(&[json!("x".repeat(4097)), json!("gog")]),
            Err(("0", "too_big"))
        );
    }

    #[test]
    fn the_enrichment_failure_line_names_the_app_id_and_the_fixed_text() {
        let line = steam_enrich_failed_line("220", "steamlaunch_enrich:failed");
        assert_eq!(line.prefix, "Steam");
        assert!(line.text.contains("appId 220"));
    }

    /// A scripted override store that records the write, the log lines and what the push carried.
    struct FakeOverrides {
        set: Result<Value, String>,
        all: Result<Value, String>,
        sets: Mutex<Vec<Vec<Value>>>,
        lines: Mutex<Vec<(LogLevel, String)>>,
    }

    impl FakeOverrides {
        fn new(set: Result<Value, String>, all: Result<Value, String>) -> FakeOverrides {
            FakeOverrides {
                set,
                all,
                sets: Mutex::new(Vec::new()),
                lines: Mutex::new(Vec::new()),
            }
        }
    }

    impl OverrideOps for FakeOverrides {
        fn set(&self, args: Vec<Value>) -> Result<Value, String> {
            self.sets.lock().unwrap().push(args);
            self.set.clone()
        }

        fn get_all(&self) -> Result<Value, String> {
            self.all.clone()
        }

        fn log(&self, level: LogLevel, text: &str) {
            self.lines.lock().unwrap().push((level, text.to_string()));
        }
    }

    /// An emitter that keeps every push.
    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, Vec<Value>)>>);

    impl gamelib_core::emitter::FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    fn write_of(args: Value) -> MetadataOverrideWrite {
        match parse_set_game_metadata_override(&[args]) {
            Ok(crate::native_router::SendPayload::GameMetadataOverride(write)) => write,
            other => panic!("not a valid override: {other:?}"),
        }
    }

    #[test]
    fn a_valid_override_is_written_logged_once_and_pushed_once_with_the_whole_map() {
        let map = json!({ "220": { "title": "Half-Life 2" } });
        let ops = FakeOverrides::new(Ok(Value::Bool(true)), Ok(map.clone()));
        let pushes = Pushes::default();
        set_and_push(
            &ops,
            &pushes,
            &write_of(json!({ "appName": "220", "title": "Half-Life 2" })),
        );
        assert_eq!(
            ops.sets.lock().unwrap().as_slice(),
            [vec![
                json!({ "appName": "220", "overrideData": { "title": "Half-Life 2" } })
            ]]
        );
        let lines = ops.lines.lock().unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, LogLevel::Info);
        assert!(!lines[0].1.contains("220") && !lines[0].1.contains("Half-Life"));
        assert_eq!(
            pushes.0.lock().unwrap().as_slice(),
            [("metadataChanged".to_string(), vec![map])]
        );
    }

    #[test]
    fn a_failed_write_logs_one_error_and_pushes_nothing() {
        for set in [
            Ok(Value::Bool(false)),
            Err("info_overrides_set:failed".to_string()),
        ] {
            let ops = FakeOverrides::new(set, Ok(json!({})));
            let pushes = Pushes::default();
            set_and_push(&ops, &pushes, &write_of(json!({ "appName": "220" })));
            let lines = ops.lines.lock().unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].0, LogLevel::Error);
            assert!(pushes.0.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn a_map_that_cannot_be_read_after_a_good_write_pushes_nothing() {
        let ops = FakeOverrides::new(Ok(Value::Bool(true)), Err("x".to_string()));
        let pushes = Pushes::default();
        set_and_push(&ops, &pushes, &write_of(json!({ "appName": "220" })));
        assert_eq!(ops.lines.lock().unwrap().len(), 2);
        assert!(pushes.0.lock().unwrap().is_empty());
    }

    #[test]
    fn the_override_validator_is_the_strict_object_the_sidecar_checked() {
        let ok = |v: Value| parse_set_game_metadata_override(&[v]).is_ok();
        let err = |v: Value| parse_set_game_metadata_override(&[v]).unwrap_err();
        assert!(ok(json!({ "appName": "a" })));
        assert!(ok(
            json!({ "appName": "a", "title": "", "art_cover": "", "art_square": "" })
        ));
        assert!(ok(
            json!({ "appName": "a", "title": "T", "art_cover": "https://x/y.png" })
        ));
        assert!(ok(json!({ "appName": "a", "title": "x".repeat(4096) })));
        assert!(ok(
            json!({ "appName": "a", "art_cover": "x".repeat(65_536) })
        ));
        assert_eq!(err(json!({ "title": "T" })), "invalid_type");
        assert_eq!(err(json!({ "appName": "", "title": "T" })), "too_small");
        assert_eq!(err(json!({ "appName": "x".repeat(4097) })), "too_big");
        assert_eq!(err(json!({ "appName": "a", "title": 5 })), "invalid_type");
        assert_eq!(
            err(json!({ "appName": "a", "title": null })),
            "invalid_type"
        );
        assert_eq!(
            err(json!({ "appName": "a", "title": "x".repeat(4097) })),
            "too_big"
        );
        assert_eq!(
            err(json!({ "appName": "a", "art_square": "x".repeat(65_537) })),
            "too_big"
        );
        assert_eq!(
            err(json!({ "appName": "a", "extra": 1 })),
            "unrecognized_keys"
        );
        assert_eq!(err(json!("a")), "bad-args");
        assert_eq!(err(json!([{ "appName": "a" }])), "bad-args");
        assert!(parse_set_game_metadata_override(&[]).is_err());
        assert!(parse_set_game_metadata_override(&[json!({ "appName": "a" }), json!(1)]).is_err());
    }

    // ── isNative, isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus (98-12) ──────────────────────────

    fn golden_dir(channel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/game")
            .join(channel)
    }

    /// Every golden of `channel` as `(id, json)`.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(golden_dir(channel))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                (
                    id,
                    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap(),
                )
            })
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        cases
    }

    /// The scenario's library entry for `app` in `runner`'s list.
    fn seeded(golden: &Value, runner: &str, app: &str) -> Option<Value> {
        let scenario = &golden["scenario"];
        let list = match runner {
            "legendary" => scenario["legendary"]["games"].as_array(),
            "steam" => scenario["steam"]["library"].as_array(),
            other => scenario[other].as_array(),
        }?;
        list.iter()
            .find(|entry| entry["app_name"].as_str() == Some(app))
            .cloned()
    }

    fn leak(text: &str) -> &'static str {
        Box::leak(text.to_string().into_boxed_str())
    }

    fn runner_of(golden: &Value) -> &'static str {
        RUNNERS
            .iter()
            .find(|runner| **runner == golden["runner"].as_str().unwrap())
            .copied()
            .unwrap()
    }

    fn lines_of(lines: &[GameLog]) -> Vec<(String, String, String)> {
        let mut out: Vec<_> = lines
            .iter()
            .map(|l| {
                (
                    l.level.word().to_string(),
                    l.prefix.to_string(),
                    l.text.clone(),
                )
            })
            .collect();
        out.sort();
        out
    }

    fn recorded_lines(golden: &Value) -> Vec<(String, String, String)> {
        let mut out: Vec<_> = golden["logs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["level"].as_str().unwrap().to_string(),
                    l["prefix"].as_str().unwrap().to_string(),
                    l["text"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn every_is_native_golden_replays_through_the_flow_including_steams_rule() {
        let cases = goldens("isNative");
        assert!(cases.len() >= 39, "only {} isNative goldens", cases.len());
        let mut steam = 0;
        for (id, golden) in &cases {
            let runner = runner_of(golden);
            let app = leak(golden["args"][0]["appName"].as_str().unwrap());
            let os = HostOs::from_word(golden["host"].as_str().unwrap()).unwrap();
            let mut reads = FakeReads::new();
            if let Some(entry) = seeded(golden, runner, app) {
                reads.entries = vec![(app, entry)];
            }
            reads.metadata = golden["scenario"]["steam"]["metadata"].get(app).cloned();
            let answer = tauri::async_runtime::block_on(is_native_with(&reads, runner, app, os));
            assert_eq!(
                answer,
                Ok(golden["reply"]["value"].as_bool().unwrap()),
                "{id}"
            );
            assert_eq!(
                lines_of(&reads.logged.lock().unwrap()),
                recorded_lines(golden),
                "{id}: logs"
            );
            steam += usize::from(runner == "steam");
        }
        assert!(steam >= 7, "only {steam} Steam isNative goldens");
    }

    #[test]
    fn a_steam_title_with_no_metadata_is_native_and_reads_no_library_entry() {
        let reads = FakeReads::new();
        for os in [HostOs::Mac, HostOs::Windows, HostOs::Linux] {
            let answer = tauri::async_runtime::block_on(is_native_with(&reads, "steam", "220", os));
            assert_eq!(answer, Ok(true));
        }
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn amazon_and_epic_off_a_mac_read_no_entry() {
        let reads = FakeReads::new();
        for (runner, os) in [
            ("nile", HostOs::Mac),
            ("nile", HostOs::Windows),
            ("legendary", HostOs::Windows),
            ("legendary", HostOs::Linux),
        ] {
            let _ = tauri::async_runtime::block_on(is_native_with(&reads, runner, "a", os));
        }
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
        assert!(reads.logged.lock().unwrap().is_empty());
    }

    #[test]
    fn the_object_decoder_takes_a_name_and_a_runner_and_no_other_key() {
        assert_eq!(
            parse_game_object(&[json!({ "appName": "abc", "runner": "gog" })]),
            Ok(("abc".to_string(), "gog"))
        );
        let err = |args: &[Value]| parse_game_object(args).unwrap_err();
        assert_eq!(err(&[]), ("(args)", "too_small"));
        assert_eq!(err(&[json!("a")]), ("0", "invalid_type"));
        assert_eq!(err(&[json!(null)]), ("0", "invalid_type"));
        assert_eq!(err(&[json!({}), json!(1)]), ("(args)", "too_big"));
        assert_eq!(
            err(&[json!({ "runner": "gog" })]),
            ("0.appName", "invalid_type")
        );
        assert_eq!(
            err(&[json!({ "appName": "", "runner": "gog" })]),
            ("0.appName", "too_small")
        );
        assert_eq!(
            err(&[json!({ "appName": "x".repeat(4097), "runner": "gog" })]),
            ("0.appName", "too_big")
        );
        assert_eq!(
            err(&[json!({ "appName": "a" })]),
            ("0.runner", "invalid_type")
        );
        assert_eq!(
            err(&[json!({ "appName": "a", "runner": "epic" })]),
            ("0.runner", "invalid_value")
        );
        assert_eq!(
            err(&[json!({ "appName": "a", "runner": "gog", "extra": 1 })]),
            ("0", "unrecognized_keys")
        );
        assert!(
            parse_game_object(&[json!({ "appName": "x".repeat(4096), "runner": "steam" })]).is_ok()
        );
    }

    fn available(reads: &FakeReads, runner: &'static str, app: &str) -> Result<bool, String> {
        tauri::async_runtime::block_on(is_game_available_with(reads, runner, app))
    }

    #[test]
    fn every_is_game_available_golden_replays_through_the_flow() {
        let cases = goldens("isGameAvailable");
        assert!(
            cases.len() >= 26,
            "only {} isGameAvailable goldens",
            cases.len()
        );
        for (id, golden) in &cases {
            let runner = runner_of(golden);
            let app = leak(golden["args"][0]["appName"].as_str().unwrap());
            let mut reads = FakeReads::new();
            if let Some(entry) = seeded(golden, runner, app) {
                reads.entries = vec![(app, entry)];
            }
            reads.metadata = golden["scenario"]["steam"]["metadata"].get(app).cloned();
            reads.existing = golden["scenario"]["tree"]
                .as_array()
                .map(|tree| {
                    tree.iter()
                        .map(|entry| format!("{{root}}/{}", entry["path"].as_str().unwrap()))
                        .collect()
                })
                .unwrap_or_default();
            let answer = available(&reads, runner, app);
            assert_eq!(
                answer,
                Ok(golden["reply"]["value"].as_bool().unwrap()),
                "{id}"
            );
            // The enrichment failure line is a background task's, scripted to succeed in every availability golden.
            assert_eq!(
                lines_of(&reads.logged.lock().unwrap()),
                recorded_lines(golden),
                "{id}: logs"
            );
            let started = golden["rust"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|call| call["channel"] == "steamlaunch_enrich")
                .count();
            assert_eq!(
                reads.enrichments.lock().unwrap().len(),
                started,
                "{id}: enrichment"
            );
        }
    }

    #[test]
    fn availability_checks_the_disk_only_for_an_installed_game_with_a_path() {
        let mut reads = FakeReads::new();
        reads.entries = vec![
            (
                "done",
                json!({ "is_installed": true, "install": { "install_path": "/g" } }),
            ),
            (
                "none",
                json!({ "is_installed": false, "install": { "install_path": "/g" } }),
            ),
            ("bare", json!({ "is_installed": true, "install": {} })),
        ];
        reads.existing = vec!["/g".to_string()];
        assert_eq!(available(&reads, "gog", "done"), Ok(true));
        assert_eq!(available(&reads, "gog", "none"), Ok(false));
        assert_eq!(available(&reads, "gog", "bare"), Ok(false));
        assert_eq!(available(&reads, "gog", "missing"), Ok(false));
        assert_eq!(reads.path_checks.lock().unwrap().as_slice(), ["/g"]);
    }

    #[test]
    fn a_sideloaded_browser_game_is_available_without_a_disk_check_and_the_executable_decides_otherwise(
    ) {
        let mut reads = FakeReads::new();
        reads.entries = vec![
            (
                "web",
                json!({ "install": { "platform": "Browser", "executable": "/nope" } }),
            ),
            (
                "app",
                json!({ "install": { "executable": "/run.sh", "install_path": "/ignored" } }),
            ),
        ];
        reads.existing = vec!["/run.sh".to_string()];
        assert_eq!(available(&reads, "sideload", "web"), Ok(true));
        assert_eq!(available(&reads, "sideload", "app"), Ok(true));
        assert_eq!(reads.path_checks.lock().unwrap().as_slice(), ["/run.sh"]);
    }

    #[test]
    fn the_production_existence_check_reads_the_real_disk() {
        let dir = std::env::temp_dir().join(format!("gamelib-98-12-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("run.sh");
        std::fs::write(&there, b"#!/bin/sh\n").unwrap();
        let reads = ProdReads;
        let check = |path: &Path| {
            tauri::async_runtime::block_on(reads.path_exists(&path.to_string_lossy()))
        };
        assert_eq!(check(&there), Ok(true));
        assert_eq!(check(&dir), Ok(true));
        assert_eq!(check(&dir.join("gone")), Ok(false));
        assert_eq!(check(Path::new("")), Ok(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn change(runner: &'static str, path: &str) -> PathChange {
        PathChange {
            app_name: "app".to_string(),
            path: path.to_string(),
            runner,
        }
    }

    #[test]
    fn every_change_install_path_golden_makes_the_recorded_call_through_the_flow() {
        for (id, golden) in goldens("changeInstallPath") {
            let runner = runner_of(&golden);
            let args = &golden["args"][0];
            let request = change(runner, args["path"].as_str().unwrap());
            let request = PathChange {
                app_name: args["appName"].as_str().unwrap().to_string(),
                ..request
            };
            let mut reads = FakeReads::new();
            reads.change = match golden["scenario"]["rust"]
                .as_object()
                .and_then(|rust| rust.values().next())
            {
                Some(script) if script.get("error").is_some() => {
                    Err(script["error"].as_str().unwrap().to_string())
                }
                _ => Ok(Value::Null),
            };
            let answer = tauri::async_runtime::block_on(change_install_path_with(&reads, &request));
            let expected = golden["reply"]["threw"]
                .as_str()
                .map_or_else(|| Ok(Value::Null), |error| Err(error.to_string()));
            assert_eq!(answer, expected, "{id}");
            let calls = reads.change_calls.lock().unwrap();
            // Quick 261227-hqf gave GOG its op, so it makes one call where the TypeScript recording has none.
            let recorded = golden["rust"].as_array().unwrap().len();
            let expected_calls = if runner == "gog" {
                assert_eq!(recorded, 0, "{id}: the recording");
                1
            } else {
                recorded
            };
            assert_eq!(calls.len(), expected_calls, "{id}: calls");
            let logged = reads.logged.lock().unwrap();
            assert!(
                logged.iter().all(|l| !l.text.contains(&request.path) && !l.text.contains(&request.app_name)),
                "{id}: no line names the app or the path"
            );
        }
    }

    #[test]
    fn epic_gog_and_amazon_record_the_path_once_and_the_others_call_nothing() {
        let reads = FakeReads::new();
        for runner in ["legendary", "gog", "nile"] {
            let answer = tauri::async_runtime::block_on(change_install_path_with(
                &reads,
                &change(runner, "/new"),
            ));
            assert_eq!(answer, Ok(Value::Null));
        }
        assert_eq!(
            reads.change_calls.lock().unwrap().as_slice(),
            [
                ("legendary", "app".to_string(), "/new".to_string()),
                ("gog", "app".to_string(), "/new".to_string()),
                ("nile", "app".to_string(), "/new".to_string())
            ]
        );
        for runner in ["sideload", "steam"] {
            let answer = tauri::async_runtime::block_on(change_install_path_with(
                &reads,
                &change(runner, "/new"),
            ));
            assert_eq!(answer, Ok(Value::Null));
        }
        assert_eq!(reads.change_calls.lock().unwrap().len(), 3);
        assert_eq!(reads.logged.lock().unwrap().len(), 5);
    }

    #[test]
    fn a_path_change_the_crate_refuses_rejects_with_the_crates_text_and_logs_nothing() {
        for (runner, text) in [
            ("legendary", "legendary_change_install_path:failed"),
            ("gog", "gog_change_install_path:not-the-game-folder"),
        ] {
            let mut reads = FakeReads::new();
            reads.change = Err(text.to_string());
            let answer = tauri::async_runtime::block_on(change_install_path_with(
                &reads,
                &change(runner, "/new"),
            ));
            assert_eq!(answer, Err(text.to_string()));
            assert!(reads.logged.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn the_install_path_decoder_is_the_strict_object_the_sidecar_checked() {
        let ok = |path: &str| {
            parse_change_install_path(&[
                json!({ "appName": "a", "path": path, "runner": "legendary" }),
            ])
        };
        assert!(ok("/games/x").is_ok());
        assert!(ok("C:\\Games\\x").is_ok());
        assert!(ok("c:/Games/x").is_ok());
        assert!(ok("\\\\server\\share").is_ok());
        assert!(ok(&format!("/{}", "x".repeat(4095))).is_ok());
        assert_eq!(ok("").unwrap_err(), ("0.path", "too_small"));
        assert_eq!(
            ok(&format!("/{}", "x".repeat(4096))).unwrap_err(),
            ("0.path", "too_big")
        );
        assert_eq!(ok("relative/x").unwrap_err(), ("0.path", "custom"));
        assert_eq!(ok("C:x").unwrap_err(), ("0.path", "custom"));
        assert_eq!(ok("/a\0b").unwrap_err(), ("0.path", "custom"));
        let err = |v: Value| parse_change_install_path(&[v]).unwrap_err();
        assert_eq!(
            err(json!({ "appName": "a", "runner": "gog" })),
            ("0.path", "invalid_type")
        );
        assert_eq!(
            err(json!({ "appName": "a", "path": 1, "runner": "gog" })),
            ("0.path", "invalid_type")
        );
        assert_eq!(
            err(json!({ "path": "/x", "runner": "gog" })),
            ("0.appName", "invalid_type")
        );
        assert_eq!(
            err(json!({ "appName": "a", "path": "/x" })),
            ("0.runner", "invalid_type")
        );
        assert_eq!(
            err(json!({ "appName": "a", "path": "/x", "runner": "gog", "extra": 1 })),
            ("0", "unrecognized_keys")
        );
        assert_eq!(
            parse_change_install_path(&[]).unwrap_err(),
            ("(args)", "too_small")
        );
    }

    /// A scripted pin: records the op it was asked to run and the lines written.
    struct FakePin {
        answer: Result<Value, String>,
        runs: Mutex<Vec<(&'static str, &'static str, Vec<Value>)>>,
        logged: Mutex<Vec<GameLog>>,
    }

    impl FakePin {
        fn new(answer: Result<Value, String>) -> FakePin {
            FakePin {
                answer,
                runs: Mutex::new(Vec::new()),
                logged: Mutex::new(Vec::new()),
            }
        }
    }

    impl PinOps for FakePin {
        fn run(
            &self,
            runner: &'static str,
            op: &'static str,
            args: Vec<Value>,
        ) -> Result<Value, String> {
            self.runs.lock().unwrap().push((runner, op, args));
            self.answer.clone()
        }

        fn log(&self, lines: &[GameLog]) {
            self.logged.lock().unwrap().extend_from_slice(lines);
        }
    }

    fn pin_of(args: &[Value]) -> PinnedWrite {
        match parse_change_pinned_status(args) {
            Ok(crate::native_router::SendPayload::GamePinned(write)) => write,
            other => panic!("not a valid pin: {other:?}"),
        }
    }

    #[test]
    fn every_pinned_status_golden_makes_the_recorded_call_through_the_flow() {
        for (id, golden) in goldens("changeGameVersionPinnedStatus") {
            let write = pin_of(golden["args"].as_array().unwrap());
            let rejected = golden["scenario"]["rust"]
                .as_object()
                .and_then(|rust| rust.values().next())
                .and_then(|script| script.get("error"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let ops = FakePin::new(rejected.map_or(Ok(Value::Null), Err));
            set_pinned_status(&ops, &write);
            let runs = ops.runs.lock().unwrap();
            let expected = golden["rust"].as_array().unwrap();
            assert_eq!(runs.len(), expected.len(), "{id}: calls");
            for (run, recorded) in runs.iter().zip(expected) {
                assert_eq!(run.1, recorded["channel"].as_str().unwrap(), "{id}");
                assert_eq!(Value::Array(run.2.clone()), recorded["args"], "{id}");
            }
            assert_eq!(
                lines_of(&ops.logged.lock().unwrap()),
                recorded_lines(&golden),
                "{id}: logs"
            );
        }
    }

    #[test]
    fn a_pin_the_crate_refuses_is_one_warning_and_never_an_error() {
        let ops = FakePin::new(Err("gog_change_pinned_status:failed".to_string()));
        set_pinned_status(&ops, &pin_of(&[json!("1"), json!("gog"), json!(true)]));
        assert_eq!(ops.logged.lock().unwrap().len(), 1);
        assert_eq!(ops.logged.lock().unwrap()[0].level, LogLevel::Warning);
    }

    #[test]
    fn epic_sideload_and_steam_call_no_pin_op() {
        for runner in ["legendary", "sideload", "steam"] {
            let ops = FakePin::new(Ok(Value::Null));
            set_pinned_status(&ops, &pin_of(&[json!("a"), json!(runner), json!(false)]));
            assert!(ops.runs.lock().unwrap().is_empty(), "{runner}");
        }
    }

    #[test]
    fn the_pin_decoder_takes_three_positional_arguments() {
        let ok = pin_of(&[json!("a"), json!("nile"), json!(false)]);
        assert_eq!(ok.runner, "nile");
        assert!(!ok.status);
        let err = |args: &[Value]| parse_change_pinned_status(args).unwrap_err();
        assert_eq!(err(&[]), "bad-args");
        assert_eq!(err(&[json!("a"), json!("gog")]), "bad-args");
        assert_eq!(
            err(&[json!("a"), json!("gog"), json!(true), json!(1)]),
            "bad-args"
        );
        assert_eq!(err(&[json!(""), json!("gog"), json!(true)]), "too_small");
        assert_eq!(
            err(&[json!("a"), json!("epic"), json!(true)]),
            "invalid_value"
        );
        assert_eq!(
            err(&[json!("a"), json!("gog"), json!("yes")]),
            "invalid_type"
        );
        assert_eq!(err(&[json!("a"), json!("gog"), json!(1)]), "invalid_type");
    }
}
