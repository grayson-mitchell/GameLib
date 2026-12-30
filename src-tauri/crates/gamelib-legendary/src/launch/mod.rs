//! The legendary launch: `LegendaryGame.launch` (`games.ts:782-998`), the funnel's `launch_facts` and `game_title`
//! answers, and the seam its launcher steps go through (91.1-11, D-16).
//!
//! `launch` composes the run in the TS order: the per-game settings the engine overlays, the store prepare step, the
//! environment (the process's, then the wrapper env, the settings env, the known-fix env, the fake EPIC exe and the wine
//! prepare env, a later source winning), the wrappers, the wine or umu flags, the known-fix overrides, the command, the
//! `playing` status and the run. The run is a `SpawnClass::Game` process: the game outlives GameLib's helpers (D-05).
//!
//! The launcher steps are a trait ([`LaunchSteps`]), as the TS `deps.launcher` was: production is [`GamelibLaunchSteps`]
//! over the `gamelib-launch` functions, and the goldens replay through `testing::ScriptedLaunchSteps`, which answers what
//! the TS rig scripted and records each call.
//!
//! A step that fails (the TS threw) is the launch's exception path, not a refusal: the error is logged once in the general
//! log and twice in the game's own launch log (`An exception occurred when launching the game:`, then the error), and the
//! launch answers `false`. The general log line carries no path (Prohibition 1); the game's own log may.
//!
//! The answer is `{ launched, rotated }`: `rotated` is whether this writer took the rotation, so the funnel never rotates
//! a log the manager already rotated.

pub mod failure;
pub mod hooks;
pub mod setup;
pub mod steps;
pub mod writer;

use std::sync::Arc;

use gamelib_engine::jsutil::js_truthy;
use gamelib_engine::key::engine_key_for;
use gamelib_knownfix::types::Runner;
use gamelib_launch::builders::wine_flags::{WineFlags, WineFlagsError};
use gamelib_launch::builders::wrappers::join as shlex_join;
use gamelib_launch::runner::call_runner::{RunnerHost, SpawnClassArg};
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_launch::wine_shutdown::{self, ShutdownFuture, WineShutdownSteps};
use gamelib_log::{Level, Prefix};
use gamelib_store::table::row_for_key;
use serde::Deserialize;
use serde_json::{json, Value};

pub use failure::{
    classify_launch_failure, launch_failure_dialog, show_dialog_box_modal_auto,
    LaunchOutputCapture, LEGENDARY_LAUNCH_OUTPUT_CAP,
};
pub use hooks::{launch_request, LaunchSource, LegendaryHooks};
pub use steps::{GamelibLaunchSteps, LaunchHosts};
pub use writer::GameLogWriter;

use crate::command::LegendaryCommand;
use crate::ctx::{LegendaryCtx, Platform};
use crate::game::{is_rooted, send_game_status};
use crate::library;
use crate::runner::{run_legendary, RunOptions, SeamFuture};

/// A launcher step that failed: what the TS threw. `general` is the line for `gamelib.log`, which names no path; `writer`
/// is the text the game's own launch log gets, which may.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchError {
    pub general: String,
    pub writer: String,
}

impl LaunchError {
    /// An error whose text is the same in both logs. `text` is the JS rendering of the thrown value (`Error: ...`).
    pub fn new(text: impl Into<String>) -> LaunchError {
        let text = text.into();
        LaunchError {
            general: text.clone(),
            writer: text,
        }
    }

    /// An error with a path-free text for the general log and a fuller one for the game's own log.
    pub fn split(general: impl Into<String>, writer: impl Into<String>) -> LaunchError {
        LaunchError {
            general: general.into(),
            writer: writer.into(),
        }
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.general)
    }
}

/// `LaunchPreperationResult`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrepareResult {
    pub success: bool,
    pub failure_reason: Option<String>,
    pub mango_hud_command: Option<Vec<String>>,
    pub game_mode_bin: Option<String>,
    pub game_scope_command: Option<Vec<String>>,
    pub offline_mode: bool,
}

/// What `prepareWineLaunch` answers: the wine launch's environment, or why it did not go on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinePrepareResult {
    pub success: bool,
    pub failure_reason: Option<String>,
    pub env_vars: Vec<(String, String)>,
}

/// One `runWineCommand` of a store setup step (`commandRunner.runWineCommand`'s arguments, as the TS rig recorded them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WineCommandRequest {
    pub command_parts: Vec<String>,
    pub game_settings: Value,
    pub game_install_path: Option<String>,
    pub wait: bool,
    pub proton_verb: Option<String>,
}

/// The launcher steps one launch (and the setup hook) goes through. Every method is one TS `deps.launcher` or
/// `deps.commandRunner` call; an `Err` is a throw out of it.
pub trait LaunchSteps: Send + Sync {
    /// `game.getSettings()`: the game's stored settings.
    fn game_settings(&self, app_name: &str) -> Value;

    /// `launchSettingsFor`: the stored settings with the running launch's engine overlaid (`key` is the game's engine key).
    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value;

    /// `launcher.prepareLaunch(gameSettings, logWriter, gameInfo)`.
    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>>;

    /// `launcher.setupWrapperEnvVars({ appName, appRunner: 'legendary' })`.
    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>>;

    /// `launcher.setupEnvVars(gameSettings, installPath)`.
    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>>;

    /// `launcher.getKnownFixesEnvVariables(appName, 'legendary')`.
    fn known_fix_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>>;

    /// `launcher.setupWrappers(gameSettings, mangoHudCommand, gameModeBin, gameScopeCommand)`.
    fn wrappers<'a>(
        &'a self,
        settings: &'a Value,
        mango_hud_command: Option<&'a [String]>,
        game_mode_bin: Option<&'a str>,
        game_scope_command: Option<&'a [String]>,
    ) -> SeamFuture<'a, Result<Vec<String>, LaunchError>>;

    /// `launcher.prepareWineLaunch(game, logWriter)`.
    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a GameLogWriter,
    ) -> SeamFuture<'a, Result<WinePrepareResult, LaunchError>>;

    /// `commandRunner.getWinePath({ path, gameSettings, variant: 'unix' })`.
    fn wine_path<'a>(
        &'a self,
        win_path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, LaunchError>>;

    /// `readKnownFixLaunchOverrides(...)`: the reply as it came, which the launch narrows.
    fn known_fix_launch_overrides<'a>(
        &'a self,
        app_name: &'a str,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Value, LaunchError>>;

    /// `isUmuSupported(deps, gameSettings)`.
    fn umu_supported(&self, settings: &Value) -> bool;

    /// `getUmuId(deps, appName, 'legendary')`: the id, or `None` for no match.
    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>>;

    /// `getWineFlags(deps, gameSettings, wrapper)`. A wine, toolkit or crossover bin that is not an absolute path is the
    /// throw of the TS `Path.parse`, so a launch error.
    fn wine_flags(&self, settings: &Value, wrapper: &str) -> Result<WineFlags, LaunchError>;

    /// The runner's own EOS overlay check (`launchHooks.legendary.isOverlayEnabled`).
    fn is_overlay_enabled<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, bool>;

    /// `shutdownWine`'s `wineboot -k`: a wine command of the game's settings, waited for. Its result is not read.
    fn run_shutdown_helper<'a>(
        &'a self,
        settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> SeamFuture<'a, ()>;

    /// `wineserver -k` over the prefix, within its time limit. `true` when the limit ended it.
    fn spawn_wineserver<'a>(&'a self, bin: &'a str, wine_prefix: &'a str) -> SeamFuture<'a, bool>;

    /// Ends the wineserver of a CrossOver bottle. `false` when the kill did not run to an exit.
    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool>;

    /// `commandRunner.runWineCommand(...)`.
    fn run_wine_command<'a>(
        &'a self,
        request: WineCommandRequest,
    ) -> SeamFuture<'a, Result<(), LaunchError>>;
}

/// The error a `WineFlagsError` is: the TS `Path.parse` threw `Path is not valid`, and the bin it named stays out of the
/// general log.
pub fn wine_flags_error(error: WineFlagsError) -> LaunchError {
    match error {
        WineFlagsError::PathNotValid(_) => LaunchError::new("Error: Path is not valid"),
    }
}

/// A launch option the renderer picked (`LaunchOption`): a plain list of parameters, a DLC or an alternative executable.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArguments {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub parameters: Option<String>,
    #[serde(default)]
    pub dlc_app_name: Option<String>,
    #[serde(default)]
    pub executable: Option<String>,
}

/// What a funnel `launch` call carries (the shell's own frame), with the process facts the crate may not read itself.
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub app_name: String,
    pub launch_arguments: Option<LaunchArguments>,
    pub args: Vec<String>,
    pub skip_version_check: bool,
    /// `isCLINoGui`: the process was started with `--no-gui`.
    pub no_gui: bool,
    /// The log hand-off the funnel sent: the target, the writer's switch and whether the rotation is still owed.
    pub log: LogHandOff,
    /// The process environment (`process.env`) and `PATH`.
    pub host: RunnerHost,
}

/// `{ launched, rotated }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchOutcome {
    pub launched: bool,
    pub rotated: bool,
}

impl LaunchOutcome {
    pub fn to_value(self) -> Value {
        json!({ "launched": self.launched, "rotated": self.rotated })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The library's answers, as `LegendaryGame` reads them
// ---------------------------------------------------------------------------------------------------------

/// `LegendaryGame.getGameInfo()`: the library entry, or the TS's empty fallback after its error line. `Err` is a metadata
/// file the TS threw on.
pub fn get_game_info(ctx: &LegendaryCtx, app_name: &str) -> Result<Value, LaunchError> {
    match library::game_info(ctx, app_name, false) {
        Ok(Some(info)) => Ok(info.to_value()),
        Ok(None) => {
            ctx.log(
                Level::Error,
                &format!(
                    "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
                ),
            );
            Ok(json!({
                "app_name": "",
                "runner": "legendary",
                "art_cover": "",
                "art_square": "",
                "install": {},
                "is_installed": false,
                "title": "",
                "canRunOffline": false,
            }))
        }
        Err(_) => Err(LaunchError::new(
            "Error: the game's metadata could not be read",
        )),
    }
}

/// `LegendaryGame.isNative()` over an entry already read: everything is native on Windows, a Mac install on macOS.
pub fn is_native_of(ctx: &LegendaryCtx, info: &Value) -> bool {
    match ctx.platform {
        Platform::Windows => true,
        Platform::Mac => info["install"]["platform"].as_str() == Some("Mac"),
        Platform::Linux => false,
    }
}

fn text_of<'a>(info: &'a Value, key: &str) -> Option<&'a str> {
    info.get(key).and_then(Value::as_str)
}

fn install_path_of(info: &Value) -> Option<&str> {
    info["install"]["install_path"].as_str()
}

/// `configStore.get('language', '')`: the app's own language, the fallback of a game that sets none.
fn global_language(ctx: &LegendaryCtx) -> String {
    let engine = &ctx.launch.engine;
    let Some(row) = row_for_key("store/config") else {
        return String::new();
    };
    let path = engine.paths.user_data.join("store").join("config.json");
    match engine.host.open_row(row, path) {
        Ok(store) => store
            .get("language")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// `resolveTitleForGame(game, appName)`: the title the dialog shows, the app name when there is none.
pub fn game_title(ctx: &LegendaryCtx, app_name: &str) -> Result<String, LaunchError> {
    let info = get_game_info(ctx, app_name)?;
    Ok(match text_of(&info, "title") {
        Some(title) if !title.is_empty() => title.to_string(),
        _ => app_name.to_string(),
    })
}

/// What the funnel asks before a launch (`launch_facts`): the game's entry, its stored settings, whether it is native, the
/// four global flags the funnel reads and whether the process runs without a window.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchFacts {
    pub game_info: Value,
    pub settings: Value,
    pub is_native: bool,
    pub minimize_on_launch: bool,
    pub no_tray_icon: bool,
    pub disable_logs: bool,
    pub disable_playtime_sync: bool,
    pub cli_no_gui: bool,
}

impl LaunchFacts {
    pub fn to_value(&self) -> Value {
        json!({
            "gameInfo": self.game_info,
            "settings": self.settings,
            "isNative": self.is_native,
            "global": {
                "minimizeOnLaunch": self.minimize_on_launch,
                "noTrayIcon": self.no_tray_icon,
                "disableLogs": self.disable_logs,
                "disablePlaytimeSync": self.disable_playtime_sync,
            },
            "cliNoGui": self.cli_no_gui,
        })
    }
}

/// `answerFunnelHook`'s `launch_facts` arm.
pub fn launch_facts(
    ctx: &LegendaryCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
    cli_no_gui: bool,
) -> Result<LaunchFacts, LaunchError> {
    let game_info = get_game_info(ctx, app_name)?;
    let settings = steps.game_settings(app_name);
    // `game.isNative()` reads the entry again.
    let again = get_game_info(ctx, app_name)?;
    let is_native = is_native_of(ctx, &again);
    let global = gamelib_engine::config::global_settings(&ctx.launch.engine);
    let flag = |key: &str| global.get(key).is_some_and(js_truthy);
    Ok(LaunchFacts {
        game_info,
        settings,
        is_native,
        minimize_on_launch: flag("minimizeOnLaunch"),
        no_tray_icon: flag("noTrayIcon"),
        disable_logs: flag("disableLogs"),
        disable_playtime_sync: flag("disablePlaytimeSync"),
        cli_no_gui,
    })
}

// ---------------------------------------------------------------------------------------------------------
// The launch
// ---------------------------------------------------------------------------------------------------------

/// Sets `env[key]`, keeping the position an earlier assignment gave the key (a JS object spread).
fn upsert(env: &mut Vec<(String, String)>, key: String, value: String) {
    match env.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => env.push((key, value)),
    }
}

fn merge(env: &mut Vec<(String, String)>, more: Vec<(String, String)>) {
    for (key, value) in more {
        upsert(env, key, value);
    }
}

/// `[undefined, '0', 'false'].includes(value)` negated: the variable is set to something that switches the fake exe on.
fn fake_exe_switched_on(value: Option<&str>) -> bool {
    !matches!(value, None | Some("0") | Some("false"))
}

/// `copyFileSync`'s failure, as Node words it: the code, the call and the paths. The general log gets the words without the
/// paths; the game's own log gets the error object as the TS wrote it.
fn copy_error(error: &std::io::Error, from: &str, to: &str) -> LaunchError {
    // The kind first: the raw number is a Win32 code on Windows (a missing folder is 3, not 2), and `ErrorKind` is
    // the one spelling both families share. The raw errno still words the codes that have no kind to name them.
    use std::io::ErrorKind;
    let raw = if cfg!(windows) {
        None
    } else {
        error.raw_os_error()
    };
    let (code, text) = match (error.kind(), raw) {
        (ErrorKind::NotFound, _) | (_, Some(2)) => ("ENOENT", "no such file or directory"),
        (ErrorKind::PermissionDenied, _) | (_, Some(13)) => ("EACCES", "permission denied"),
        (ErrorKind::AlreadyExists, _) | (_, Some(17)) => ("EEXIST", "file already exists"),
        (ErrorKind::StorageFull, _) | (_, Some(28)) => ("ENOSPC", "no space left on device"),
        (ErrorKind::ReadOnlyFilesystem, _) | (_, Some(30)) => ("EROFS", "read-only file system"),
        _ => ("EIO", "i/o error"),
    };
    // The golden's errno is the POSIX number of the code; Windows' raw number is a Win32 code and names a different
    // error, so there the number follows the code, never the raw value.
    let errno = match code {
        "ENOENT" => -2,
        "EACCES" => -13,
        "EEXIST" => -17,
        "ENOSPC" => -28,
        "EROFS" => -30,
        _ => raw.map_or(-5, |n| -i64::from(n)),
    };
    // `JSON.stringify(error, null, 2)` of a Node system error: its own members, in this order.
    let detail = format!(
        "{{\n  \"errno\": {errno},\n  \"code\": \"{code}\",\n  \"syscall\": \"copyfile\",\n  \"path\": {},\n  \"dest\": {}\n}}",
        json!(from),
        json!(to)
    );
    LaunchError::split(format!("Error: {code}: {text}, copyfile"), detail)
}

/// `settleKnownFixLaunchOverrides`: the reply narrowed to the overrides to apply, or none (with a warning) when the call
/// failed or the reply was not the documented shape. A known fix never fails a launch.
fn settle_known_fix(
    ctx: &LegendaryCtx,
    app_name: &str,
    reply: Result<Value, LaunchError>,
) -> (Vec<String>, Option<String>) {
    let label = format!("Known fix for '{app_name}'");
    let narrowed = match reply {
        Ok(value) => narrow_known_fix(&value),
        Err(error) => {
            ctx.log_as(
                Prefix::Backend,
                Level::Warning,
                &format!(
                    "{label}: could not read launch overrides, ignoring.\n{}",
                    error.general
                ),
            );
            return (Vec::new(), None);
        }
    };
    match narrowed {
        Some(settled) => settled,
        None => {
            ctx.log_as(
                Prefix::Backend,
                Level::Warning,
                &format!("{label}: launch overrides came back in an unexpected shape, ignoring."),
            );
            (Vec::new(), None)
        }
    }
}

/// `narrow(reply)` of `knownFixLaunchReply.ts`.
fn narrow_known_fix(reply: &Value) -> Option<(Vec<String>, Option<String>)> {
    let object = reply.as_object()?;
    let launch_args: Vec<String> = object
        .get("launchArgs")?
        .as_array()?
        .iter()
        .map(|arg| arg.as_str().map(str::to_string))
        .collect::<Option<_>>()?;
    match object.get("exeOverride") {
        None | Some(Value::Null) => Some((launch_args, None)),
        Some(Value::String(exe)) if !exe.is_empty() => Some((launch_args, Some(exe.clone()))),
        Some(_) => None,
    }
}

/// Sets a bare flag once: an object key assigned twice keeps its first position.
fn set_flag(command: LegendaryCommand, key: &str) -> LegendaryCommand {
    if command.params.iter().any(|(k, _)| k == key) {
        command
    } else {
        command.flag(key)
    }
}

fn dialog_launch_aborted(ctx: &LegendaryCtx, message: &str) {
    show_dialog_box_modal_auto(ctx, &failure::launch_aborted_dialog(ctx, message));
}

/// `LegendaryGame.launch` behind the funnel's `launch` arm: the launch, with a throw out of it logged and answered `false`.
pub async fn launch(
    ctx: &LegendaryCtx,
    steps: &dyn LaunchSteps,
    request: LaunchRequest,
) -> LaunchOutcome {
    let writer = GameLogWriter::from_hand_off(ctx.launch.log_sink.clone(), &request.log);
    let launched = match launch_inner(ctx, steps, &request, &writer).await {
        Ok(launched) => launched,
        Err(error) => {
            ctx.log_as(Prefix::Backend, Level::Error, &error.general);
            writer.error("An exception occurred when launching the game:");
            writer.error(&error.writer);
            false
        }
    };
    LaunchOutcome {
        launched,
        rotated: writer.rotation_claimed(),
    }
}

async fn launch_inner(
    ctx: &LegendaryCtx,
    steps: &dyn LaunchSteps,
    request: &LaunchRequest,
    writer: &GameLogWriter,
) -> Result<bool, LaunchError> {
    let app_name = request.app_name.as_str();

    let first = get_game_info(ctx, app_name)?;
    let stored = steps.game_settings(app_name);
    let key = engine_key_for(text_of(&first, "runner").unwrap_or_default(), app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);
    let game_info = get_game_info(ctx, app_name)?;
    let install_path = install_path_of(&game_info).map(str::to_string);

    let prepared = steps.prepare_launch(&settings, writer, &game_info).await?;
    if !prepared.success {
        writer.error(&format!(
            "Launch aborted: {}",
            prepared.failure_reason.as_deref().unwrap_or("undefined")
        ));
        dialog_launch_aborted(ctx, prepared.failure_reason.as_deref().unwrap_or_default());
        return Ok(false);
    }

    let language = match settings.get("language") {
        Some(Value::String(language)) if !language.is_empty() => language.clone(),
        _ => global_language(ctx),
    };

    // The environment: the process's own, then each launcher source, a later one winning. What the run is handed is
    // what the launcher added (the process's own variables reach the child through the host).
    let mut process_env: Vec<(String, String)> = request
        .host
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut added: Vec<(String, String)> = Vec::new();
    for more in [
        steps.wrapper_env(app_name).await?,
        steps.env(&settings, install_path.as_deref()).await?,
        steps.known_fix_env(app_name).await?,
    ] {
        merge(&mut process_env, more.clone());
        merge(&mut added, more);
    }

    // Use the wrapper EXE to launch games.
    // The bundled stand-in for the Epic launcher: `fakeEpicExePath` is the same file on every platform.
    let fake_exe = ctx.launch.info.paths.public_dir.as_ref().map(|dir| {
        dir.join("bin")
            .join("x64")
            .join("win32")
            .join("EpicGamesLauncher.exe")
    });
    let switched_on = fake_exe_switched_on(
        process_env
            .iter()
            .find(|(k, _)| k == "USE_FAKE_EPIC_EXE")
            .map(|(_, v)| v.as_str()),
    );
    if let Some(fake_exe) = fake_exe.filter(|path| switched_on && path.exists()) {
        let fake_exe_text = fake_exe.to_string_lossy().into_owned();
        if ctx.platform == Platform::Windows {
            upsert(
                &mut process_env,
                "LEGENDARY_WRAPPER_EXE".into(),
                fake_exe_text.clone(),
            );
            upsert(&mut added, "LEGENDARY_WRAPPER_EXE".into(), fake_exe_text);
        } else {
            // On Linux and macOS the fake exe is copied into the prefix, to avoid permission issues.
            let win_path = "C:\\windows\\command\\EpicGamesLauncher.exe";
            let in_prefix = steps.wine_path(win_path, &settings).await?;
            if !std::path::Path::new(&in_prefix).exists() {
                std::fs::copy(&fake_exe, &in_prefix)
                    .map_err(|e| copy_error(&e, &fake_exe_text, &in_prefix))?;
            }
            upsert(
                &mut process_env,
                "LEGENDARY_WRAPPER_EXE".into(),
                win_path.into(),
            );
            upsert(&mut added, "LEGENDARY_WRAPPER_EXE".into(), win_path.into());
        }
    }

    let wrappers = steps
        .wrappers(
            &settings,
            prepared.mango_hud_command.as_deref(),
            prepared.game_mode_bin.as_deref(),
            prepared.game_scope_command.as_deref(),
        )
        .await?;
    let wrapper_text = shlex_join(wrappers.iter().map(String::as_str));

    let mut wine_flags = if wrappers.is_empty() {
        WineFlags::default()
    } else {
        WineFlags(vec![("--wrapper", Some(wrapper_text.clone()))])
    };

    // `isNative()` reads the entry once more.
    let native_info = get_game_info(ctx, app_name)?;
    if !is_native_of(ctx, &native_info) {
        // -> We're using Wine/Proton on Linux or CX on Mac
        let wine = steps.prepare_wine_launch(app_name, writer).await?;
        if !wine.success {
            writer.error(&format!(
                "Launch aborted: {}",
                wine.failure_reason.as_deref().unwrap_or("undefined")
            ));
            if let Some(reason) = wine.failure_reason.as_deref().filter(|r| !r.is_empty()) {
                dialog_launch_aborted(ctx, reason);
            }
            return Ok(false);
        }
        merge(&mut added, wine.env_vars);

        if steps.umu_supported(&settings) {
            let umu_id = match steps.umu_id(app_name).await {
                Ok(id) => id,
                Err(error) => {
                    ctx.log_as(
                        Prefix::Backend,
                        Level::Warning,
                        &format!(
                            "umu id lookup for {app_name} failed, launching without GAMEID: {}",
                            error.general
                        ),
                    );
                    None
                }
            };
            if let Some(id) = umu_id.filter(|id| !id.is_empty()) {
                upsert(&mut added, "GAMEID".into(), id);
            }
        }

        wine_flags = steps.wine_flags(&settings, &wrapper_text)?;
    }

    let launch_arguments = request.launch_arguments.as_ref();
    let app_name_to_launch = match launch_arguments {
        Some(arguments) if arguments.kind.as_deref() == Some("dlc") => arguments
            .dlc_app_name
            .clone()
            .unwrap_or_else(|| app_name.to_string()),
        _ => app_name.to_string(),
    };
    let launch_argument_args = launch_arguments
        .filter(|arguments| matches!(arguments.kind.as_deref(), None | Some("basic")))
        .and_then(|arguments| arguments.parameters.clone());

    // Known-fix launchArgs / exeOverride (quick 261029-mbl).
    let reply = steps
        .known_fix_launch_overrides(app_name, install_path.as_deref())
        .await;
    let (known_fix_args, known_fix_exe) = settle_known_fix(ctx, app_name, reply);

    let launcher_args = settings
        .get("launcherArgs")
        .and_then(Value::as_str)
        .filter(|a| !a.is_empty());
    let extra = [launch_argument_args.as_deref(), launcher_args]
        .into_iter()
        .flatten()
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let game_arguments: Vec<String> = known_fix_args
        .iter()
        .chain(request.args.iter())
        .cloned()
        .collect();

    let mut command = LegendaryCommand::launch(&app_name_to_launch).with_extra_arguments(&extra);
    if !game_arguments.is_empty() {
        command = command.with_game_arguments(game_arguments);
    }
    for (flag, value) in wine_flags.0 {
        command = match value {
            Some(value) => command.text(flag, &value),
            None => command.flag(flag),
        };
    }
    if request.skip_version_check {
        command = set_flag(command, "--skip-version-check");
    }
    if !language.is_empty() {
        command = command.text("--language", &language);
    }
    let target_exe = settings
        .get("targetExe")
        .filter(|v| js_truthy(v))
        .and_then(Value::as_str);
    let rooted = |path: &str| -> Result<(), LaunchError> {
        if is_rooted(path) {
            Ok(())
        } else {
            Err(LaunchError::new("Error: Path is not valid"))
        }
    };
    let mut override_exe: Option<&str> = None;
    match launch_arguments {
        Some(arguments) if arguments.kind.as_deref() == Some("altExe") => {
            // An empty executable is no `--override-exe`: the TS builder dropped the falsy value (91.1-13).
            if let Some(executable) = arguments.executable.as_deref().filter(|e| !e.is_empty()) {
                override_exe = Some(executable);
            }
        }
        _ => {
            if let Some(target) = target_exe {
                rooted(target)?;
                override_exe = Some(target);
            } else if let Some(exe) = known_fix_exe.as_deref() {
                rooted(exe)?;
                override_exe = Some(exe);
            }
        }
    }
    if let Some(exe) = override_exe {
        command = command.text("--override-exe", exe);
    }
    // legendary joins the executable to the game's folder, as `Path::join` does (a rooted one stands alone).
    let game_program = override_exe
        .or_else(|| {
            game_info["install"]["executable"]
                .as_str()
                .filter(|e| !e.is_empty())
        })
        .map(|exe| std::path::Path::new(install_path.as_deref().unwrap_or_default()).join(exe));
    if prepared.offline_mode {
        command = set_flag(command, "--offline");
    }
    if request.no_gui {
        command = set_flag(command, "--skip-version-check");
    }
    if js_truthy(game_info.get("isEAManaged").unwrap_or(&Value::Null)) {
        command = set_flag(command, "--origin");
    }
    if js_truthy(game_info.get("isUbisoftManaged").unwrap_or(&Value::Null)) {
        command = set_flag(command, "--ubisoft");
    }

    // The Godot default (`gamelib_knownfix::godot`), once the program that runs is known.
    gamelib_knownfix::godot::apply_launch_default(
        &ctx.launch.knownfix,
        app_name,
        gamelib_knownfix::types::Runner::Legendary,
        &settings,
        game_program.as_deref(),
    )
    .await;

    send_game_status(ctx, app_name, "playing");

    // The capture is bounded and its text is never logged (quick 261111-8b5).
    let capture = LaunchOutputCapture::new();
    let sink: Arc<dyn OutputSink> = capture.clone();
    let title = text_of(&game_info, "title").unwrap_or_default().to_string();
    let verbose = settings.get("verboseLogs").is_some_and(js_truthy);
    let log_targets = if verbose {
        writer.hand_off().into_iter().collect()
    } else {
        Vec::new()
    };
    let result = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Launching {title}")),
            log_targets,
            observe: true,
            skip_error_handler: false,
            env: added,
            wrappers,
            // D-05: the game outlives GameLib's helpers, so it is a Game-class process.
            spawn_class: SpawnClassArg::Game,
            // A game runs until the user ends it; only the long reads are bounded for silence (D-51).
            idle_timeout: None,
            game_program,
        },
        &request.host,
        sink,
    )
    .await
    .map_err(|error| LaunchError::new(format!("Error: {}", error.text())))?;

    let errored = result.error.is_some();
    if let Some(kind) =
        classify_launch_failure(&capture.text(), errored, result.abort.unwrap_or(false))
    {
        writer.error(&format!(
            "Launch failed: Epic sign-in failed ( {} )",
            kind.as_str()
        ));
        show_dialog_box_modal_auto(ctx, &launch_failure_dialog(ctx, kind, &title));
    }

    Ok(!errored)
}

/// The runner a launch's known-fix and umu calls name.
pub const RUNNER: Runner = Runner::Legendary;

// ---------------------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------------------

/// The shared shutdown ([`wine_shutdown`]) over this launch's steps.
struct StepsShutdown<'a> {
    ctx: &'a LegendaryCtx,
    steps: &'a dyn LaunchSteps,
}

impl WineShutdownSteps for StepsShutdown<'_> {
    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> ShutdownFuture<'a, bool> {
        self.steps.kill_bottle_wineserver(bottle, wineserver)
    }

    fn spawn_wineserver<'a>(
        &'a self,
        wineserver: &'a str,
        wine_prefix: &'a str,
    ) -> ShutdownFuture<'a, bool> {
        self.steps.spawn_wineserver(wineserver, wine_prefix)
    }

    fn run_wine_helper<'a>(
        &'a self,
        settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> ShutdownFuture<'a, ()> {
        self.steps
            .run_shutdown_helper(settings, command_parts, proton_verb)
    }

    fn warn(&self, message: &str) {
        self.ctx
            .launch
            .log_sink
            .general(Prefix::Backend, Level::Warning, message);
    }
}

/// The wine half of `LegendaryGame.stop`: the shared shutdown over the game's launch settings (the stored settings with the
/// running launch's engine overlaid). The caller asks it only for a game that is not native.
pub async fn shutdown_game_wine(ctx: &LegendaryCtx, steps: &dyn LaunchSteps, app_name: &str) {
    let stored = steps.game_settings(app_name);
    let key = engine_key_for("legendary", app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);
    wine_shutdown::shutdown_wine(&StepsShutdown { ctx, steps }, &settings).await;
}

#[cfg(test)]
mod copy_error_tests {
    use super::copy_error;
    use std::io::{Error, ErrorKind};

    fn words(error: &Error) -> String {
        format!("{:?}", copy_error(error, "/a", "/b"))
    }

    /// Windows words a missing folder as `ERROR_PATH_NOT_FOUND` (3), which carries no errno 2: the kind is what
    /// names it, so a kind with no raw number (or a foreign one) still reads as Node's `ENOENT`.
    #[test]
    fn a_not_found_kind_is_enoent_whatever_the_raw_number() {
        assert!(words(&Error::from(ErrorKind::NotFound)).contains("ENOENT"));
        assert!(words(&Error::from(ErrorKind::NotFound)).contains("\\\"errno\\\": -2"));
        assert!(words(&Error::new(ErrorKind::NotFound, "gone")).contains("ENOENT"));
        assert!(words(&Error::from(ErrorKind::PermissionDenied)).contains("EACCES"));
        assert!(words(&Error::from(ErrorKind::AlreadyExists)).contains("EEXIST"));
        assert!(words(&Error::from(ErrorKind::Other)).contains("EIO"));
    }
}
