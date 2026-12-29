//! The `game` op slice: the per-game install, update, repair, move and uninstall ops (owned by 92-21 and 92-23). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! 92-21 fills `install` and `update` (`GOGGame.install`, `GOGGame.update`); 92-23 adds repair, import, move and uninstall
//! (quick 261227-hqf adds `gog_change_install_path`, the record of a path the user moved the game to by hand)
//! and reuses what this module holds: [`Status`], [`InstallPorts`], [`log_writer`], [`send_game_status`], [`disk_size`] and
//! the argument decoders. Every flow answers a [`Status`] (the TS `{ status, error? }`) or an `Err(text)` where the TS
//! rejected: the text is the op's fixed failure (`<op>:failed`), never an OS message, a path or an input.
//!
//! **Left in TS** (Decision 3, TS-owned state): `addShortcuts` and `checkInstalledMacArch` after a done install. 92.1 runs
//! them after the op answers (`gog-install-post-steps-run-in-ts`).

pub mod import;
pub mod install;
pub mod keep_saves;
mod linux_update_check;
mod linux_update_keep;
pub mod move_install;
pub mod own_folder;
mod proof;
pub mod repair;
pub mod setup_retry;
pub mod uninstall;
pub mod update;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::helper_output::FailCause;
use gamelib_launch::move_install::LaunchMover;
use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::{LogHandOff, NullSink};
use gamelib_log::frame::FrameTarget;
use gamelib_log::Level;
use gamelib_safety::safe_path::lexical_check;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ctx::{GogCtx, Platform};
use crate::elevation::{ElevatedSpawn, SpawnAsyncElevation};
use crate::library::reads::is_plain_app_name;
use crate::runner::SeamFuture;
use crate::setup::{GamelibSetupSteps, SetupSteps};
use crate::{decode, OpSlice, RouteFuture};
use move_install::RecordFailure;
use uninstall::RemovalInputs;

pub const SLICE: OpSlice = OpSlice {
    module: "game",
    ops: &[
        "gog_change_install_path",
        "gog_force_uninstall",
        "gog_import",
        "gog_install",
        "gog_move_install",
        "gog_repair",
        "gog_uninstall",
        "gog_update",
    ],
    cli_only_ops: &[],
    runner_host_ops: &[
        "gog_import",
        "gog_install",
        "gog_move_install",
        "gog_repair",
        "gog_uninstall",
        "gog_update",
    ],
    route,
};

/// What a flow resolves to: the TS `{ status: 'done' | 'error' | 'abort', error?: string }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub status: &'static str,
    pub error: Option<String>,
    /// Why a failed download failed, where GameLib knows.
    pub cause: Option<FailCause>,
    /// A done run that nothing gogdl left behind or printed confirms.
    pub unconfirmed: bool,
}

impl Status {
    pub fn done() -> Status {
        Status {
            status: "done",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn abort() -> Status {
        Status {
            status: "abort",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn error(error: Option<String>) -> Status {
        Status {
            status: "error",
            error,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn with_cause(mut self, cause: Option<FailCause>) -> Status {
        self.cause = cause;
        self
    }

    /// The object the op answers: `error` is absent unless the TS set it, `cause` unless a failure has one, `unconfirmed` only
    /// when it is true.
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("status".into(), Value::from(self.status));
        if let Some(error) = &self.error {
            out.insert("error".into(), Value::from(error.clone()));
        }
        if let Some(cause) = self.cause {
            out.insert("cause".into(), Value::from(cause.as_str()));
        }
        if self.unconfirmed {
            out.insert("unconfirmed".into(), Value::from(true));
        }
        Value::Object(out)
    }
}

/// `createGameLogWriter(app, 'gog', kind, { disableLogs, verboseLogs: false })` as the runner is handed it: the typed
/// target and the writer's switch. `rotate` is whether the writer still owes its rotation: the first run of a flow.
pub fn log_writer(app_name: &str, kind: &str, disabled: bool, rotate: bool) -> LogHandOff {
    LogHandOff {
        target: FrameTarget {
            kind: "game".to_string(),
            app_name: Some(app_name.to_string()),
            runner: Some("gog".to_string()),
            log_type: Some(kind.to_string()),
        },
        disabled,
        rotate: rotate && !disabled,
    }
}

/// `sendGameStatusUpdate`: the renderer's `gameStatusUpdate`. The TS also emitted it on the backend bus, which nothing but a
/// test listens to.
pub fn send_game_status(ctx: &GogCtx, app_name: &str, status: &str) {
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({ "appName": app_name, "runner": "gog", "status": status })],
    );
}

/// JS truthiness of a settings value.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// What a download reads from the global settings (`config.getSettings()`).
#[derive(Debug, Clone, PartialEq)]
pub struct RunSettings {
    /// `maxWorkers`: the TS `maxWorkers ? [...] : []` read of it; a count that is not a number adds nothing.
    pub max_workers: Option<f64>,
    pub disable_logs: bool,
}

/// Reads the two settings a download uses.
pub fn run_settings(ctx: &GogCtx) -> RunSettings {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    RunSettings {
        max_workers: settings
            .get("maxWorkers")
            .and_then(Value::as_f64)
            .filter(|n| *n != 0.0 && !n.is_nan()),
        disable_logs: truthy(settings.get("disableLogs")),
    }
}

/// `getPathDiskSize`: the bytes of every file under `path` (a symbolic link counts 0, a folder only what it holds), walked
/// by `lstat`. Yields to the runtime now and then, so a large install does not hold a worker for the whole walk and an
/// exit that begins during it is seen. `Err` is a path that cannot be read (the TS `lstat` rejected).
pub async fn disk_size(path: &Path) -> std::io::Result<u64> {
    let mut total: u64 = 0;
    let mut stack = vec![path.to_path_buf()];
    let mut seen: u32 = 0;
    while let Some(next) = stack.pop() {
        let meta = std::fs::symlink_metadata(&next)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(&next)? {
                stack.push(entry?.path());
            }
        } else {
            total += meta.len();
        }
        seen += 1;
        if seen % 512 == 0 {
            tokio::task::yield_now().await;
        }
    }
    Ok(total)
}

/// `getFileSize(bytes)`: `filesize(bytes, { base: 2 })`.
pub fn file_size_text(bytes: u64) -> String {
    gamelib_info::sysinfo::format::filesize(bytes as f64, true)
}

// ---------------------------------------------------------------------------------------------------------
// The ports of an install
// ---------------------------------------------------------------------------------------------------------

/// Runs a Linux installer's `support/postinst.sh` (the TS `spawnAsync(installer, [])`). `Err` is a script that could not be
/// started; its exit code is not read, as the TS did not.
pub trait PostInstall: Send + Sync {
    fn run<'a>(&'a self, script: &'a str) -> SeamFuture<'a, Result<(), ()>>;
}

/// The production [`PostInstall`]: `gamelib_launch`'s `spawn_async` (a Helper with its own shutdown registrant, ended by
/// the token), never a spawn of this crate's own.
pub struct SpawnPostInstall {
    launch: Arc<gamelib_launch::ctx::LaunchCtx>,
}

impl PostInstall for SpawnPostInstall {
    fn run<'a>(&'a self, script: &'a str) -> SeamFuture<'a, Result<(), ()>> {
        Box::pin(async move {
            let args = SpawnAsyncArgs {
                stream_id: String::new(),
                command: script.to_string(),
                args: Vec::new(),
                cwd: None,
                env: None,
                timeout_ms: None,
                windows_hide: false,
                observe: false,
            };
            spawn_async(&self.launch, args, Arc::new(NullSink))
                .await
                .map(|_| ())
                .map_err(|_| ())
        })
    }
}

/// What an install or update asks of the machine around it, one port each, so a test scripts them (the shape of
/// `golden_setup.rs`): the Wine and engine side of `setup`, the elevated launch, and the Linux post-install script.
#[derive(Clone)]
pub struct InstallPorts {
    pub steps: Arc<dyn SetupSteps>,
    pub elevated: Arc<dyn ElevatedSpawn>,
    pub post_install: Arc<dyn PostInstall>,
    /// Whether paths are joined as Windows paths (`path.win32.join`): the host platform. A replay of a recording made with
    /// POSIX paths on a Windows platform sets it false.
    pub windows_paths: bool,
}

impl InstallPorts {
    /// The ports `gog_setup` builds, and the post-install spawn.
    pub fn production(ctx: &GogCtx, host: &RunnerHost) -> InstallPorts {
        InstallPorts {
            steps: Arc::new(GamelibSetupSteps::new(ctx.clone(), host)),
            elevated: Arc::new(SpawnAsyncElevation::new(ctx.launch.clone())),
            post_install: Arc::new(SpawnPostInstall {
                launch: ctx.launch.clone(),
            }),
            windows_paths: ctx.platform == Platform::Windows,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The arguments
// ---------------------------------------------------------------------------------------------------------

/// `gog_install`'s first argument (`InstallArgs` as the download queue passes it, less what only other stores read).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallArgs {
    pub app_name: String,
    /// The base path gogdl installs under.
    pub path: String,
    /// `Mac`, `Windows` or `Linux` (any case; `osx` is `Mac`).
    pub platform_to_install: String,
    #[serde(default)]
    pub install_dlcs: Option<Vec<String>>,
    #[serde(default)]
    pub install_language: Option<String>,
    #[serde(default)]
    pub build: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}

/// `gog_update`'s overwrites object (`updateOverwrites`). `unattended` is not an argument: GOG never prompts there.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateOverwrites {
    #[serde(default)]
    pub build: Option<String>,
    /// The channel to update to. Empty leaves the beta channel; absent stays on the installed one.
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub dlcs: Option<Vec<String>>,
    #[serde(default)]
    pub dependencies: Option<Vec<String>>,
}

/// `installPlatform` as gogdl names it: `Mac` is `osx`, the others are lower-cased. `None` for a word that is none of the
/// three.
pub fn gog_platform(platform_to_install: &str) -> Option<&'static str> {
    match platform_to_install.to_lowercase().as_str() {
        "mac" | "osx" => Some("osx"),
        "windows" => Some("windows"),
        "linux" => Some("linux"),
        _ => None,
    }
}

/// `[{appName, path, platformToInstall, ...}, RunnerHost]`, strictly: a bad app name, an empty path or a platform that is
/// none of the three is the fixed `<op>:bad-args`.
pub fn decode_install(op: &str, args: &[Value]) -> Result<(InstallArgs, RunnerHost), String> {
    let (install, host) = decode::<(InstallArgs, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&install.app_name)
        || install.path.is_empty()
        || gog_platform(&install.platform_to_install).is_none()
    {
        return Err(format!("{op}:bad-args"));
    }
    Ok((install, host))
}

/// `[appName, overwrites?, RunnerHost]`: the overwrites may be `null` or left out.
pub fn decode_update(
    op: &str,
    args: &[Value],
) -> Result<(String, Option<UpdateOverwrites>, RunnerHost), String> {
    let (app, overwrites, host) = match args {
        [_, _] => {
            let (app, host) = decode::<(String, RunnerHost)>(op, args)?;
            (app, None, host)
        }
        _ => decode::<(String, Option<UpdateOverwrites>, RunnerHost)>(op, args)?,
    };
    if !is_plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, overwrites, host))
}

/// `gog_uninstall`'s second argument (`RemoveArgs`): whether the game's Wine prefix goes too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveArgs {
    #[serde(default)]
    pub should_remove_prefix: bool,
}

/// `[appName, {shouldRemovePrefix}, removal, RunnerHost]`, strictly.
pub fn decode_uninstall(
    op: &str,
    args: &[Value],
) -> Result<(String, RemoveArgs, RemovalInputs, RunnerHost), String> {
    let (app, remove, removal, host) =
        decode::<(String, RemoveArgs, RemovalInputs, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, remove, removal, host))
}

/// `[appName, RunnerHost]`, strictly (`gog_repair`).
pub fn decode_app_host(op: &str, args: &[Value]) -> Result<(String, RunnerHost), String> {
    let (app, host) = decode::<(String, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, host))
}

/// `[appName, folderPath, RunnerHost]`, strictly (`gog_import`): the folder is checked again by the op.
pub fn decode_import(op: &str, args: &[Value]) -> Result<(String, String, RunnerHost), String> {
    let (app, folder, host) = decode::<(String, String, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&app) || folder.is_empty() {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, folder, host))
}

/// `[appName, newInstallPath, removal, RunnerHost]`, strictly (`gog_move_install`).
pub fn decode_move(
    op: &str,
    args: &[Value],
) -> Result<(String, String, RemovalInputs, RunnerHost), String> {
    let (app, new_path, removal, host) =
        decode::<(String, String, RemovalInputs, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&app) || new_path.is_empty() {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, new_path, removal, host))
}

// ---------------------------------------------------------------------------------------------------------
// A changed install path
// ---------------------------------------------------------------------------------------------------------

/// The fixed texts of `gog_change_install_path`'s rejections. None holds the path.
const CHANGE_PATH_BAD_ARGS: &str = "gog_change_install_path:bad-args";
const CHANGE_PATH_ALREADY_RUNNING: &str = "gog_change_install_path:already-running";
const CHANGE_PATH_NOT_THE_GAME_FOLDER: &str = "gog_change_install_path:not-the-game-folder";
const CHANGE_PATH_FAILED: &str = "gog_change_install_path:failed";

/// `[appName, newPath]`, strictly: a plain app name, and a path that is absolute with no dot segment and no NUL.
fn decode_change_install_path(op: &str, args: &[Value]) -> Result<(String, String), String> {
    let (app, new_path) = decode::<(String, String)>(op, args)?;
    if !is_plain_app_name(&app) || lexical_check(&new_path).is_err() {
        return Err(CHANGE_PATH_BAD_ARGS.to_string());
    }
    Ok((app, new_path))
}

/// The rejection of a path that could not be recorded.
fn not_recorded(failure: RecordFailure) -> String {
    match failure {
        RecordFailure::NoGameData => "gog_change_install_path:not-in-library",
        RecordFailure::NotInstalled => "gog_change_install_path:not-installed",
        RecordFailure::NotWritten => "gog_change_install_path:write-failed",
    }
    .to_string()
}

/// `GOGLibrary.changeGameInstallPath` for a game the user moved by hand: records `new_path` (the folder, or on a Mac the
/// folder that holds it) once it is shown to be the game's own folder ([`own_folder`]). The app's abort claim is held, so
/// no path is recorded under a running install, update, repair, import, move or uninstall.
async fn change_install_path(ctx: &GogCtx, app: &str, new_path: &str) -> Result<(), String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| CHANGE_PATH_ALREADY_RUNNING.to_string())?;
    claim
        .scope(change_install_path_claimed(ctx, app, new_path))
        .await
}

/// The body of `change_install_path` that runs holding the app's abort claim.
async fn change_install_path_claimed(
    ctx: &GogCtx,
    app: &str,
    new_path: &str,
) -> Result<(), String> {
    let placement = move_install::place_install_path(ctx, app, new_path).map_err(not_recorded)?;
    let own = {
        let path = PathBuf::from(&placement.path);
        let app = app.to_string();
        let folder_name = placement.folder_name;
        let insensitive = uninstall::folds_case(ctx);
        let linux_build = placement.linux_build;
        tokio::task::spawn_blocking(move || {
            own_folder::is_own_folder(
                &path,
                &app,
                folder_name.as_deref(),
                insensitive,
                linux_build,
            )
        })
        .await
        .map_err(|_| CHANGE_PATH_FAILED.to_string())?
    };
    if !own {
        install::log(
            ctx,
            Level::Warning,
            "The chosen folder is not this game's own folder; the install path was not changed",
        );
        return Err(CHANGE_PATH_NOT_THE_GAME_FOLDER.to_string());
    }
    move_install::record_install_path(ctx, app, &placement.path).map_err(not_recorded)
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `GOGGame.install`. Arguments `[{appName, path, platformToInstall, installDlcs?, installLanguage?, build?, branch?},
            // RunnerHost]`. Answers `{status, error?}`; an error is the fixed `gog_install:failed` (or `:already-running`).
            "gog_install" => {
                let (install_args, host): (InstallArgs, RunnerHost) = decode_install(op, args)?;
                let ports = InstallPorts::production(ctx, &host);
                install::install(ctx, &host, &install_args, &ports)
                    .await
                    .map(|status| status.to_value())
            }
            // `GOGGame.update`. Arguments `[appName, {build?, branch?, language?, dlcs?, dependencies?}?, RunnerHost]`.
            "gog_update" => {
                let (app, overwrites, host): (String, Option<UpdateOverwrites>, RunnerHost) =
                    decode_update(op, args)?;
                let ports = InstallPorts::production(ctx, &host);
                update::update(ctx, &host, &app, overwrites.as_ref(), &ports)
                    .await
                    .map(|status| status.to_value())
            }
            // `GOGGame.uninstall`. Arguments `[appName, {shouldRemovePrefix}, removal, RunnerHost]`, `removal` being `{knownInstalls,
            // protectedRoots, knownTitles}` (D-20: the facade's census until 92.2). Answers `{stdout, stderr, refused? | failed?}`.
            "gog_uninstall" => {
                let (app, remove, removal, host): (String, RemoveArgs, RemovalInputs, RunnerHost) =
                    decode_uninstall(op, args)?;
                let ports = InstallPorts::production(ctx, &host);
                let mover = LaunchMover::new(ctx.launch.clone());
                uninstall::uninstall(
                    ctx,
                    &app,
                    remove.should_remove_prefix,
                    &removal,
                    &mover,
                    &ports,
                )
                .await
            }
            // `GOGLibrary.changeGameInstallPath`. Arguments `[appName, newPath]`, no runner host. Answers null; a path that is
            // not recorded is a rejection.
            "gog_change_install_path" => {
                let (app, new_path) = decode_change_install_path(op, args)?;
                change_install_path(ctx, &app, &new_path)
                    .await
                    .map(|()| Value::Null)
            }
            // `GOGGame.forceUninstall`. Arguments `[appName]`: the entry leaves `installed.json`, no file is deleted.
            "gog_force_uninstall" => {
                let (app,) = decode::<(String,)>(op, args)?;
                if !is_plain_app_name(&app) {
                    return Err(format!("{op}:bad-args"));
                }
                uninstall::force_uninstall(ctx, &app)
                    .await
                    .map(|()| Value::Null)
            }
            // `GOGGame.repair`. Arguments `[appName, RunnerHost]`. Answers the run's `ExecResult`.
            "gog_repair" => {
                let (app, host): (String, RunnerHost) = decode_app_host(op, args)?;
                repair::repair(ctx, &host, &app).await
            }
            // `GOGGame.importGame`. Arguments `[appName, folderPath, RunnerHost]`. Answers the run's `ExecResult` (`error` set for
            // a refused or failed import) and `redistQueue` when the redistributables need an update.
            "gog_import" => {
                let (app, folder, host): (String, String, RunnerHost) = decode_import(op, args)?;
                import::import_game(ctx, &host, &app, &folder).await
            }
            // `GOGGame.moveInstall`. Arguments `[appName, newInstallPath, removal, RunnerHost]`. Answers `{status, error?}`.
            "gog_move_install" => {
                let (app, new_path, removal, host): (String, String, RemovalInputs, RunnerHost) =
                    decode_move(op, args)?;
                let ports = InstallPorts::production(ctx, &host);
                let mover = LaunchMover::new(ctx.launch.clone());
                move_install::move_install(ctx, &app, &new_path, &removal, &mover, &ports)
                    .await
                    .map(|status| status.to_value())
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
