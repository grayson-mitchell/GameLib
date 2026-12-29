//! The production launcher steps (`LaunchSteps` over the `gamelib-launch`, `gamelib-wine`, `gamelib-knownfix` and
//! `gamelib-info` functions): one call per method, except `prepare_wine_launch`, which keeps the TS order of
//! `launchAdapters.ts:218-300` (the begin half, the `EOS Overlay` line, the store's prepare hook, the end half).

use std::collections::BTreeMap;
use std::path::Path;

use gamelib_engine::config::game_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_info::umu::UmuArgs;
use gamelib_knownfix::launch::read_launch_overrides;
use gamelib_knownfix::types::Runner;
use gamelib_launch::builders::env::setup_env_vars;
use gamelib_launch::builders::known_fix_env::known_fix_env;
use gamelib_launch::builders::wine_flags::{get_wine_flags, WineFlags};
use gamelib_launch::builders::wrappers::{setup_wrapper_env_vars, setup_wrappers, WrapperVariable};
use gamelib_launch::prepare::deps::CtxPrepareDeps;
use gamelib_launch::prepare::installed_games::MarkedLaunch;
use gamelib_launch::prepare::launch::{prepare_launch, PrepareHost, PrepareLaunchArgs};
use gamelib_launch::prepare::wine_begin::{prepare_wine_begin, BeginEntry, PrepareWineBeginArgs};
use gamelib_launch::prepare::wine_finish::{prepare_wine_finish, PrepareWineFinishArgs};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::wine_path::{wine_path, VariantArg, WinePathArgs};
use gamelib_launch::wine_shutdown::{kill_crossover_bottle_wineserver, spawn_wineserver_kill};
use gamelib_log::{Level, Prefix};
use gamelib_store::table::row_for_key;
use gamelib_wine::tools::ToolsHost;
use gamelib_wine::wine_cmd::command::{run_wine_command, umu_supported, WineCommandArgs};
use gamelib_wine::wine_cmd::env::{GameSettingsView, SetupEnvView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

use super::{
    wine_flags_error, GameLogWriter, LaunchError, LaunchSteps, PrepareResult, WineCommandRequest,
    WinePrepareResult,
};
use crate::ctx::LegendaryCtx;
use crate::eos;
use crate::runner::SeamFuture;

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
    ctx: LegendaryCtx,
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
    pub fn new(ctx: LegendaryCtx, hosts: LaunchHosts) -> GamelibLaunchSteps {
        GamelibLaunchSteps { ctx, hosts }
    }

    fn wine_host(&self) -> &WineHost {
        &self.hosts.prepare.wine
    }

    /// Whether the Epic store's session is marked expired (the probe's latch, read once per prepare).
    fn store_expired(&self) -> bool {
        let engine = &self.ctx.launch.engine;
        let Some(row) = row_for_key("legendary_store/config") else {
            return false;
        };
        let path = engine
            .paths
            .user_data
            .join("legendary_store")
            .join("config.json");
        engine
            .host
            .open_row(row, path)
            .ok()
            .and_then(|store| store.get("expired"))
            .is_some_and(|value| js_truthy(&value.to_value()))
    }

    fn write_prepare_log(
        log: &GameLogWriter,
        entries: &[gamelib_launch::prepare::launch::LogEntry],
    ) {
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
            let install_path = game_info["install"]["install_path"].as_str();
            let args: PrepareLaunchArgs = serde_json::from_value(json!({
                "settings": settings,
                "runner": "legendary",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "canRunOffline": game_info.get("canRunOffline").is_some_and(js_truthy),
                "thirdPartyManagedApp": game_info
                    .get("thirdPartyManagedApp")
                    .filter(|v| js_truthy(v)),
                "installPath": install_path,
                "isNative": super::is_native_of(&self.ctx, game_info),
                "storeExpired": self.store_expired(),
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
                offline_mode: reply.offline_mode.unwrap_or(false),
            })
        })
    }

    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move { Ok(pairs(setup_wrapper_env_vars(app_name, Runner::Legendary))) })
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
                Runner::Legendary,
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
            let game_info = super::get_game_info(ctx, app_name)?;
            let stored = self.game_settings(app_name);
            let deps =
                CtxPrepareDeps::new(&ctx.launch, self.wine_host()).with_tools(&self.hosts.tools);

            let begin_args: PrepareWineBeginArgs = serde_json::from_value(json!({
                "runner": "legendary",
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
            // The overlay line is the runner's own check, answered here and written in place.
            for entry in &begin.log {
                match entry {
                    BeginEntry::Line(line) => log.write_entry(line.level, &line.parts),
                    BeginEntry::Slot { slot } if *slot == "eosOverlay" => {
                        let enabled = self.is_overlay_enabled(app_name).await;
                        log.info(&format!(
                            "EOS Overlay: {}",
                            if enabled { "Enabled" } else { "Not enabled" }
                        ));
                    }
                    BeginEntry::Slot { .. } => {}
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
            let marked = MarkedLaunch {
                folder: begin.updated_folder.as_ref().map(|f| Path::new(&f.path)),
                app_name,
                shutdown: &ctx.launch.engine.shutdown,
                log_sink: ctx.launch.log_sink.as_ref(),
                prefix: Prefix::Legendary,
            };
            if begin.prefix_updated {
                // The folder Rust wrote the game into: the CrossOver bottle on macOS. The folder is a path, which the
                // general log never carries.
                ctx.log_as(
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
                // The store's prepare hook: what a prefix needs once, when the game's folder was just written.
                // The begin half marked the folder before this ran, so a setup that failed or was cut short gives the mark back.
                marked
                    .run_setup(
                        ctx.failed_setups(),
                        super::setup::legendary_setup(ctx, &self.hosts.runner, self, app_name, log),
                    )
                    .await?;
            }

            let finish_args: PrepareWineFinishArgs = serde_json::from_value(json!({
                "runner": "legendary",
                "appName": game_info["app_name"],
                "title": game_info["title"],
                "installPath": game_info["install"]["install_path"].as_str(),
                "folderName": game_info.get("folder_name").filter(|v| v.is_string()),
                "settings": settings,
                "storedSettings": stored,
                "prefixUpdated": begin.prefix_updated,
                "mergesTier1Env": true,
                "isGog": false,
                "cometSupport": gamelib_engine::config::global_settings(&ctx.launch.engine)
                    .get("experimentalFeatures")
                    .and_then(|f| f.get("cometSupport"))
                    .and_then(Value::as_bool),
            }))
            .map_err(|_| failed("prepareWineLaunch: the game's facts are not readable"))?;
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

    fn wine_path<'a>(
        &'a self,
        win_path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, LaunchError>> {
        Box::pin(async move {
            let view = settings_view(settings)?;
            Ok(wine_path(
                &self.ctx.launch,
                WinePathArgs {
                    path: win_path.to_string(),
                    game_settings: view,
                    variant: VariantArg::Unix,
                },
                self.wine_host(),
            )
            .await)
        })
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
                Runner::Legendary,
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
                    runner: "legendary".to_string(),
                },
            )
            .await
            .map_err(failed)?;
            Ok(answer.as_str().map(str::to_string))
        })
    }

    fn wine_flags(&self, settings: &Value, wrapper: &str) -> Result<WineFlags, LaunchError> {
        let view = settings_view(settings)?;
        get_wine_flags(&self.ctx.launch.wine, &view, self.wine_host(), wrapper)
            .map_err(wine_flags_error)
    }

    fn is_overlay_enabled<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            eos::is_enabled_reporting(
                &self.ctx,
                &self.hosts.runner,
                Some(app_name),
                eos::Report::Silent,
            )
            .await
            .unwrap_or(false)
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
    ) -> SeamFuture<'a, Result<(), LaunchError>> {
        Box::pin(async move {
            let view = settings_view(&request.game_settings)?;
            // `deps.commandRunner.runWineCommand`: the plain runner, which creates a missing prefix, builds the
            // environment and runs the command. It answers a refusal as an empty result, never a throw.
            let args = WineCommandArgs {
                game_settings: Some(view),
                command_parts: request.command_parts,
                wait: request.wait,
                proton_verb: request.proton_verb,
                game_install_path: request.game_install_path,
                ..WineCommandArgs::default()
            };
            run_wine_command(&self.ctx.launch.wine, args, self.wine_host()).await;
            Ok(())
        })
    }
}
