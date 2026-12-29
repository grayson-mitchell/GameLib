//! The launcher steps one GOG launch goes through (`launch/steps.rs` of the legendary crate, copied: this crate has no
//! legendary dependency, 92-24 Decision 1), the game's own launch log writer, and the production steps over the
//! `gamelib-launch`, `gamelib-wine`, `gamelib-knownfix` and `gamelib-info` functions.
//!
//! The steps are a trait ([`LaunchSteps`]), as the TS `deps.launcher` was: production is [`GamelibLaunchSteps`] and the
//! goldens replay through a scripted implementation that answers what the TS rig scripted and records each call.
//!
//! The prepare step of a wine launch keeps the TS order of `launchAdapters.ts:218-300`: the begin half, then, only when
//! the prefix or bottle gained this game, the store's own hook ([`prefix_updated_hook`]: 92-16's `setup::setup`, then the
//! `launching` status), then the finish half.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::paths::LogTarget;
use gamelib_engine::config::{game_settings, global_settings};
use gamelib_engine::jsutil::js_truthy;
use gamelib_info::umu::UmuArgs;
use gamelib_knownfix::launch::read_launch_overrides;
use gamelib_knownfix::types::Runner;
use gamelib_launch::builders::env::setup_env_vars;
use gamelib_launch::builders::known_fix_env::known_fix_env;
use gamelib_launch::builders::wine_flags::{get_wine_flags_array, WineFlagsError};
use gamelib_launch::builders::wrappers::{setup_wrapper_env_vars, setup_wrappers, WrapperVariable};
use gamelib_launch::funnel::log::stringify_log_value;
use gamelib_launch::prepare::deps::CtxPrepareDeps;
use gamelib_launch::prepare::installed_games::{MarkedLaunch, PendingMark};
use gamelib_launch::prepare::launch::{prepare_launch, LogEntry, PrepareHost, PrepareLaunchArgs};
use gamelib_launch::prepare::wine_begin::{prepare_wine_begin, BeginEntry, PrepareWineBeginArgs};
use gamelib_launch::prepare::wine_finish::{prepare_wine_finish, PrepareWineFinishArgs};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::error_handler::ask_force_uninstall;
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, NullSink};
use gamelib_launch::runner::wine_path::{wine_path, VariantArg, WinePathArgs};
use gamelib_launch::runner::RunnerName;
use gamelib_launch::wine_shutdown::{kill_crossover_bottle_wineserver, spawn_wineserver_kill};
use gamelib_log::frame::target_of;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_wine::tools::ToolsHost;
use gamelib_wine::wine_cmd::command::{run_wine_command, umu_supported, WineCommandArgs};
use gamelib_wine::wine_cmd::env::{GameSettingsView, SetupEnvView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

use crate::ctx::{GogCtx, Platform};
use crate::elevation::{ElevatedSpawn, SpawnAsyncElevation};
use crate::game::send_game_status;
use crate::library::reads::game_info_or_stub;
use crate::runner::SeamFuture;
use crate::setup::{
    setup_in_launch, GamelibSetupSteps, SetupError, SetupGameInfo, SetupRequest, SetupSteps,
};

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
}

/// What `prepareWineLaunch` answers: the wine launch's environment, or why it did not go on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinePrepareResult {
    pub success: bool,
    pub failure_reason: Option<String>,
    pub env_vars: Vec<(String, String)>,
}

/// One `runWineCommand` of the REDmod deploy (`commandRunner.runWineCommand`'s arguments, as the TS rig recorded them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WineCommandRequest {
    pub command_parts: Vec<String>,
    pub game_settings: Value,
    pub game_install_path: Option<String>,
    pub wait: bool,
    pub start_folder: Option<String>,
}

/// What a command a launch ran printed (the TS `{ stdout, stderr, code? }`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

/// The launcher steps one launch goes through. Every method is one TS `deps.launcher` or `deps.commandRunner` call; an
/// `Err` is a throw out of it.
pub trait LaunchSteps: Send + Sync {
    /// `game.getSettings()`: the game's stored settings.
    fn game_settings(&self, app_name: &str) -> Value;

    /// `launchSettingsFor`: the stored settings with the running launch's engine overlaid (`key` is the game's engine key).
    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value;

    /// `askForceUninstall`: the folder-missing prompt, which removes the record on "Yes".
    fn ask_force_uninstall<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, ()>;

    /// `launcher.prepareLaunch(gameSettings, logWriter, gameInfo)`.
    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>>;

    /// `launcher.setupWrapperEnvVars({ appName, appRunner: 'gog' })`.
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

    /// `launcher.getKnownFixesEnvVariables(appName, 'gog')`.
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

    /// `isUmuSupported(deps, gameSettings)`.
    fn umu_supported(&self, settings: &Value) -> bool;

    /// `resolveLaunchUmuId(deps, appName, 'gog')`: the id, or `None` for no match.
    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>>;

    /// `getWineFlagsArray(deps, gameSettings, wrapper)`: the argv fragment. A wine, toolkit or crossover bin that is not an
    /// absolute path is the throw of the TS `Path.parse`, so a launch error.
    fn wine_flags(&self, settings: &Value, wrapper: &str) -> Result<Vec<String>, LaunchError>;

    /// `readKnownFixLaunchOverrides(...)`: the reply as it came, which the launch narrows.
    fn known_fix_launch_overrides<'a>(
        &'a self,
        app_name: &'a str,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Value, LaunchError>>;

    /// `commandRunner.getWinePath({ path, variant: 'win', gameSettings })`.
    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, LaunchError>>;

    /// `commandRunner.runWineCommand(...)`.
    fn run_wine_command<'a>(
        &'a self,
        request: WineCommandRequest,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>>;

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

    /// `deps.spawnAsync(bin, args, { cwd })`: the Windows REDmod deploy.
    fn spawn_command<'a>(
        &'a self,
        bin: &'a str,
        args: &'a [String],
        cwd: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>>;
}

/// The error a `WineFlagsError` is: the TS `Path.parse` threw `Path is not valid`, and the bin it named stays out of the
/// general log.
pub fn wine_flags_error(error: WineFlagsError) -> LaunchError {
    match error {
        WineFlagsError::PathNotValid(_) => LaunchError::new("Error: Path is not valid"),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The game's own launch log
// ---------------------------------------------------------------------------------------------------------

struct WriterState {
    disabled: bool,
    rotate_pending: bool,
    claimed: bool,
}

/// One game's launch log, as the manager's `launch()` writes it (`gameLogWriterFromHandOff`, `targetWriter.ts`). The funnel
/// owns the file: it hands the manager a target, the writer's switch and whether the rotation is still owed. The rules:
///
/// - a disabled writer sends nothing, and never rotates;
/// - the first accepted entry carries the rotation (`rotate: true`), claimed before the entry is built, and the writer
///   remembers it claimed (`rotationClaimed`), so the funnel never rotates a log the manager already rotated;
/// - handing the writer to a runner call (`handOff()`) claims the rotation the same way, because the runner's own first
///   line then carries it;
/// - a target the log writer would refuse sends nothing at all.
///
/// Cloning shares the same writer.
#[derive(Clone)]
pub struct GameLogWriter {
    sink: Arc<dyn LaunchLogSink>,
    hand_off: LogHandOff,
    resolved: Option<LogTarget>,
    state: Arc<Mutex<WriterState>>,
}

fn locked(state: &Mutex<WriterState>) -> MutexGuard<'_, WriterState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl GameLogWriter {
    /// `gameLogWriterFromHandOff(log)`.
    pub fn from_hand_off(sink: Arc<dyn LaunchLogSink>, hand_off: &LogHandOff) -> GameLogWriter {
        GameLogWriter {
            sink,
            hand_off: hand_off.clone(),
            resolved: target_of(hand_off.target.clone()).ok(),
            state: Arc::new(Mutex::new(WriterState {
                disabled: hand_off.disabled,
                rotate_pending: hand_off.rotate,
                claimed: false,
            })),
        }
    }

    /// The `LogFrameTarget` wire shape of the writer's target: what a launcher step is told the log is.
    pub fn target_value(&self) -> Value {
        let target = &self.hand_off.target;
        json!({
            "kind": target.kind,
            "appName": target.app_name,
            "runner": target.runner,
            "type": target.log_type,
        })
    }

    /// `rotationClaimed`: whether this writer took the rotation (its first entry, or a hand-off to a run).
    pub fn rotation_claimed(&self) -> bool {
        locked(&self.state).claimed
    }

    fn claim_rotate(state: &mut WriterState) -> bool {
        let rotate = std::mem::take(&mut state.rotate_pending);
        if rotate {
            state.claimed = true;
        }
        rotate
    }

    /// `handOff()`: the writer as a runner call takes it. `None` for a writer the log writer would refuse.
    pub fn hand_off(&self) -> Option<LogHandOff> {
        self.resolved.as_ref()?;
        let mut state = locked(&self.state);
        let disabled = state.disabled;
        let rotate = if disabled {
            false
        } else {
            Self::claim_rotate(&mut state)
        };
        Some(LogHandOff {
            target: self.hand_off.target.clone(),
            disabled,
            rotate,
        })
    }

    fn submit(&self, build: impl FnOnce(u64, i32) -> Entry) {
        let Some(target) = &self.resolved else {
            return;
        };
        let rotate = {
            let mut state = locked(&self.state);
            if state.disabled {
                return;
            }
            Self::claim_rotate(&mut state)
        };
        let (ts, tz) = self.sink.stamp();
        self.sink.submit(vec![TargetBatch {
            target: target.clone(),
            rotate,
            entries: vec![build(ts, tz)],
        }]);
    }

    fn write(&self, level: Level, text: &str) {
        self.submit(|ts, tz| Entry::Line {
            ts,
            tz,
            level,
            prefix: Prefix::General,
            msg: text.to_string(),
        });
    }

    /// `logWriter.logInfo(text)`.
    pub fn info(&self, text: &str) {
        self.write(Level::Info, text);
    }

    /// `logWriter.logError(text)`.
    pub fn error(&self, text: &str) {
        self.write(Level::Error, text);
    }

    /// `logWriter.writeString(text)`: the text as it is, with no stamp.
    pub fn raw(&self, text: &str) {
        self.submit(|_, _| Entry::Raw(text.to_string()));
    }

    /// One entry of a prepare step's log (`writeLaunchLog`): the writer method named by `level`, called with the entry's
    /// first part, which is the only argument the TS passed on.
    pub fn write_entry(&self, level: &str, parts: &[Value]) {
        let level = match level {
            "warning" => Level::Warning,
            "error" => Level::Error,
            "debug" => Level::Debug,
            _ => Level::Info,
        };
        let text = parts
            .first()
            .map_or_else(|| "undefined".to_string(), stringify_log_value);
        self.write(level, &text);
    }
}

// ---------------------------------------------------------------------------------------------------------
// The store's prepare hook
// ---------------------------------------------------------------------------------------------------------

/// The line `prepareWineLaunch` logs when the prefix or bottle gained this game. The TS line named the folder; the general
/// log names no path (Prohibition 1), so this one carries the kind only.
pub fn log_prefix_updated(ctx: &GogCtx, crossover_bottle: bool) {
    ctx.launch.log_sink.general(
        Prefix::Backend,
        Level::Info,
        if crossover_bottle {
            "Updated CrossOver bottle"
        } else {
            "Created/Updated Wineprefix"
        },
    );
}

/// The gog `launchHooks.prepareLaunch` (`storeManagers/index.ts:58-65`): the setup instructions of the game (92-16), then the
/// `launching` status. The setup runs through the ports it is handed, so a test scripts them.
///
/// It runs on `launch_settings`, the engine overlay this launch selected ([`setup_in_launch`], G-92.2-2).
/// `updated_folder` is the prefix or bottle whose `installed_games` just gained the game: `prepare_wine_begin` marked it
/// before this ran, and a mark that outlives a failed setup makes every later launch skip the setup. What the setup did
/// decides the mark ([`PendingMark`]) and the launch (CR-02, WR-27):
///
/// - The setup succeeded: the mark is kept, an earlier failure is forgotten and the launch continues.
/// - It failed with an error no retry can cure ([`SetupError::retry_can_cure`]): the mark is kept, one warning names the
///   category and the launch continues to the game.
/// - It failed with an error a retry can cure, the first time this session for this game and folder: the mark is taken back
///   and the launch fails with `Error: <category>`.
/// - The same, when that game and folder already failed this session: the mark is kept, the failure is forgotten, one
///   warning names the category and the launch continues to the game.
/// - This future was dropped mid-setup (GameLib quits): the mark is taken back on drop.
/// - The setup returned after shutdown began, whatever it answered: the mark is taken back, [`GogCtx::failed_setups`] is
///   neither read nor written and the answer passes through. The drop is not the only way a quit reaches this hook: a
///   Wine step ([`crate::setup::wine_step_answer`]) or a prefix check the quit cut short answers `Step`.
pub async fn prefix_updated_hook(
    ctx: &GogCtx,
    steps: &dyn SetupSteps,
    elevated: &dyn ElevatedSpawn,
    windows_paths: bool,
    app_name: &str,
    launch_settings: &Value,
    updated_folder: Option<&Path>,
) -> Result<(), LaunchError> {
    let info = game_info_or_stub(ctx, app_name).to_value();
    let request = SetupRequest {
        app_name: app_name.to_string(),
        game_info: serde_json::from_value::<SetupGameInfo>(info).ok(),
        install_info: None,
        install_redist: true,
        windows_paths,
    };
    let mark = PendingMark::new(updated_folder, app_name);
    let outcome = setup_in_launch(ctx, steps, elevated, request, launch_settings).await;
    let failed = |error: SetupError| LaunchError::new(format!("Error: {}", error.category()));
    if ctx.shutdown().token().is_cancelled() {
        mark.take_back_or_warn(ctx.launch.log_sink.as_ref(), Prefix::Gog);
        outcome.map_err(failed)?;
    } else {
        match outcome {
            Ok(_) => {
                mark.keep();
                if let Some(folder) = updated_folder {
                    ctx.failed_setups().forget(folder, app_name);
                }
            }
            Err(error) if !error.retry_can_cure() => {
                mark.keep();
                warn(
                    ctx,
                    &format!(
                        "Setup for {app_name} cannot finish ({}); launching without it",
                        error.category()
                    ),
                );
            }
            Err(error) => match updated_folder {
                Some(folder) if ctx.failed_setups().record_failure(folder, app_name) => {
                    ctx.failed_setups().forget(folder, app_name);
                    mark.keep();
                    warn(
                        ctx,
                        &format!(
                            "Setup for {app_name} failed again ({}); launching without it",
                            error.category()
                        ),
                    );
                }
                _ => {
                    mark.take_back_or_warn(ctx.launch.log_sink.as_ref(), Prefix::Gog);
                    return Err(failed(error));
                }
            },
        }
    }
    send_game_status(ctx, app_name, "launching");
    Ok(())
}

fn warn(ctx: &GogCtx, line: &str) {
    ctx.launch
        .log_sink
        .general(Prefix::Gog, Level::Warning, line);
}

// ---------------------------------------------------------------------------------------------------------
// The production steps
// ---------------------------------------------------------------------------------------------------------

/// The facts of the running process the shell read and hands the crate (it reads no environment variable of its own): the
/// runner's host (the process environment and `PATH`), the prepare step's host and the tool facts the wine finish step
/// runs the DXVK family under.
#[derive(Debug, Clone, Default)]
pub struct LaunchHosts {
    pub runner: RunnerHost,
    pub prepare: PrepareHost,
    pub tools: ToolsHost,
}

/// The production launcher steps.
pub struct GamelibLaunchSteps {
    ctx: GogCtx,
    hosts: LaunchHosts,
}

fn pairs(map: BTreeMap<String, String>) -> Vec<(String, String)> {
    map.into_iter().collect()
}

fn failed(category: impl std::fmt::Display) -> LaunchError {
    LaunchError::new(format!("Error: {category}"))
}

/// What the TS passed as `gameSettings` to a step that reads a few of its fields, as the wine crate reads them. A value that
/// is not the shape is a throw (the TS `GameSettings` was typed, so the shape is the manager's own).
fn settings_view(settings: &Value) -> Result<GameSettingsView, LaunchError> {
    serde_json::from_value(settings.clone())
        .map_err(|_| failed("the game's settings are not readable"))
}

impl GamelibLaunchSteps {
    pub fn new(ctx: GogCtx, hosts: LaunchHosts) -> GamelibLaunchSteps {
        GamelibLaunchSteps { ctx, hosts }
    }

    fn wine_host(&self) -> &WineHost {
        &self.hosts.prepare.wine
    }

    fn write_prepare_log(log: &GameLogWriter, entries: &[LogEntry]) {
        for entry in entries {
            log.write_entry(entry.level, &entry.parts);
        }
    }
}

impl LaunchSteps for GamelibLaunchSteps {
    fn game_settings(&self, app_name: &str) -> Value {
        Value::Object(game_settings(
            &self.ctx.launch.engine,
            &self.ctx.launch.engine.settings_facts,
            app_name,
        ))
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value {
        self.ctx.launch.engine.launch_settings.get_launch_settings(
            &self.ctx.launch.engine,
            key,
            stored,
        )
    }

    fn ask_force_uninstall<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, ()> {
        Box::pin(async move {
            let _ = ask_force_uninstall(&self.ctx.launch, RunnerName::Gog, app_name).await;
        })
    }

    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>> {
        Box::pin(async move {
            let install_path = game_info["install"]["install_path"].as_str();
            let args: PrepareLaunchArgs = serde_json::from_value(json!({
                "settings": settings,
                "runner": "gog",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "canRunOffline": game_info.get("canRunOffline").is_some_and(js_truthy),
                "thirdPartyManagedApp": game_info
                    .get("thirdPartyManagedApp")
                    .filter(|v| js_truthy(v)),
                "installPath": install_path,
                "isNative": crate::library::reads::is_native(
                    &self.ctx,
                    game_info["app_name"].as_str().unwrap_or_default(),
                ),
                "storeExpired": false,
                "namespace": game_info.get("namespace").filter(|v| v.is_string()),
            }))
            .map_err(|_| failed("prepareLaunch: the game's facts are not readable"))?;
            let deps = CtxPrepareDeps::new(&self.ctx.launch, self.wine_host())
                .with_tools(&self.hosts.tools);
            let reply = prepare_launch(&self.ctx.launch, &deps, args, &self.hosts.prepare)
                .await
                .map_err(|category| failed(format!("prepareLaunch: {category}")))?;
            Self::write_prepare_log(log, &reply.log);
            Ok(PrepareResult {
                success: reply.success,
                failure_reason: reply.failure_reason,
                mango_hud_command: reply.mango_hud_command,
                game_mode_bin: reply.game_mode_bin,
                game_scope_command: reply.game_scope_command,
            })
        })
    }

    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move { Ok(pairs(setup_wrapper_env_vars(app_name, Runner::Gog))) })
    }

    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            let view: SetupEnvView = serde_json::from_value(settings.clone())
                .map_err(|_| failed("the game's settings are not readable"))?;
            Ok(pairs(setup_env_vars(
                &self.ctx.launch,
                &view,
                install_path,
                self.wine_host(),
            )))
        })
    }

    fn known_fix_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            Ok(pairs(known_fix_env(
                &self.ctx.launch,
                app_name,
                Runner::Gog,
            )))
        })
    }

    fn wrappers<'a>(
        &'a self,
        settings: &'a Value,
        mango_hud_command: Option<&'a [String]>,
        game_mode_bin: Option<&'a str>,
        game_scope_command: Option<&'a [String]>,
    ) -> SeamFuture<'a, Result<Vec<String>, LaunchError>> {
        Box::pin(async move {
            let options: Option<Vec<WrapperVariable>> = match settings.get("wrapperOptions") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    serde_json::from_value(value.clone())
                        .map_err(|_| failed("the wrapper commands are not readable"))?,
                ),
            };
            setup_wrappers(
                options.as_deref(),
                mango_hud_command,
                game_mode_bin,
                game_scope_command,
            )
            .map_err(|error| failed(error.message()))
        })
    }

    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a GameLogWriter,
    ) -> SeamFuture<'a, Result<WinePrepareResult, LaunchError>> {
        Box::pin(async move {
            let ctx = &self.ctx;
            let game_info = game_info_or_stub(ctx, app_name).to_value();
            let stored = self.game_settings(app_name);
            let deps =
                CtxPrepareDeps::new(&ctx.launch, self.wine_host()).with_tools(&self.hosts.tools);

            let begin_args: PrepareWineBeginArgs = serde_json::from_value(json!({
                "runner": "gog",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "canRunOffline": game_info.get("canRunOffline").is_some_and(js_truthy),
                "folderName": game_info.get("folder_name").filter(|v| v.is_string()),
                "storedSettings": stored,
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
            let begin = prepare_wine_begin(&ctx.launch, &deps, begin_args, self.wine_host())
                .await
                .map_err(|category| failed(format!("prepareWineLaunch: {category}")))?;
            for entry in &begin.log {
                // GOG has no overlay check: a slot the begin half names is the Epic one, which nothing answers here.
                if let BeginEntry::Line(line) = entry {
                    log.write_entry(line.level, &line.parts);
                }
            }
            if !begin.success {
                return Ok(WinePrepareResult {
                    success: false,
                    failure_reason: begin.failure_reason,
                    env_vars: Vec::new(),
                });
            }
            let settings = begin
                .settings
                .ok_or_else(|| failed("prepareWineLaunch: the begin reply had no settings"))?;
            if begin.prefix_updated {
                log_prefix_updated(
                    ctx,
                    begin
                        .updated_folder
                        .as_ref()
                        .is_some_and(|f| f.crossover_bottle.is_some()),
                );
                prefix_updated_hook(
                    ctx,
                    &GamelibSetupSteps::new(ctx.clone(), &self.hosts.runner),
                    &SpawnAsyncElevation::new(ctx.launch.clone()),
                    ctx.platform == Platform::Windows,
                    app_name,
                    &settings,
                    begin.updated_folder.as_ref().map(|f| Path::new(&f.path)),
                )
                .await?;
            }

            let finish_args: PrepareWineFinishArgs = serde_json::from_value(json!({
                "runner": "gog",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "installPath": game_info["install"]["install_path"].as_str(),
                "folderName": game_info.get("folder_name").filter(|v| v.is_string()),
                "settings": settings,
                "storedSettings": stored,
                "prefixUpdated": begin.prefix_updated,
                "mergesTier1Env": true,
                "isGog": true,
                "cometSupport": global_settings(&ctx.launch.engine)
                    .get("experimentalFeatures")
                    .and_then(|f| f.get("cometSupport"))
                    .and_then(Value::as_bool),
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
            let marked = MarkedLaunch {
                folder: begin.updated_folder.as_ref().map(|f| Path::new(&f.path)),
                app_name,
                shutdown: &ctx.launch.engine.shutdown,
                log_sink: ctx.launch.log_sink.as_ref(),
                prefix: Prefix::Gog,
            };
            let finish = marked
                .run_fixes(prepare_wine_finish(
                    &ctx.launch,
                    &deps,
                    finish_args,
                    &self.hosts.tools,
                ))
                .await
                .map_err(|category| failed(format!("prepareWineLaunch: {category}")))?;
            Self::write_prepare_log(log, &finish.log);
            if !finish.success {
                return Ok(WinePrepareResult::default());
            }
            Ok(WinePrepareResult {
                success: true,
                failure_reason: None,
                env_vars: pairs(finish.env_vars),
            })
        })
    }

    fn umu_supported(&self, settings: &Value) -> bool {
        match settings_view(settings) {
            Ok(view) => umu_supported(&self.ctx.launch.wine, &view, self.wine_host()),
            Err(_) => false,
        }
    }

    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>> {
        Box::pin(async move {
            let answer = gamelib_info::umu::get(
                &self.ctx.launch.info,
                UmuArgs {
                    app_name: app_name.to_string(),
                    runner: "gog".to_string(),
                },
            )
            .await
            .map_err(failed)?;
            Ok(answer.as_str().map(str::to_string))
        })
    }

    fn wine_flags(&self, settings: &Value, wrapper: &str) -> Result<Vec<String>, LaunchError> {
        let view = settings_view(settings)?;
        get_wine_flags_array(&self.ctx.launch.wine, &view, self.wine_host(), wrapper)
            .map_err(wine_flags_error)
    }

    fn known_fix_launch_overrides<'a>(
        &'a self,
        app_name: &'a str,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Value, LaunchError>> {
        Box::pin(async move {
            let overrides = read_launch_overrides(
                &self.ctx.launch.knownfix,
                app_name,
                Runner::Gog,
                install_path,
            );
            let mut reply = serde_json::Map::new();
            reply.insert("launchArgs".into(), json!(overrides.launch_args));
            if let Some(exe) = overrides.exe_override {
                reply.insert("exeOverride".into(), Value::String(exe));
            }
            Ok(Value::Object(reply))
        })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, LaunchError>> {
        Box::pin(async move {
            let view = settings_view(settings)?;
            Ok(wine_path(
                &self.ctx.launch,
                WinePathArgs {
                    path: path.to_string(),
                    game_settings: view,
                    variant: VariantArg::Win,
                },
                self.wine_host(),
            )
            .await)
        })
    }

    fn run_shutdown_helper<'a>(
        &'a self,
        settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> SeamFuture<'a, ()> {
        Box::pin(async move {
            // Settings the wine crate cannot read run nothing: the shutdown is best effort.
            let Ok(view) = settings_view(settings) else {
                return;
            };
            let args = WineCommandArgs {
                game_settings: Some(view),
                command_parts,
                wait: true,
                proton_verb: Some(proton_verb.to_string()),
                ..WineCommandArgs::default()
            };
            run_wine_command(&self.ctx.launch.wine, args, self.wine_host()).await;
        })
    }

    fn spawn_wineserver<'a>(&'a self, bin: &'a str, wine_prefix: &'a str) -> SeamFuture<'a, bool> {
        Box::pin(spawn_wineserver_kill(&self.ctx.launch, bin, wine_prefix))
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(kill_crossover_bottle_wineserver(
            &self.ctx.launch,
            bottle,
            wineserver,
        ))
    }

    fn run_wine_command<'a>(
        &'a self,
        request: WineCommandRequest,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            let view = settings_view(&request.game_settings)?;
            let args = WineCommandArgs {
                game_settings: Some(view),
                command_parts: request.command_parts,
                wait: request.wait,
                game_install_path: request.game_install_path,
                start_folder: request.start_folder,
                ..WineCommandArgs::default()
            };
            let result = run_wine_command(&self.ctx.launch.wine, args, self.wine_host()).await;
            Ok(CommandOutput {
                stdout: result.stdout,
                stderr: result.stderr,
                code: result.code,
            })
        })
    }

    fn spawn_command<'a>(
        &'a self,
        bin: &'a str,
        args: &'a [String],
        cwd: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            let call = SpawnAsyncArgs {
                stream_id: String::new(),
                command: bin.to_string(),
                args: args.to_vec(),
                cwd: Some(cwd.to_string()),
                env: None,
                timeout_ms: None,
                windows_hide: false,
                observe: false,
            };
            let result = spawn_async(&self.ctx.launch, call, Arc::new(NullSink))
                .await
                .map_err(|_| failed("the REDmod deploy could not be started"))?;
            Ok(CommandOutput {
                stdout: result.stdout,
                stderr: result.stderr,
                code: result.code,
            })
        })
    }
}
