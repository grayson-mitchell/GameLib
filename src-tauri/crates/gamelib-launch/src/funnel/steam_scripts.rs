//! The launch scripts of a Steam game GameLib starts itself (quick 261229-txd).
//!
//! The funnel never runs a Steam game, so its script steps never ran for one. A Steam launch that GameLib makes itself
//! (a launch without Steam, a bridged launch) runs the same scripts, from the same settings, with the same environment
//! block, through [`run_steam_script`]. A launch handed to Steam runs none.

use std::path::Path;

use gamelib_engine::config::{game_settings, global_settings};
use gamelib_log::{Level, Prefix};
use serde_json::Value;
use tokio::runtime::Handle;

use super::log::LaunchLog;
use super::run::{launch_script_args, tell_after_script_failed, tell_script_missing};
use crate::ctx::LaunchCtx;
use crate::runner::call_runner::RunnerHost;
use crate::runner::script::{run_script_for_game, ScriptStage, SCRIPT_MISSING, SCRIPT_STOPPED};
use crate::runner::RunnerName;

/// What the script needs to know about the launch besides the stored settings.
#[derive(Debug, Clone, Default)]
pub struct SteamScriptFacts {
    /// The library entry (`GameInfo`), `Value::Null` when there is none.
    pub game_info: Value,
    /// The bottle a bridged game runs in. `None` for a native game, which has no prefix.
    pub prefix: Option<String>,
}

/// The crate's own runtime, for work a plain thread starts and does not wait for. `None` when it could not be built.
pub fn background() -> Option<Handle> {
    crate::runtime().ok().map(|rt| rt.handle().clone())
}

/// Runs `app_id`'s script of `stage` to its exit. `Ok` also for a game with no script of that stage and for a script
/// that exits non-zero. `Err` is a script that could not be started or was stopped by the quit; a missing before script
/// and an after script that could not be started also show the funnel's dialog, which is not waited for.
pub async fn run_steam_script(
    ctx: &LaunchCtx,
    host: &RunnerHost,
    stage: ScriptStage,
    app_id: &str,
    facts: &SteamScriptFacts,
) -> Result<(), String> {
    let settings = Value::Object(game_settings(
        &ctx.engine,
        &ctx.engine.settings_facts,
        app_id,
    ));
    let runner = RunnerName::Steam;
    let title = facts
        .game_info
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(app_id)
        .to_string();
    let Some(mut args) =
        launch_script_args(stage, runner, app_id, &title, &facts.game_info, &settings)
    else {
        return Ok(());
    };
    // The settings' prefix is the one other stores' games run in, never this game's.
    args.prefix = facts.prefix.clone();
    // A working directory that is gone would fail the spawn of a script that is there.
    args.install_path = args.install_path.filter(|dir| Path::new(dir).is_dir());

    let disable_logs = global_settings(&ctx.engine)
        .get("disableLogs")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut log = LaunchLog::open(
        ctx.log_sink.clone(),
        app_id,
        runner,
        disable_logs,
        args.verbose,
    );
    // The launch owns the log's rotation; a script only appends.
    log.take_back(true);
    log.write_raw(
        &format!(
            "Running script {} {title} ({})\n",
            stage.as_str(),
            args.script_path
        ),
        false,
    );
    args.log_target = args.verbose.then(|| log.hand_off().to_runner_hand_off());
    let path = args.script_path.clone();
    // No path in the general log (T-28-04).
    ctx.log_sink.general(
        Prefix::Backend,
        Level::Info,
        &format!("Steam {app_id}: running the {} script", stage.as_str()),
    );
    let Err(word) = run_script_for_game(ctx, args, host).await else {
        return Ok(());
    };
    ctx.log_sink.general(
        Prefix::Backend,
        Level::Warning,
        &format!(
            "Steam {app_id}: the {} script could not run{}",
            stage.as_str(),
            if word == SCRIPT_MISSING {
                " (the file is missing)"
            } else {
                ""
            }
        ),
    );
    if stage == ScriptStage::After {
        if word != SCRIPT_STOPPED {
            tell_after_script_failed(ctx, &title, &path);
        }
    } else if word == SCRIPT_MISSING {
        if let Some(tasks) = background() {
            let ctx = ctx.clone();
            tasks.spawn(async move { tell_script_missing(&ctx, &title, &path).await });
        }
    }
    Err(word)
}
