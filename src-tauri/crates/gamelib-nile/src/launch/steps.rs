//! The launcher steps one nile launch goes through (`launch/steps.rs` of the GOG and sideload crates, copied: this crate has no
//! GOG or sideload dependency, 92.2-RESEARCH H1), the game's own launch log writer, and the production steps over the
//! `gamelib-launch`, `gamelib-wine`, `gamelib-knownfix` and `gamelib-info` functions.
//!
//! The steps are a trait ([`LaunchSteps`]), as the TS `deps.launcher`, `deps.commandRunner` and `deps.spawnAsync` were:
//! production is [`GamelibLaunchSteps`], and the goldens replay through a scripted implementation that answers what the TS rig
//! scripted and records each call.
//!
//! **Where the spawns are.** The game itself is run by `launch` through [`crate::runner::run_nile`] as a `SpawnClass::Game`
//! child (D-05, D-17: the game outlives GameLib's helpers); that call is not a step, because the context's [`NileRunner`]
//! seam is what a test replaces. The two helper spawns of `stop` (`wineserver -k`, `wineboot -k`) are `SpawnClass::Helper`,
//! through the same crates. Nothing here starts a process itself.
//!
//! The prepare step of a wine launch keeps the TS order of `launchAdapters.ts:218-300`: the begin half, then, only when the
//! prefix or bottle gained this game, the store's own hook ([`PrefixHook`]: nile's `setup`, which 92.2-18 ports), then the
//! finish half.
//!
//! [`NileRunner`]: crate::runner::NileRunner

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::paths::LogTarget;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{game_settings, global_settings, SettingsFacts};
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
use gamelib_launch::prepare::installed_games::{FailedSetups, PendingMark};
use gamelib_launch::prepare::launch::{prepare_launch, LogEntry, PrepareHost, PrepareLaunchArgs};
use gamelib_launch::prepare::wine_begin::{prepare_wine_begin, BeginEntry, PrepareWineBeginArgs};
use gamelib_launch::prepare::wine_finish::{prepare_wine_finish, PrepareWineFinishArgs};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, NullSink};
use gamelib_log::frame::target_of;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_wine::tools::ToolsHost;
use gamelib_wine::wine_cmd::command::{run_wine_command, umu_supported, WineCommandArgs};
use gamelib_wine::wine_cmd::env::{GameSettingsView, SetupEnvView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

use super::game_info;
use crate::ctx::{NileCtx, Platform};
pub use crate::runner::SeamFuture;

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

/// What a command a launch ran printed (the TS `{ stdout, stderr, code? }`), and whether a time limit ended it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
    pub timed_out: bool,
}

/// The `runWineCommand` of `stop` (`wineboot -k`): a helper, waited for.
pub struct WineHelperRun<'a> {
    pub settings: &'a Value,
    pub command_parts: Vec<String>,
    pub proton_verb: &'static str,
}

/// The time `wineserver -k` is given, the shared shutdown's.
pub use gamelib_launch::wine_shutdown::WINESERVER_KILL_TIMEOUT_MS;

/// The launcher steps one launch goes through. Every method is one TS `deps.launcher`, `deps.commandRunner` or
/// `deps.spawnAsync` call; an `Err` is a throw out of it.
pub trait LaunchSteps: Send + Sync {
    /// `game.getSettings()`: the game's stored settings.
    fn game_settings(&self, app_name: &str) -> Value;

    /// `launchSettingsFor`: the stored settings with the running launch's engine overlaid (`key` is the game's engine key). The
    /// TS reached the engine over an IPC channel whose answer could be malformed (the launch threw); the production step reads
    /// the registry in process and always answers, but the seam keeps the failure so the exception path is one path.
    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Result<Value, LaunchError>;

    /// `launcher.prepareLaunch(gameSettings, logWriter, gameInfo)`.
    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>>;

    /// `launcher.setupWrapperEnvVars({ appName, appRunner: 'nile' })`.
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

    /// `launcher.getKnownFixesEnvVariables(appName, 'nile')`.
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

    /// `resolveLaunchUmuId(deps, appName, 'nile')`: the id, or `None` for no match.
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

    /// `logWriter.logWarning(text)`.
    pub fn warning(&self, text: &str) {
        self.write(Level::Warning, text);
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
pub fn log_prefix_updated(ctx: &NileCtx, crossover_bottle: bool) {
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

/// The nile `launchHooks.prepareLaunch` (`storeManagers/index.ts`, `nileSetup`): what the store runs when the prefix or bottle
/// gained this game. nile's setup (the redistributables and the Windows post-install programs) is ported by 92.2-18, so this
/// crate holds the seam and the shell fills it ([`GamelibLaunchSteps::with_prefix_hook`]); a launch with none runs nothing
/// there, as a launch whose prefix did not change.
///
/// `launch_settings` are the settings of the engine this launch selected: the hook's setup runs on them and asks for no engine
/// of its own (G-92.2-2).
///
/// An `Err` is a setup that did not finish, whatever the reason, off Windows a PostInstall program that failed among them
/// (WR-27): the next Play runs it again, once per session, and a second failure launches the game without it. A quit takes
/// the mark back whether it drops the launch or the hook returns after shutdown began ([`run_prefix_hook`]).
pub trait PrefixHook: Send + Sync {
    fn run<'a>(
        &'a self,
        app_name: &'a str,
        launch_settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), LaunchError>>;
}

/// Runs the store's prepare hook and settles the mark `prepare_wine_begin` wrote into the folder's `installed_games` before
/// the hook ran. A mark that outlives a setup that failed or was cut short makes every later Play skip that setup (G-92.2-2,
/// WR-27).
///
/// - The setup succeeded: the mark is kept, an earlier failure is forgotten and the launch continues.
/// - It failed, the first time this session for this game and folder: the mark is taken back and the answer is the hook's
///   error. Every nile failure is taken as one a retry can cure, a PostInstall program that fails off Windows among them
///   (the hook's error says no more).
/// - It failed, and that game and folder already failed this session: the mark is kept, the failure is forgotten, one
///   warning names the app and the launch continues to the game.
/// - This future was dropped mid-setup (GameLib quits): the mark is taken back on drop.
/// - The hook returned after shutdown began, whatever it answered: the mark is taken back, `failed` is neither read nor
///   written and the answer passes through. A quit reaches this function this way too, because `gamelib_nile::guarded`,
///   under which the shell runs the setup, answers `Err` on shutdown.
async fn run_prefix_hook(
    log_sink: &dyn LaunchLogSink,
    hook: &dyn PrefixHook,
    failed: &FailedSetups,
    shutdown: &Shutdown,
    app_name: &str,
    launch_settings: &Value,
    updated_folder: Option<&Path>,
) -> Result<(), LaunchError> {
    let mark = PendingMark::new(updated_folder, app_name);
    let ran = hook.run(app_name, launch_settings).await;
    if shutdown.token().is_cancelled() {
        take_the_mark_back(log_sink, mark, app_name);
        return ran;
    }
    let Err(error) = ran else {
        mark.keep();
        if let Some(folder) = updated_folder {
            failed.forget(folder, app_name);
        }
        return Ok(());
    };
    match updated_folder {
        Some(folder) if failed.failed_before(folder, app_name) => {
            failed.forget(folder, app_name);
            mark.keep();
            log_sink.general(
                Prefix::Nile,
                Level::Warning,
                &format!("Setup for {app_name} failed again; launching without it"),
            );
            Ok(())
        }
        _ => {
            take_the_mark_back(log_sink, mark, app_name);
            Err(error)
        }
    }
}

/// Takes the game back out of the bottle after its setup failed. A file that cannot be rewritten is one line with no
/// path.
fn take_the_mark_back(log_sink: &dyn LaunchLogSink, mark: PendingMark<'_>, app_name: &str) {
    if mark.take_back().is_err() {
        log_sink.general(
            Prefix::Nile,
            Level::Warning,
            &format!("Could not take {app_name} back out of the bottle after its setup failed"),
        );
    }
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
    ctx: NileCtx,
    hosts: LaunchHosts,
    prefix_hook: Option<Arc<dyn PrefixHook>>,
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

/// `path.dirname` of a wineserver path (two levels up reach the CrossOver root).
fn dirname(path: &str) -> String {
    let parent = std::path::Path::new(path).parent();
    match parent {
        None => path.to_string(),
        Some(p) if p.as_os_str().is_empty() => ".".to_string(),
        Some(p) => p.to_string_lossy().into_owned(),
    }
}

impl GamelibLaunchSteps {
    pub fn new(ctx: NileCtx, hosts: LaunchHosts) -> GamelibLaunchSteps {
        GamelibLaunchSteps {
            ctx,
            hosts,
            prefix_hook: None,
        }
    }

    /// Fills the store's prepare hook (nile's `setup`).
    pub fn with_prefix_hook(mut self, hook: Arc<dyn PrefixHook>) -> GamelibLaunchSteps {
        self.prefix_hook = Some(hook);
        self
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
            &SettingsFacts::default(),
            app_name,
        ))
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Result<Value, LaunchError> {
        Ok(self.ctx.launch.engine.launch_settings.get_launch_settings(
            &self.ctx.launch.engine,
            key,
            stored,
        ))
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
                "runner": "nile",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "canRunOffline": game_info.get("canRunOffline").is_some_and(js_truthy),
                "thirdPartyManagedApp": game_info
                    .get("thirdPartyManagedApp")
                    .filter(|v| js_truthy(v)),
                "installPath": install_path,
                "isNative": self.ctx.platform == Platform::Windows,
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
        Box::pin(async move { Ok(pairs(setup_wrapper_env_vars(app_name, Runner::Nile))) })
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
                Runner::Nile,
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
            let info = game_info(ctx, app_name);
            let stored = self.game_settings(app_name);
            let deps =
                CtxPrepareDeps::new(&ctx.launch, self.wine_host()).with_tools(&self.hosts.tools);

            let begin_args: PrepareWineBeginArgs = serde_json::from_value(json!({
                "runner": "nile",
                "appName": info["app_name"],
                "title": info["title"],
                "canRunOffline": info.get("canRunOffline").is_some_and(js_truthy),
                "folderName": info.get("folder_name").filter(|v| v.is_string()),
                "storedSettings": stored,
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
            let begin = prepare_wine_begin(&ctx.launch, &deps, begin_args, self.wine_host())
                .await
                .map_err(|category| failed(format!("prepareWineLaunch: {category}")))?;
            for entry in &begin.log {
                // nile has no overlay check: a slot the begin half names is the Epic one, which nothing answers here.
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
                if let Some(hook) = &self.prefix_hook {
                    run_prefix_hook(
                        ctx.launch.log_sink.as_ref(),
                        hook.as_ref(),
                        ctx.failed_setups(),
                        ctx.shutdown(),
                        app_name,
                        &settings,
                        begin.updated_folder.as_ref().map(|f| Path::new(&f.path)),
                    )
                    .await?;
                }
            }

            let finish_args: PrepareWineFinishArgs = serde_json::from_value(json!({
                "runner": "nile",
                "appName": info["app_name"],
                "title": info["title"],
                "installPath": info["install"]["install_path"].as_str(),
                "folderName": info.get("folder_name").filter(|v| v.is_string()),
                "settings": settings,
                "storedSettings": stored,
                "prefixUpdated": begin.prefix_updated,
                "mergesTier1Env": true,
                "isGog": false,
                "cometSupport": global_settings(&ctx.launch.engine)
                    .get("experimentalFeatures")
                    .and_then(|f| f.get("cometSupport"))
                    .and_then(Value::as_bool),
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
            let finish = prepare_wine_finish(&ctx.launch, &deps, finish_args, &self.hosts.tools)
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
                    runner: "nile".to_string(),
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
                Runner::Nile,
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
            Ok(CommandOutput {
                stdout: result.stdout,
                stderr: result.stderr,
                code: result.code,
                timed_out: false,
            })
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
            })
        })
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            let root = dirname(&dirname(wineserver));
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

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "amzn1.adg.product.0001";
    const HOOK_ERROR: &str = "Error: the nile setup did not finish";
    const MARKED: &str = r#"["amzn1.adg.product.0001","amzn1.adg.product.0002"]"#;

    /// A hook that answers what it was built with.
    struct Answering(Result<(), &'static str>);

    impl PrefixHook for Answering {
        fn run<'a>(
            &'a self,
            _app_name: &'a str,
            _launch_settings: &'a Value,
        ) -> SeamFuture<'a, Result<(), LaunchError>> {
            Box::pin(async move { self.0.map_err(LaunchError::new) })
        }
    }

    /// A sink that keeps the general log's lines.
    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl LaunchLogSink for Lines {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.0.lock().unwrap().push(msg.to_string());
        }
    }

    impl Lines {
        fn all(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    fn marked_folder() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("installed_games"), MARKED).unwrap();
        folder
    }

    fn listed(folder: &tempfile::TempDir) -> String {
        std::fs::read_to_string(folder.path().join("installed_games")).unwrap()
    }

    /// A hook whose setup never ends.
    struct Hanging;

    impl PrefixHook for Hanging {
        fn run<'a>(
            &'a self,
            _app_name: &'a str,
            _launch_settings: &'a Value,
        ) -> SeamFuture<'a, Result<(), LaunchError>> {
            Box::pin(std::future::pending())
        }
    }

    /// The mark `prepare_wine_begin` writes again on the next Play.
    fn mark_again(folder: &tempfile::TempDir) {
        std::fs::write(folder.path().join("installed_games"), MARKED).unwrap();
    }

    /// One launch of a session: `failed` and `shutdown` are the session's.
    async fn launch(
        lines: &Lines,
        failed: &FailedSetups,
        shutdown: &Shutdown,
        answer: Result<(), &'static str>,
        folder: Option<&Path>,
    ) -> Result<(), LaunchError> {
        let hook = Answering(answer);
        run_prefix_hook(lines, &hook, failed, shutdown, APP, &json!({}), folder).await
    }

    /// The first launch of a session that is not quitting.
    async fn run(
        lines: &Lines,
        answer: Result<(), &'static str>,
        folder: Option<&Path>,
    ) -> Result<(), LaunchError> {
        let failed = FailedSetups::default();
        launch(lines, &failed, &Shutdown::new(), answer, folder).await
    }

    #[tokio::test]
    async fn a_hook_that_fails_takes_the_game_back_out_of_the_marked_folder() {
        let folder = marked_folder();
        let lines = Lines::default();
        let error = run(&lines, Err(HOOK_ERROR), Some(folder.path()))
            .await
            .unwrap_err();
        assert_eq!(error.general, HOOK_ERROR);
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);
        assert!(lines.all().is_empty());
    }

    #[tokio::test]
    async fn a_hook_that_succeeds_leaves_the_mark() {
        let folder = marked_folder();
        let lines = Lines::default();
        assert!(run(&lines, Ok(()), Some(folder.path())).await.is_ok());
        assert_eq!(listed(&folder), MARKED);
    }

    #[tokio::test]
    async fn a_launch_with_no_updated_folder_writes_nothing() {
        let folder = marked_folder();
        let lines = Lines::default();
        let error = run(&lines, Err(HOOK_ERROR), None).await.unwrap_err();
        assert_eq!(error.general, HOOK_ERROR);
        assert_eq!(listed(&folder), MARKED);
        assert!(lines.all().is_empty());
    }

    /// The mark cannot be taken back (a directory stands where the file does): the answer is still the hook's error, and the
    /// one line logged names the app and no path.
    #[tokio::test]
    async fn a_mark_that_cannot_be_taken_back_still_answers_the_hooks_error() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("installed_games")).unwrap();
        let lines = Lines::default();
        let error = run(&lines, Err(HOOK_ERROR), Some(folder.path()))
            .await
            .unwrap_err();
        assert_eq!(error.general, HOOK_ERROR);
        assert_eq!(
            lines.all(),
            [format!(
                "Could not take {APP} back out of the bottle after its setup failed"
            )]
        );
    }

    #[tokio::test]
    async fn a_second_failure_keeps_the_mark_and_launches_without_the_setup() {
        let folder = marked_folder();
        let lines = Lines::default();
        let failed = FailedSetups::default();
        let shutdown = Shutdown::new();
        let path = Some(folder.path());
        let error = launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .unwrap_err();
        assert_eq!(error.general, HOOK_ERROR);
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);

        mark_again(&folder);
        assert!(launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .is_ok());
        assert_eq!(listed(&folder), MARKED);
        assert_eq!(
            lines.all(),
            [format!(
                "Setup for {APP} failed again; launching without it"
            )]
        );
    }

    #[tokio::test]
    async fn a_success_makes_the_next_failure_a_first_failure_again() {
        let folder = marked_folder();
        let lines = Lines::default();
        let failed = FailedSetups::default();
        let shutdown = Shutdown::new();
        let path = Some(folder.path());
        assert!(launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .is_err());
        mark_again(&folder);
        assert!(launch(&lines, &failed, &shutdown, Ok(()), path)
            .await
            .is_ok());
        assert_eq!(listed(&folder), MARKED);
        assert!(launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .is_err());
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);
        assert!(lines.all().is_empty());
    }

    /// The funnel drops the launch future when GameLib quits.
    #[tokio::test]
    async fn a_launch_dropped_during_the_setup_takes_the_mark_back() {
        let folder = marked_folder();
        let lines = Lines::default();
        let failed = FailedSetups::default();
        let shutdown = Shutdown::new();
        let settings = json!({});
        let running = run_prefix_hook(
            &lines,
            &Hanging,
            &failed,
            &shutdown,
            APP,
            &settings,
            Some(folder.path()),
        );
        assert!(tokio::time::timeout(Duration::from_millis(10), running)
            .await
            .is_err());
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);
    }

    /// A quit also reaches the hook as an answer (`gamelib_nile::guarded` answers `Err` on shutdown): the mark is taken back
    /// even where the bound would keep it, and the session's record is neither read nor written.
    #[tokio::test]
    async fn a_hook_that_returns_after_shutdown_began_takes_the_mark_back_and_skips_the_bound() {
        let folder = marked_folder();
        let lines = Lines::default();
        let failed = FailedSetups::default();
        let shutdown = Shutdown::new();
        let path = Some(folder.path());
        assert!(launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .is_err());
        mark_again(&folder);
        shutdown.token().cancel();

        let error = launch(&lines, &failed, &shutdown, Err(HOOK_ERROR), path)
            .await
            .unwrap_err();
        assert_eq!(error.general, HOOK_ERROR);
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);

        mark_again(&folder);
        assert!(launch(&lines, &failed, &shutdown, Ok(()), path)
            .await
            .is_ok());
        assert_eq!(listed(&folder), r#"["amzn1.adg.product.0002"]"#);

        assert!(lines.all().is_empty());
        assert!(
            failed.failed_before(folder.path(), APP),
            "the earlier failure is still the only record"
        );
    }
}
