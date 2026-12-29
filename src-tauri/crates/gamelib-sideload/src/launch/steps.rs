//! The launcher steps one sideload launch goes through (`launch/steps.rs` of the GOG crate, copied: this crate has no GOG
//! dependency, RESEARCH H1), the game's own launch log writer, and the production steps over the `gamelib-launch`,
//! `gamelib-wine`, `gamelib-knownfix` and `gamelib-info` functions.
//!
//! The steps are a trait ([`LaunchSteps`]), as the TS `deps.launcher`, `deps.commandRunner` and `deps.spawnAsync` were:
//! production is [`GamelibLaunchSteps`], and the goldens replay through a scripted implementation that answers what the TS rig
//! scripted and records each call.
//!
//! **Where the spawns are.** The game itself is run by `run_game` (`call_runner`, a `SpawnClass::Game` child, D-17: the game
//! outlives GameLib's helpers) or, for a game under wine, by `run_wine_game` (`launch_wine_command`, the same class).
//! An Apple system app is the same `run_game` with its bundle (`call_runner_opening_app`: the game is `/usr/bin/open`). The two
//! helper spawns of `stop` (`wineserver -k`, `wineboot -k`) are `SpawnClass::Helper`, through the same crates. Nothing here
//! starts a process itself.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::paths::LogTarget;
use gamelib_engine::config::game_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_info::umu::UmuArgs;
use gamelib_knownfix::types::Runner;
use gamelib_launch::builders::env::setup_env_vars;
use gamelib_launch::builders::known_fix_env::known_fix_env;
use gamelib_launch::builders::wrappers::{setup_wrapper_env_vars, setup_wrappers, WrapperVariable};
use gamelib_launch::funnel::log::stringify_log_value;
use gamelib_launch::prepare::deps::CtxPrepareDeps;
use gamelib_launch::prepare::installed_games::MarkedLaunch;
use gamelib_launch::prepare::launch::{prepare_launch, LogEntry, PrepareHost, PrepareLaunchArgs};
use gamelib_launch::prepare::wine_begin::{prepare_wine_begin, BeginEntry, PrepareWineBeginArgs};
use gamelib_launch::prepare::wine_finish::{prepare_wine_finish, PrepareWineFinishArgs};
use gamelib_launch::raise::{start_install_raise, InstallRaiseArgs};
use gamelib_launch::runner::call_runner::SpawnClassArg;
use gamelib_launch::runner::call_runner::{
    call_runner, call_runner_opening_app, ExecResult, RunnerCallArgs, RunnerHost,
};
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, NullSink};
use gamelib_launch::runner::wine_command::{launch_wine_command, LaunchWineCommandArgs};
use gamelib_log::frame::target_of;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_wine::tools::ToolsHost;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs, WineCommandOptions};
use gamelib_wine::wine_cmd::env::{GameSettingsView, SetupEnvView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

pub use crate::ctx::PortFuture as SeamFuture;
use crate::ctx::SideloadCtx;

/// A launcher step that failed: what the TS threw. `general` is the line for `gamelib.log`; `writer` is the text the game's own
/// launch log gets (an `Error` is its text, a Node system error its JSON).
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

    /// What `fs.chmod` threw for `path`: Node's `ENOENT` for a name that is not there (the two logs word it differently, as
    /// `logError(exception)` wrote the system error's fields), the error's kind for anything else.
    pub fn chmod_failed(path: &str, error: &std::io::Error) -> LaunchError {
        if error.kind() == std::io::ErrorKind::NotFound {
            LaunchError {
                general: format!("Error: ENOENT: no such file or directory, chmod '{path}'"),
                writer: format!(
                    "{{\n  \"errno\": -2,\n  \"code\": \"ENOENT\",\n  \"syscall\": \"chmod\",\n  \"path\": {}\n}}",
                    Value::String(path.to_string())
                ),
            }
        } else {
            LaunchError::new(format!(
                "Error: EPERM: operation not permitted, chmod '{path}'"
            ))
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

/// What `prepareWineLaunch` answers that the launch reads: the known fixes' environment (the wine environment itself is built
/// by the wine command, so the TS read only this).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinePrepareResult {
    pub success: bool,
    pub failure_reason: Option<String>,
    pub known_fix_env: Vec<(String, String)>,
}

/// What a command a launch ran printed (the TS `{ stdout, stderr, code? }`), and whether a time limit ended it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
    pub timed_out: bool,
    /// The program could not be started at all (a wine run whose spawn the OS refused). A program that ran and ended with any
    /// exit code is not this. Set only by `run_wine_game`.
    pub spawn_failed: bool,
}

/// The `runWineCommand` of a game's launch (`wait: true`, `protonVerb: waitforexitandrun`, a `SpawnClass::Game` child).
pub struct WineGameRun<'a> {
    pub app_name: &'a str,
    pub command_parts: Vec<String>,
    /// The game's settings with the known fixes' environment merged in (`withKnownFixEnv`).
    pub settings: Value,
    pub start_folder: String,
    pub wrappers: &'a [String],
    pub log: &'a GameLogWriter,
}

/// The `runWineCommand` of `stop` (`wineboot -k`): a helper, waited for.
pub struct WineHelperRun<'a> {
    pub settings: &'a Value,
    pub command_parts: Vec<String>,
    pub proton_verb: &'static str,
}

/// The time `wineserver -k` is given, the shared shutdown's.
pub use gamelib_launch::wine_shutdown::WINESERVER_KILL_TIMEOUT_MS;

/// The launcher steps one launch goes through. Every method is one TS `deps.launcher`, `deps.commandRunner`, `deps.spawnAsync`
/// or `deps.windowRaiser` call; an `Err` is a throw out of it.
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

    /// `launcher.setupWrapperEnvVars({ appName, appRunner: 'sideload' })`.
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

    /// `launcher.getKnownFixesEnvVariables(appName, 'sideload')`.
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

    /// `launcher.prepareWineLaunch(game, logWriter, { mergesTier1Env: false })`.
    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a GameLogWriter,
    ) -> SeamFuture<'a, Result<WinePrepareResult, LaunchError>>;

    /// `resolveLaunchUmuId(deps, appName, 'sideload')`: the id, or `None` for no match.
    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>>;

    /// The program file is certainly not there (delta `sideload-launch-checks-the-program-is-there`): `path` is absolute and
    /// reading its metadata says "not found". A path that is not absolute, and a file whose presence cannot be read (a permission
    /// error, a folder in its way), are not missing: the launch goes on.
    fn program_missing(&self, path: &str) -> bool;

    /// The real path of `path`, links resolved: what tells an Apple system app from any other program. `None` for a path that
    /// is not absolute or does not resolve.
    fn real_path(&self, path: &str) -> Option<PathBuf>;

    /// `access(path, X_OK)` succeeded.
    fn is_executable(&self, path: &str) -> bool;

    /// `chmod(path, 0o775)`.
    fn make_executable(&self, path: &str) -> Result<(), LaunchError>;

    /// Raises the window of whatever Windows process runs from `install_path` (the folder of the game's executable): fired,
    /// never waited for (the wine command resolves only at game exit).
    fn raise_window(&self, context: &str, install_path: &str);

    /// `commandRunner.callRunner`: the native game, a `SpawnClass::Game` child. It never fails: a failure is the result's
    /// `error`, which the launch reads (delta `sideload-launch-reads-the-run-result`). `app_bundle` is the app the run has macOS
    /// start, when `args` runs `open` for one: a kill of the run ends it too.
    fn run_game<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        app_bundle: Option<PathBuf>,
    ) -> SeamFuture<'a, ExecResult>;

    /// `commandRunner.runWineCommand` for the launch.
    fn run_wine_game<'a>(
        &'a self,
        run: WineGameRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>>;

    /// `commandRunner.runWineCommand` for `shutdownWine`'s `wineboot -k`.
    fn run_wine_helper<'a>(
        &'a self,
        run: WineHelperRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>>;

    /// `trackedKill({ runner, key })`. An `Err` is the rejection's text, which `stop` logs and goes on from.
    fn tracked_kill<'a>(
        &'a self,
        runner: &'a str,
        key: &'a str,
    ) -> SeamFuture<'a, Result<(), String>>;

    /// `spawnAsync(wineserver, ['-k'], { env: { WINEPREFIX }, timeout: 15000 })`.
    fn spawn_wineserver<'a>(
        &'a self,
        bin: &'a str,
        wine_prefix: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>>;

    /// `killBottleWineServerWith`: whether the bottle's wineserver ran to an exit.
    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool>;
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
/// - handing the writer to a runner call (`hand_off()`) claims the rotation the same way, because the runner's own first line
///   then carries it;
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

    /// `logWriter.logWarning(text)`.
    pub fn warning(&self, text: &str) {
        self.write(Level::Warning, text);
    }

    /// `logWriter.logError(text)`.
    pub fn error(&self, text: &str) {
        self.write(Level::Error, text);
    }

    /// One entry of a prepare step's log (`writeLaunchLog`): the writer method named by `level`, called with the entry's first
    /// part, which is the only argument the TS passed on.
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
// The production steps
// ---------------------------------------------------------------------------------------------------------

/// The facts of the running process the shell read and hands the crate (it reads no environment variable of its own): the
/// runner's host (the process environment and `PATH`), the prepare step's host and the tool facts the wine finish step runs
/// the DXVK family under.
#[derive(Debug, Clone, Default)]
pub struct LaunchHosts {
    pub runner: RunnerHost,
    pub prepare: PrepareHost,
    pub tools: ToolsHost,
}

/// The production launcher steps.
pub struct GamelibLaunchSteps {
    ctx: SideloadCtx,
    hosts: LaunchHosts,
}

fn pairs(map: BTreeMap<String, String>) -> Vec<(String, String)> {
    map.into_iter().collect()
}

fn failed(category: impl std::fmt::Display) -> LaunchError {
    LaunchError::new(format!("Error: {category}"))
}

/// What the TS passed as `gameSettings` to a step that reads a few of its fields, as the wine crate reads them.
fn settings_view(settings: &Value) -> Result<GameSettingsView, LaunchError> {
    serde_json::from_value(settings.clone())
        .map_err(|_| failed("the game's settings are not readable"))
}

fn output_of(stdout: String, stderr: String, code: Option<i32>) -> CommandOutput {
    CommandOutput {
        stdout,
        stderr,
        code,
        timed_out: false,
        spawn_failed: false,
    }
}

impl GamelibLaunchSteps {
    pub fn new(ctx: SideloadCtx, hosts: LaunchHosts) -> GamelibLaunchSteps {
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

    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>> {
        Box::pin(async move {
            let app_name = game_info["app_name"].as_str().unwrap_or_default();
            // The install folder of a sideload is its folder name (it has no `install_path`).
            let install_path = game_info["install"]["install_path"]
                .as_str()
                .or_else(|| game_info["folder_name"].as_str());
            let native = crate::launch::is_native(&self.ctx, app_name).unwrap_or(false);
            let args: PrepareLaunchArgs = serde_json::from_value(json!({
                "settings": settings,
                "runner": "sideload",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "canRunOffline": game_info.get("canRunOffline").is_some_and(js_truthy),
                "installPath": install_path,
                "isNative": native,
                "storeExpired": false,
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
        Box::pin(async move { Ok(pairs(setup_wrapper_env_vars(app_name, Runner::Sideload))) })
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
                Runner::Sideload,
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
            let game_info = crate::library::game_info(ctx, app_name);
            let stored = self.game_settings(app_name);
            let deps =
                CtxPrepareDeps::new(&ctx.launch, self.wine_host()).with_tools(&self.hosts.tools);

            let begin_args: PrepareWineBeginArgs = serde_json::from_value(json!({
                "runner": "sideload",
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
                // A sideload has no overlay check: a slot the begin half names is the Epic one, which nothing answers here.
                if let BeginEntry::Line(line) = entry {
                    log.write_entry(line.level, &line.parts);
                }
            }
            if !begin.success {
                return Ok(WinePrepareResult {
                    success: false,
                    failure_reason: begin.failure_reason,
                    known_fix_env: Vec::new(),
                });
            }
            let settings = begin
                .settings
                .ok_or_else(|| failed("prepareWineLaunch: the begin reply had no settings"))?;
            if begin.prefix_updated {
                // The TS line named the folder; the general log names no path (Prohibition 1). A sideload has no store hook to
                // run (no setup instructions), so the line is all there is.
                ctx.log(
                    Prefix::Backend,
                    Level::Info,
                    if begin
                        .updated_folder
                        .as_ref()
                        .is_some_and(|f| f.crossover_bottle.is_some())
                    {
                        "Updated CrossOver bottle"
                    } else {
                        "Created/Updated Wineprefix"
                    },
                );
            }

            let finish_args: PrepareWineFinishArgs = serde_json::from_value(json!({
                "runner": "sideload",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "installPath": game_info["install"]["install_path"].as_str(),
                "folderName": game_info.get("folder_name").filter(|v| v.is_string()),
                "settings": settings,
                "storedSettings": stored,
                "prefixUpdated": begin.prefix_updated,
                // The sideload path does not merge tier-1 envVariables (unchanged).
                "mergesTier1Env": false,
                "isGog": false,
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
            let marked = MarkedLaunch {
                folder: begin.updated_folder.as_ref().map(|f| Path::new(&f.path)),
                app_name,
                shutdown: &ctx.launch.engine.shutdown,
                log_sink: ctx.launch.log_sink.as_ref(),
                prefix: Prefix::Backend,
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
                known_fix_env: pairs(finish.known_fix_env),
            })
        })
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
                    runner: "sideload".to_string(),
                },
            )
            .await
            .map_err(failed)?;
            Ok(answer.as_str().map(str::to_string))
        })
    }

    fn program_missing(&self, path: &str) -> bool {
        let path = Path::new(path);
        path.is_absolute()
            && matches!(
                std::fs::metadata(path),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound
            )
    }

    fn real_path(&self, path: &str) -> Option<PathBuf> {
        let path = Path::new(path);
        // A relative path would resolve against GameLib's own folder, not the game's.
        path.is_absolute()
            .then(|| std::fs::canonicalize(path).ok())
            .flatten()
    }

    fn is_executable(&self, path: &str) -> bool {
        // `access(path, X_OK)`: on Unix an execute bit on a file that is there, on Windows the file being there.
        match std::fs::metadata(path) {
            Ok(meta) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    meta.permissions().mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                {
                    let _ = meta;
                    true
                }
            }
            Err(_) => false,
        }
    }

    fn make_executable(&self, path: &str) -> Result<(), LaunchError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o775))
                .map_err(|error| LaunchError::chmod_failed(path, &error))
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Ok(())
        }
    }

    fn raise_window(&self, context: &str, install_path: &str) {
        // Fired and not waited for: the raise runs in a task of its own, which holds a shutdown registrant and is bounded.
        start_install_raise(
            &self.ctx.launch,
            InstallRaiseArgs {
                context: context.to_string(),
                install_path: install_path.to_string(),
            },
        );
    }

    fn run_game<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        app_bundle: Option<PathBuf>,
    ) -> SeamFuture<'a, ExecResult> {
        // A `SpawnClass::Game` child: `args.spawn_class` is `Game`, which `call_runner` spawns through the game spawner.
        let launch = &self.ctx.launch;
        let sink = Arc::new(NullSink);
        match app_bundle {
            Some(bundle) => Box::pin(call_runner_opening_app(launch, args, host, sink, bundle)),
            None => Box::pin(call_runner(launch, args, host, sink)),
        }
    }

    fn run_wine_game<'a>(
        &'a self,
        run: WineGameRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            let view = settings_view(&run.settings)?;
            let args = LaunchWineCommandArgs {
                stream_id: String::new(),
                game_settings: Some(view),
                command_parts: run.command_parts,
                wait: true,
                proton_verb: Some("waitforexitandrun".to_string()),
                install_folder_name: None,
                game_install_path: None,
                options: Some(WineCommandOptions {
                    env: BTreeMap::new(),
                    wrappers: run.wrappers.to_vec(),
                    track_key: Some(run.app_name.to_string()),
                }),
                start_folder: Some(run.start_folder),
                skip_prefix_check: false,
                ignore_logging: false,
                resolve_on_exit: false,
                log_targets: run.log.hand_off().into_iter().collect(),
                log_message_prefix: Some("Backend".to_string()),
                observe: false,
                // D-05: the game outlives GameLib's helpers.
                spawn_class: SpawnClassArg::Game,
            };
            let result =
                launch_wine_command(&self.ctx.launch, args, self.wine_host(), Arc::new(NullSink))
                    .await;
            Ok(CommandOutput {
                spawn_failed: result.spawn_failed,
                ..output_of(result.stdout, result.stderr, result.code)
            })
        })
    }

    fn run_wine_helper<'a>(
        &'a self,
        run: WineHelperRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            let view = settings_view(run.settings)?;
            let args = WineCommandArgs {
                game_settings: Some(view),
                command_parts: run.command_parts,
                wait: true,
                proton_verb: Some(run.proton_verb.to_string()),
                ..WineCommandArgs::default()
            };
            let result = run_wine_command(&self.ctx.launch.wine, args, self.wine_host()).await;
            Ok(output_of(result.stdout, result.stderr, result.code))
        })
    }

    fn tracked_kill<'a>(
        &'a self,
        runner: &'a str,
        key: &'a str,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.ctx
                .launch
                .registry
                .kill_tracked(self.ctx.shutdown(), Some(runner), Some(key))
                .await;
            Ok(())
        })
    }

    fn spawn_wineserver<'a>(
        &'a self,
        bin: &'a str,
        wine_prefix: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            let mut env = BTreeMap::new();
            env.insert("WINEPREFIX".to_string(), wine_prefix.to_string());
            let call = SpawnAsyncArgs {
                stream_id: String::new(),
                command: bin.to_string(),
                args: vec!["-k".to_string()],
                cwd: None,
                env: Some(env),
                timeout_ms: Some(WINESERVER_KILL_TIMEOUT_MS as f64),
                windows_hide: false,
                observe: false,
            };
            let result = spawn_async(&self.ctx.launch, call, Arc::new(NullSink))
                .await
                .map_err(|_| failed("wineserver could not be started"))?;
            Ok(CommandOutput {
                stdout: result.stdout,
                stderr: result.stderr,
                code: result.code,
                timed_out: result.timed_out,
                spawn_failed: false,
            })
        })
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            let root = crate::library::js_dirname(&crate::library::js_dirname(wineserver));
            let env = vec![
                ("CX_ROOT".to_string(), root),
                ("CX_BOTTLE".to_string(), bottle.to_string()),
            ];
            gamelib_engine::bottles::lifecycle::kill_bottle_wineserver(
                &self.ctx.launch.engine,
                bottle,
                wineserver,
                &env,
                Duration::from_millis(WINESERVER_KILL_TIMEOUT_MS),
            )
            .await
        })
    }
}
