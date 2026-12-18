//! The nile launch (92.2-19, D-13, D-17): `NileGame.launch` (`nile/games.ts`) in Rust, over the launcher steps of [`steps`], the
//! argv of [`argv`] and nile as a `SpawnClass::Game` process (D-05: the game outlives GameLib's helpers).
//!
//! [`nile_launch`] composes the run in the TS order: the per-game settings the engine overlays, the store prepare step, the
//! known fix, the executable-override warning, the environment (the process's, then the wrapper env, the settings env, the
//! known-fix env and the wine prepare env, a later source winning), the wrappers, the wine flags (a non-native game: the wine
//! prepare step, umu's `GAMEID`, the flags and the prefix), the argv, the `playing` status and the run.
//!
//! A step that fails (the TS threw) is the launch's exception path, not a refusal: the error is logged once in the general log
//! and twice in the game's own launch log (`An exception occurred when launching the game:`, then the error), and the launch
//! answers `false`. The general log line carries no path (Prohibition 1); the game's own log may.
//!
//! A launch that did not start also says so in one dialog (G-92.2-2; the TS only logged it): on the exception path, and
//! when the run ends with an error inside `LAUNCH_EARLY_FAILURE_MS`. Never a second dialog: a refusal keeps its own, and
//! a run whose error handler showed or ignored its output gets nothing more. The handler's verdict decides that and not
//! the result's text, which carries none of the output the handler judged (`take_handler_verdict`).
//!
//! The answer is `{ launched, rotated }`: `rotated` is whether this writer took the rotation, so the funnel never rotates a log
//! the manager already rotated.
//!
//! The launch is a function, not an op: in 92.2 nothing calls it from the CLI (D-20); [`hooks::NileHooks`] is the
//! `ManagerHooks` implementation the funnel reaches it through, and 92.3's `RoutedHooks` nile arm holds that type. The two reads
//! the funnel asks before a launch, [`game_title`] and [`launch_facts`], sit here beside it. The stop of a running game is the one
//! op (`nile_stop_game`, 92.3-01): the router stops a running Amazon game through it.

pub mod argv;
pub mod hooks;
pub mod steps;

use std::sync::Arc;

use gamelib_engine::config::global_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_engine::key::engine_key_for;
use gamelib_launch::builders::wrappers::join as shlex_join;
use gamelib_launch::prepare::launch::PrepareHost;
use gamelib_launch::runner::call_runner::{
    clear_handler_verdict, take_handler_verdict, RunnerHost,
};
use gamelib_launch::runner::error_handler::{did_not_start_dialog_due, HandlerVerdict};
use gamelib_launch::runner::stream::{LogHandOff, NullSink};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Map, Value};

pub use argv::{
    ignored_exe_warning, launch_command_parts, settle_known_fix, ArgvInputs, KnownFix,
    LaunchArguments,
};
pub use hooks::{
    answer, hook_refusal, launch_request, narrow_wine, LaunchSource, NileHooks, WineScope, WIRE_OPS,
};
pub use steps::{
    CommandOutput, GameLogWriter, GamelibLaunchSteps, LaunchError, LaunchHosts, LaunchSteps,
    PrefixHook, PrepareResult, WineHelperRun, WinePrepareResult,
};

use crate::command::NileCommand;
use crate::ctx::{NileCtx, Platform};
use crate::library::load::get_game_info;
use crate::runner::{resolve_nile_bin, run_nile, RunOptions};
use crate::{OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "launch",
    ops: &["nile_stop_game"],
    cli_only_ops: &[],
    runner_host_ops: &[],
    route,
};

/// `[appName, stopWine]` or `[appName, stopWine, PrepareHost]` (`nile_stop_game`): the shell appends its own prepare host (the wine
/// host the wineserver stop runs under, T-88.1-26); a caller with none (the CLI, a test) runs under the empty one.
fn decode_stop_game(op: &str, args: &[Value]) -> Result<(String, bool, PrepareHost), String> {
    let (app, stop_wine, prepare) = match args {
        [_, _] => {
            let (app, stop_wine) = crate::decode::<(String, bool)>(op, args)?;
            (app, stop_wine, PrepareHost::default())
        }
        _ => crate::decode::<(String, bool, PrepareHost)>(op, args)?,
    };
    if !crate::game::plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, stop_wine, prepare))
}

/// Answers this slice's ops. The launch is a function ([`nile_launch`]) the funnel's hooks reach, so the one op here is the
/// stop: `NileGame.stop`, over the production launcher steps. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `NileGame.stop(stopWine)`: ends the tracked run of the game and, when `stopWine` is set and the game is not native,
            // the wine server of its prefix. Arguments `[appName, stopWine]` (the shell appends its prepare host after them).
            // Every step is best effort, so the answer is always `null`.
            "nile_stop_game" => {
                let (app, stop_wine, prepare): (String, bool, PrepareHost) =
                    decode_stop_game(op, args)?;
                let hosts = LaunchHosts {
                    prepare,
                    ..LaunchHosts::default()
                };
                let steps = GamelibLaunchSteps::new(ctx.clone(), hosts);
                nile_stop_game(ctx, &steps, &app, stop_wine).await;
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

fn log_backend(ctx: &NileCtx, level: Level, text: &str) {
    ctx.launch.log_sink.general(Prefix::Backend, level, text);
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

fn text_of<'a>(info: &'a Value, key: &str) -> Option<&'a str> {
    info.get(key).and_then(Value::as_str)
}

/// `showDialogBoxModalAuto(deps, { title, message, type: 'ERROR' })`: the main window is raised, then the in-app dialog is sent
/// with no buttons and no acknowledgement id. A context with no UI (the CLI) shows nothing.
fn show_error_dialog(ctx: &NileCtx, title: &str, message: &str) {
    let Some(ui) = ctx.ui() else {
        return;
    };
    ui.raise_main_window();
    ui.show_dialog(title, message, "ERROR", "");
}

/// `t('box.error.launchAborted', 'Launch aborted')` and the dialog of a launch that was refused for `message`.
fn dialog_launch_aborted(ctx: &NileCtx, message: &str) {
    let title = ctx.launch.engine.i18n.t(
        "box.error.launchAborted",
        "Launch aborted",
        &Map::<String, Value>::new(),
    );
    show_error_dialog(ctx, &title, message);
}

/// The dialog of a launch of `title` that did not start (`gamelib:box.error.launch.didNotStart`, G-92.2-2).
fn dialog_did_not_start(ctx: &NileCtx, title: &str) {
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title.to_string()));
    let message = ctx.launch.engine.i18n.t(
        "gamelib:box.error.launch.didNotStart",
        "{{title}} didn't start. Check the launch log (Settings > Logs).",
        &params,
    );
    dialog_launch_aborted(ctx, &message);
}

/// `sendGameStatusUpdate`: the renderer's `gameStatusUpdate`. The TS also emitted it on the backend bus, which nothing but a
/// test listens to.
fn send_game_status(ctx: &NileCtx, app_name: &str, status: &str) {
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({ "appName": app_name, "runner": "nile", "status": status })],
    );
}

/// `NileGame.isNative`: nile's own games are Windows games, so a game is native only on a Windows host.
pub fn is_native(ctx: &NileCtx) -> bool {
    ctx.platform == Platform::Windows
}

/// `NileGame.getGameInfo`: the library's entry for the app, or (the TS logged it and went on) the empty entry a missing app
/// gets. The empty entry is a recorded quirk kept byte for byte (D-13): `app_name` and `title` are empty, not the app's.
pub fn game_info(ctx: &NileCtx, app_name: &str) -> Value {
    if let Some(entry) = get_game_info(ctx, app_name, false) {
        return entry.to_value();
    }
    crate::library::log(
        ctx,
        Level::Error,
        &format!(
            "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
        ),
    );
    json!({
        "app_name": "",
        "runner": "nile",
        "art_cover": "",
        "art_square": "",
        "install": {},
        "is_installed": false,
        "title": "",
        "canRunOffline": false,
    })
}

/// The game log's line for a prepare step that failed. The TS interpolated the reason whatever it was, so a step that failed with
/// none wrote `Launch aborted: undefined` (a recorded quirk, `deltas.json` `nile-launch-aborted-names-no-undefined`); a reason
/// that is absent or empty is now no suffix at all.
fn aborted_line(reason: Option<&str>) -> String {
    match reason.filter(|reason| !reason.is_empty()) {
        Some(reason) => format!("Launch aborted: {reason}"),
        None => "Launch aborted".to_string(),
    }
}

/// A proton launch with no umu and no wrappers builds the `--wrapper` value as `<wrapper> "<proton>" waitforexitandrun` over an
/// empty wrapper, so the TS handed nile a value that began with a space (a recorded quirk, `deltas.json`
/// `nile-proton-wrapper-has-no-leading-space`). The value is the proton line alone: nile splits it on whitespace, so the space
/// meant nothing and a value that starts with a space is only a trap for the next reader.
fn trim_wrapper_value(flags: &mut [String]) {
    if let Some(at) = flags.iter().position(|flag| flag == "--wrapper") {
        if let Some(value) = flags.get_mut(at + 1) {
            let trimmed = value.trim_start_matches(' ');
            if trimmed.len() != value.len() {
                *value = trimmed.to_string();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// What the funnel asks before a launch
// ---------------------------------------------------------------------------------------------------------

/// `resolveTitleForGame(game, appName)`: the library's title for the app, the app name when the library has none (an unknown
/// app is the empty entry `getGameInfo` answers, so its title is empty).
pub fn game_title(ctx: &NileCtx, app_name: &str) -> String {
    let info = game_info(ctx, app_name);
    match text_of(&info, "title") {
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

/// `answerFunnelHook`'s `launch_facts` arm: `getGameInfo`, `getSettings`, `isNative` and the global settings, in that order.
///
/// An app the library does not have is `None`. The TS carried on with the empty entry `getGameInfo` answers for it (`app_name: ""`,
/// no title), so the funnel went on to prepare a launch of nothing (a recorded quirk, `deltas.json`
/// `nile-launch-facts-refuse-an-unknown-game`); the hook now fails, as the sideload's did, and the funnel stops before it starts.
pub fn launch_facts(
    ctx: &NileCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
    cli_no_gui: bool,
) -> Option<LaunchFacts> {
    let info = get_game_info(ctx, app_name, false)?.to_value();
    let settings = steps.game_settings(app_name);
    let native = is_native(ctx);
    let global = global_settings(&ctx.launch.engine);
    let flag = |key: &str| global.get(key).is_some_and(js_truthy);
    Some(LaunchFacts {
        game_info: info,
        settings,
        is_native: native,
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

/// `NileGame.launch` behind the funnel's `launch` arm: the launch, with a throw out of it logged, said in the
/// did-not-start dialog (G-92.2-2, unless a run's error handler already spoke) and answered `false`.
pub async fn nile_launch(
    ctx: &NileCtx,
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
            log_backend(ctx, Level::Error, &error.general);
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
    ctx: &NileCtx,
    steps: &dyn LaunchSteps,
    request: &LaunchRequest,
    writer: &GameLogWriter,
) -> Result<bool, LaunchError> {
    let app_name = request.app_name.as_str();

    let first = game_info(ctx, app_name);
    let stored = steps.game_settings(app_name);
    let key = engine_key_for(text_of(&first, "runner").unwrap_or_default(), app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored)?;
    let info = game_info(ctx, app_name);
    let install_path = info["install"]["install_path"]
        .as_str()
        .filter(|p| !p.is_empty());

    let prepared = steps.prepare_launch(&settings, writer, &info).await?;
    if !prepared.success {
        writer.error(&aborted_line(prepared.failure_reason.as_deref()));
        dialog_launch_aborted(ctx, prepared.failure_reason.as_deref().unwrap_or_default());
        return Ok(false);
    }

    // nile 1.2.0's launch takes no executable option: its own fuel.json Main.Command runs. Every source of an override is
    // ignored and logged once.
    let reply = steps
        .known_fix_launch_overrides(app_name, install_path)
        .await;
    let known_fix = settle_known_fix(ctx, app_name, reply);
    if let Some(warning) =
        ignored_exe_warning(request.launch_arguments.as_ref(), &settings, &known_fix)
    {
        writer.warning(&warning);
    }

    // The environment: the launcher's own sources, a later one winning. What the run is handed is what the launcher added
    // (the process's own variables reach the child through the host).
    let mut added: Vec<(String, String)> = Vec::new();
    merge(&mut added, steps.wrapper_env(app_name).await?);
    if ctx.platform != Platform::Windows {
        merge(&mut added, steps.env(&settings, install_path).await?);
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

    if !is_native(ctx) {
        // -> We're using Wine/Proton on Linux or CX on Mac
        let wine = steps.prepare_wine_launch(app_name, writer).await?;
        if !wine.success {
            writer.error(&aborted_line(wine.failure_reason.as_deref()));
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
                    log_backend(
                        ctx,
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
        trim_wrapper_value(&mut wine_flags);
        wine_flags.push("--wine-prefix".to_string());
        wine_flags.push(
            settings
                .get("winePrefix")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        );
    }

    let argv = launch_command_parts(ArgvInputs {
        app_name,
        wine_flags,
        launch_arguments: request.launch_arguments.as_ref(),
        settings: &settings,
        known_fix_args: &known_fix.launch_args,
        caller_args: &request.args,
    })?;

    send_game_status(ctx, app_name, "playing");

    // A run that cannot begin (no nile to start) leaves the launch log's rotation with the writer: the hand-off to a run claims it
    // only for a run that starts.
    if let Err(error) = resolve_nile_bin(ctx) {
        return Err(LaunchError::new(format!("Error: {}", error.text())));
    }
    let title = text_of(&info, "title").unwrap_or_default().to_string();
    let command = NileCommand::Launch {
        argv,
        app: app_name.to_string(),
        title,
    };
    let started = ctx.launch.engine.clock.now_ms();
    // The game is a `SpawnClass::Game` child (`run_nile` routes `NileCommand::Launch` to `SpawnClassArg::Game`, D-05): it
    // outlives GameLib's helpers.
    let result = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: writer.hand_off().into_iter().collect(),
            env: added,
            wrappers,
            // A game runs until the user ends it: no silence bound.
            idle_timeout: None,
        },
        &request.host,
        Arc::new(NullSink),
    )
    .await
    .map_err(|error| LaunchError::new(format!("Error: {}", error.text())))?;
    // The verdict is kept under the call's abort id, which `NileCommand::Launch { app }` makes `app_name`; the argv's
    // last part can be a `--` tail argument. Read after the `?`: a run that could not go on leaves the verdict for the
    // exception path.
    let verdict = take_handler_verdict(&ctx.launch, app_name);
    let elapsed = ctx.launch.engine.clock.now_ms().saturating_sub(started);
    if let Some(error) = &result.error {
        crate::library::log(ctx, Level::Error, &format!("Error launching game: {error}"));
        // The verdict and not the result's text decides: a failed run's result carries none of the output the
        // handler judged (G-92.2-2).
        if did_not_start_dialog_due(verdict, elapsed) {
            dialog_did_not_start(ctx, &game_title(ctx, app_name));
        }
    }
    Ok(result.error.is_none())
}

// ---------------------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------------------

/// `bestEffortTrackedKill`: a kill that fails is logged and stopping goes on.
async fn best_effort_kill(ctx: &NileCtx, steps: &dyn LaunchSteps, runner: &str, key: &str) {
    if let Err(error) = steps.tracked_kill(runner, key).await {
        crate::library::log(
            ctx,
            Level::Warning,
            &format!("Ending the tracked run failed; stopping goes on: {error}"),
        );
    }
}

/// `NileGame.stop`: ends the tracked run of the game and, when `stop_wine` is set and the game is not native, the wine server of
/// its prefix. Every step is best effort: a failure is logged and stopping goes on.
pub async fn nile_stop_game(
    ctx: &NileCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
    stop_wine: bool,
) {
    best_effort_kill(ctx, steps, "nile", app_name).await;
    if stop_wine && !is_native(ctx) {
        let info = game_info(ctx, app_name);
        let stored = steps.game_settings(app_name);
        let key = engine_key_for(text_of(&info, "runner").unwrap_or_default(), app_name);
        match steps.launch_settings(key.as_deref(), &stored) {
            Ok(settings) => shutdown_wine(ctx, steps, &settings).await,
            Err(error) => crate::library::log(
                ctx,
                Level::Error,
                &format!("Stopping the wine server failed: {}", error.general),
            ),
        }
    }
}

/// `shutdownWine`: the game's own CrossOver bottle's wineserver, else the wineserver of the wine in use, else `wineboot -k`.
async fn shutdown_wine(ctx: &NileCtx, steps: &dyn LaunchSteps, settings: &Value) {
    let version = &settings["wineVersion"];
    let bottle = settings["wineCrossoverBottle"].as_str().unwrap_or_default();
    let wineserver = version["wineserver"].as_str().filter(|w| !w.is_empty());
    if version["type"] == "crossover" && !bottle.is_empty() {
        if let Some(wineserver) = wineserver {
            // The CrossOver overlay keeps the stored prefix and names its own bottle only here, so the guarded kill ends that
            // bottle's wineserver, not the shared prefix's. Fixed text, no path and no bottle name.
            if !steps.kill_bottle_wineserver(bottle, wineserver).await {
                log_backend(
                    ctx,
                    Level::Warning,
                    "The CrossOver bottle wineserver kill did not run to an exit",
                );
            }
            return;
        }
    }
    if let Some(wineserver) = wineserver {
        let prefix = settings["winePrefix"].as_str().unwrap_or_default();
        if let Ok(result) = steps.spawn_wineserver(wineserver, prefix).await {
            if result.timed_out {
                log_backend(
                    ctx,
                    Level::Warning,
                    &format!(
                        "wineserver -k did not finish within {}ms",
                        steps::WINESERVER_KILL_TIMEOUT_MS
                    ),
                );
            }
        }
        return;
    }
    let _ = steps
        .run_wine_helper(WineHelperRun {
            settings,
            command_parts: vec!["wineboot".to_string(), "-k".to_string()],
            proton_verb: "run",
        })
        .await;
}
