//! The GOG launch (92-24, D-17, D-13, D-14, D-12a, D-20): `GOGGame.launch` (`games.ts:668-1025`) in Rust, over the launcher
//! steps of [`steps`], the argv of [`argv`] and gogdl as a `SpawnClass::Game` process (D-05: the game outlives GameLib's
//! helpers).
//!
//! `launch` composes the run in the TS order: the per-game settings the engine overlays, the folder check, the store
//! prepare step, the known fix, the environment (the process's, then the wrapper env, the settings env, the known-fix env
//! and the wine prepare env, a later source winning), the wrappers, the wine or umu flags, the argv, the `playing` status
//! and the run.
//!
//! A step that fails (the TS threw) is the launch's exception path, not a refusal: the error is logged once in the general
//! log and twice in the game's own launch log (`An exception occurred when launching the game:`, then the error), and the
//! launch answers `false`. The general log line carries no path (Prohibition 1); the game's own log may.
//!
//! A launch that did not start also says so in one dialog (G-92.2-2, debug `gog-crossover-first-launch-fails-silently`;
//! the TS only logged it): on the exception path, and when the run ends with an error inside
//! `LAUNCH_EARLY_FAILURE_MS`. Never a second dialog: a refusal keeps its own, and a run whose error handler showed or
//! ignored its output gets nothing more. The handler's verdict decides that and not the result's text, which carries none
//! of the output the handler judged (`take_handler_verdict`).
//!
//! The answer is `{ launched, rotated }`: `rotated` is whether this writer took the rotation, so the funnel never rotates
//! a log the manager already rotated.
//!
//! The two REDmod ops of this slice have an app channel since 92.1-09 (`getAvailableCyberpunkMods` and `setCyberpunkModConfig`, the
//! native `gog` channels), so they are in `ops`. [`GogHooks`] (92-26, the `ManagerHooks` implementation over [`launch`] and the presence, playtime, saves
//! and uninstall functions) is in [`hooks`]; the two reads the funnel asks before a launch, [`game_title`] and
//! [`launch_facts`], sit here beside the launch.

pub mod argv;
pub mod comet;
pub mod hooks;
pub mod redmod;
pub mod steps;

use std::path::Path;
use std::sync::Arc;

use gamelib_engine::config::global_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_engine::key::engine_key_for;
use gamelib_launch::builders::wrappers::join as shlex_join;
use gamelib_launch::runner::call_runner::{
    clear_handler_verdict, take_handler_verdict, RunnerHost,
};
use gamelib_launch::runner::error_handler::{did_not_start_dialog_due, HandlerVerdict};
use gamelib_launch::runner::stream::{LogHandOff, NullSink};
use gamelib_launch::wine_shutdown::{self, ShutdownFuture, WineShutdownSteps};
use gamelib_log::{Level, Prefix};
use serde::Deserialize;
use serde_json::{json, Map, Value};

pub use argv::{launch_argv, reconcile_known_fix, ArgvInputs, KnownFix, LaunchArguments, Resolved};
pub use hooks::{launch_request, GogHooks, LaunchSource};
pub use steps::{
    GameLogWriter, GamelibLaunchSteps, LaunchError, LaunchHosts, LaunchSteps, PrepareResult,
    WinePrepareResult,
};

use crate::command::GogdlCommand;
use crate::ctx::{GogCtx, Platform};
use crate::game::send_game_status;
use crate::library::reads::{game_info_or_stub, is_native};
use crate::runner::{run_gogdl, RunOptions};
use crate::{OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "launch",
    ops: &["gog_cyberpunk_mods", "gog_set_cyberpunk_mod_config"],
    cli_only_ops: &[],
    runner_host_ops: &[],
    route,
};

/// `gog_set_cyberpunk_mod_config`'s one argument: `{ enabled, modsToLoad }`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ModConfigArgs {
    enabled: bool,
    mods_to_load: Vec<String>,
}

/// An op that takes no arguments: anything sent is the fixed `<op>:bad-args`.
fn no_args(op: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// Answers this slice's ops: the two REDmod ops (`getAvailableCyberpunkMods` and `setCyberpunkModConfig` are native `gog` channels since
/// 92.1-09). An argument that is not the shape is the fixed `<op>:bad-args`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            "gog_cyberpunk_mods" => {
                no_args(op, args)?;
                Ok(json!(redmod::cyberpunk_mods(ctx)))
            }
            "gog_set_cyberpunk_mod_config" => {
                let config: ModConfigArgs = crate::decode_one(op, args)?;
                redmod::set_cyberpunk_mod_config(ctx, config.enabled, &config.mods_to_load);
                Ok(Value::Null)
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

/// What a funnel `launch` call carries (the shell's own frame), with the process facts the crate may not read itself.
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub app_name: String,
    pub launch_arguments: Option<LaunchArguments>,
    /// The arguments the caller passed, verbatim.
    pub args: Vec<String>,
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
// Small helpers
// ---------------------------------------------------------------------------------------------------------

fn log_gog(ctx: &GogCtx, level: Level, text: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, text);
}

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

/// `showDialogBoxModalAuto(deps, { title, message, type: 'ERROR' })`: the main window is raised, then the in-app dialog is
/// sent with no buttons and no acknowledgement id. A context with no UI (the CLI) shows nothing.
pub(crate) fn show_error_dialog(ctx: &GogCtx, title: &str, message: &str) {
    let Some(ui) = ctx.launch.engine.ui.as_deref() else {
        return;
    };
    ui.raise_main_window();
    ui.show_dialog(title, message, "ERROR", "");
}

/// `t('box.error.launchAborted', 'Launch aborted')` and the dialog of a launch that was refused for `message`.
fn dialog_launch_aborted(ctx: &GogCtx, message: &str) {
    let title = ctx.launch.engine.i18n.t(
        "box.error.launchAborted",
        "Launch aborted",
        &Map::<String, Value>::new(),
    );
    show_error_dialog(ctx, &title, message);
}

/// The dialog of a launch of `title` that did not start (`gamelib:box.error.launch.didNotStart`, G-92.2-2).
fn dialog_did_not_start(ctx: &GogCtx, title: &str) {
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title.to_string()));
    let message = ctx.launch.engine.i18n.t(
        "gamelib:box.error.launch.didNotStart",
        "{{title}} didn't start. Check the launch log (Settings > Logs).",
        &params,
    );
    dialog_launch_aborted(ctx, &message);
}

fn text_of<'a>(info: &'a Value, key: &str) -> Option<&'a str> {
    info.get(key).and_then(Value::as_str)
}

// ---------------------------------------------------------------------------------------------------------
// What the funnel asks before a launch
// ---------------------------------------------------------------------------------------------------------

/// `resolveTitleForGame(game, appName)`: the library's title for the app, the app name when the library has none (an unknown
/// app is the one `Could not get game info` line `getGameInfo` writes).
pub fn game_title(ctx: &GogCtx, app_name: &str) -> String {
    let info = game_info_or_stub(ctx, app_name);
    match text_of(&info.to_value(), "title") {
        Some(title) if !title.is_empty() => title.to_string(),
        _ => app_name.to_string(),
    }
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
    /// The shape the funnel's `launch_facts` reply has on the wire.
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

/// `answerFunnelHook`'s `launch_facts` arm: `getGameInfo`, `getSettings`, `isNative` (which reads the entry again) and the
/// global settings, in that order.
pub fn launch_facts(
    ctx: &GogCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
    cli_no_gui: bool,
) -> LaunchFacts {
    let game_info = game_info_or_stub(ctx, app_name).to_value();
    let settings = steps.game_settings(app_name);
    let native = is_native(ctx, app_name);
    let global = global_settings(&ctx.launch.engine);
    let flag = |key: &str| global.get(key).is_some_and(js_truthy);
    LaunchFacts {
        game_info,
        settings,
        is_native: native,
        minimize_on_launch: flag("minimizeOnLaunch"),
        no_tray_icon: flag("noTrayIcon"),
        disable_logs: flag("disableLogs"),
        disable_playtime_sync: flag("disablePlaytimeSync"),
        cli_no_gui,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The launch
// ---------------------------------------------------------------------------------------------------------

/// `GOGGame.launch` behind the funnel's `launch` arm: the launch, with a throw out of it logged, said in the
/// did-not-start dialog (unless a run's error handler already spoke) and answered `false`.
pub async fn launch(
    ctx: &GogCtx,
    steps: &dyn LaunchSteps,
    request: LaunchRequest,
) -> LaunchOutcome {
    // An earlier install or update under the same abort id may have left a verdict, which would silence a launch
    // that fails before its run.
    clear_handler_verdict(&ctx.launch, &request.app_name);
    let writer = GameLogWriter::from_hand_off(ctx.launch.log_sink.clone(), &request.log);
    let launched = match launch_inner(ctx, steps, &request, &writer).await {
        Ok(launched) => launched,
        Err(error) => {
            ctx.launch
                .log_sink
                .general(Prefix::Backend, Level::Error, &error.general);
            writer.error("An exception occurred when launching the game:");
            writer.error(&error.writer);
            // No refusal comes through here: a prepare step that refused showed its dialog and answered `Ok(false)`.
            if take_handler_verdict(&ctx.launch, &request.app_name) == HandlerVerdict::Nothing {
                dialog_did_not_start(ctx, &game_title(ctx, &request.app_name));
            }
            false
        }
    };
    LaunchOutcome {
        launched,
        rotated: writer.rotation_claimed(),
    }
}

async fn launch_inner(
    ctx: &GogCtx,
    steps: &dyn LaunchSteps,
    request: &LaunchRequest,
    writer: &GameLogWriter,
) -> Result<bool, LaunchError> {
    let app_name = request.app_name.as_str();

    let first = game_info_or_stub(ctx, app_name).to_value();
    let stored = steps.game_settings(app_name);
    let key = engine_key_for(text_of(&first, "runner").unwrap_or_default(), app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);
    let game_info = game_info_or_stub(ctx, app_name).to_value();

    let install = &game_info["install"];
    let install_path = install["install_path"].as_str().filter(|p| !p.is_empty());
    let platform = install["platform"].as_str().filter(|p| !p.is_empty());
    let (Some(install_path), Some(platform)) = (install_path, platform) else {
        return Ok(false);
    };
    if !Path::new(install_path).exists() {
        // The folder-missing prompt (88.2-22): the user is asked whether to drop the record.
        steps.ask_force_uninstall(app_name).await;
        return Ok(false);
    }

    let prepared = steps.prepare_launch(&settings, writer, &game_info).await?;
    if !prepared.success {
        writer.error(&format!(
            "Launch aborted: {}",
            prepared.failure_reason.as_deref().unwrap_or("undefined")
        ));
        dialog_launch_aborted(ctx, prepared.failure_reason.as_deref().unwrap_or_default());
        return Ok(false);
    }

    // Known-fix launchArgs / exeOverride (quick 261029-mbl).
    let reply = steps
        .known_fix_launch_overrides(app_name, Some(install_path))
        .await;
    let known_fix = argv::settle_known_fix(ctx, app_name, reply);
    let resolved = reconcile_known_fix(
        ctx,
        app_name,
        request.launch_arguments.as_ref(),
        &settings,
        known_fix,
    );

    // The environment: the launcher's own sources, a later one winning. What the run is handed is what the launcher added
    // (the process's own variables reach the child through the host).
    let mut added: Vec<(String, String)> = Vec::new();
    merge(&mut added, steps.wrapper_env(app_name).await?);
    if ctx.platform != Platform::Windows {
        merge(&mut added, steps.env(&settings, Some(install_path)).await?);
    }
    merge(&mut added, steps.known_fix_env(app_name).await?);

    let wrappers = steps
        .wrappers(
            &settings,
            prepared.mango_hud_command.as_deref(),
            prepared.game_mode_bin.as_deref(),
            prepared.game_scope_command.as_deref(),
        )
        .await?;
    let wrapper_text = shlex_join(wrappers.iter().map(String::as_str));
    let mut wine_flags: Vec<String> = if wrappers.is_empty() {
        Vec::new()
    } else {
        vec!["--wrapper".to_string(), wrapper_text.clone()]
    };

    if !is_native(ctx, app_name) {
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
                    ctx.launch.log_sink.general(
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

    let mods_enabled = install["cyberpunk"]["modsEnabled"]
        .as_bool()
        .unwrap_or(false);
    let launch_argv = argv::launch_argv(ArgvInputs {
        app_name,
        install_path,
        platform,
        mods_enabled,
        launch_arguments: request.launch_arguments.as_ref(),
        settings: &settings,
        resolved,
        wine_flags,
        caller_args: &request.args,
    });
    let mut launch_argv = launch_argv;
    // Launch options that do not split are refused before anything runs (T-92-133): the lexer's fixed text.
    if let Err(refusal) = GogdlCommand::Launch(launch_argv.clone()).to_argv() {
        log_gog(ctx, Level::Error, &refusal.log_line());
        return Err(LaunchError::new(format!("Error: {}", refusal.message())));
    }

    // Cyberpunk's mods: the REDmod deploy runs first, and the launcher task follows it.
    if mods_enabled {
        let mods_to_load: Vec<String> = install["cyberpunk"]["modsToLoad"]
            .as_array()
            .map(|mods| {
                mods.iter()
                    .filter_map(|m| m.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        match redmod::deploy(ctx, steps, writer, install_path, &settings, &mods_to_load).await? {
            redmod::Deploy::Stop(launched) => return Ok(launched),
            redmod::Deploy::Continue { prefer_task } => launch_argv.prefer_task = prefer_task,
        }
    }

    send_game_status(ctx, app_name, "playing");

    // Comet runs beside the game when the rules allow it (D-17).
    let mut comet = comet::start(ctx, &request.host).await;

    // A run that cannot begin (no gogdl to start) leaves the launch log's rotation with the writer: the hand-off to a run claims it
    // only for a run that starts.
    if let Err(error) = crate::runner::resolve_gogdl_bin(ctx) {
        if let Some(running) = comet {
            running.stop().await;
        }
        return Err(LaunchError::new(format!("Error: {}", error.text())));
    }
    let title = text_of(&game_info, "title").unwrap_or_default().to_string();
    let command = GogdlCommand::Launch(launch_argv);
    let started = ctx.launch.engine.clock.now_ms();
    let game = run_gogdl(
        ctx,
        &command,
        RunOptions {
            // The run's handler verdict is kept under this id, and `launch` clears and takes it under `app_name`: keep
            // the two the same. The argv can name another id (Cyberpunk with mods launches as 1597316373).
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Launching {title}")),
            log_targets: writer.hand_off().into_iter().collect(),
            observe: false,
            skip_error_handler: false,
            env: added,
            wrappers,
            // A game runs until the user ends it: no silence bound.
            idle_timeout: None,
        },
        &request.host,
        Arc::new(NullSink),
    );
    let run = match comet.as_mut() {
        Some(running) => running.alongside(game).await,
        None => game.await,
    };
    // Comet is stopped when the run settles, however it settles (D-17): an answer, or a run that could not go on.
    if let Some(running) = comet {
        running.stop().await;
    }
    let result = run.map_err(|error| LaunchError::new(format!("Error: {}", error.text())))?;
    // Read after the `?`: a run that could not go on leaves the verdict for the exception path.
    let verdict = take_handler_verdict(&ctx.launch, app_name);
    let elapsed = ctx.launch.engine.clock.now_ms().saturating_sub(started);
    if result.abort.unwrap_or(false) {
        return Ok(true);
    }
    if let Some(error) = &result.error {
        log_gog(ctx, Level::Error, &format!("Error launching game: {error}"));
        if did_not_start_dialog_due(verdict, elapsed) {
            dialog_did_not_start(ctx, &game_title(ctx, app_name));
        }
    }
    Ok(result.error.is_none())
}

// ---------------------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------------------

/// The shared shutdown ([`wine_shutdown`]) over this launch's steps.
struct StepsShutdown<'a> {
    ctx: &'a GogCtx,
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

/// The wine half of `GogGame.stop`: the shared shutdown over the game's launch settings (the stored settings with the
/// running launch's engine overlaid). The caller asks it only for a game that is not native.
pub async fn shutdown_game_wine(ctx: &GogCtx, steps: &dyn LaunchSteps, app_name: &str) {
    let stored = steps.game_settings(app_name);
    let key = engine_key_for("gog", app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);
    wine_shutdown::shutdown_wine(&StepsShutdown { ctx, steps }, &settings).await;
}
