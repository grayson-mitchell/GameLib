//! Cyberpunk 2077's REDmod (`games.ts:850-930`, `library.ts:1809-1864`): the two CLI-only ops that list the installed mods and
//! save the mod configuration, and the deploy a modded launch runs before gogdl starts the game.
//!
//! **The deploy.** With the game's mods switched on and the `tools/redmod/bin` folder present, `redMod.exe deploy
//! -reportProgress -root <install> -mod <name> ...` runs first: on Windows the program itself (a `spawnAsync` in the tool's
//! folder, Helper class), elsewhere through Wine in the game's own prefix (`-root` is then the Wine path of the install
//! folder). The mods it loads are the configured ones that are installed; none configured loads every installed one, in name
//! order. The tool's output is written to the game's own launch log; a deploy that fails stops the launch with a dialog and the
//! answer `false`.
//! gogdl is then run for the REDmod launcher task (`--prefer-task 0`, see [`super::argv`]).

use std::path::Path;

use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::steps::{CommandOutput, GameLogWriter, LaunchError, LaunchSteps, WineCommandRequest};
use super::{log_gog, show_error_dialog};
use crate::ctx::{GogCtx, Platform};
use crate::game::uninstall::{installed_list, is_app};
use crate::library::overlay::{game_info, refresh_installed};
use crate::library::{installed_edit, write_installed};

/// Cyberpunk 2077's product id.
pub const CYBERPUNK: &str = super::argv::CYBERPUNK_APP;

/// `getCyberpunkMods`: the folders of the installed game's `mods` folder that hold an `info.json`, in name order. A game that
/// is not installed, or has no `mods` folder, has none.
pub fn cyberpunk_mods(ctx: &GogCtx) -> Vec<String> {
    let install_path = game_info(ctx, CYBERPUNK)
        .and_then(|info| {
            info.get("install")
                .and_then(|install| install.get("install_path"))
                .and_then(Json::as_str)
                .map(str::to_string)
        })
        .filter(|path| !path.is_empty());
    let Some(install_path) = install_path else {
        return Vec::new();
    };
    let mods = Path::new(&install_path).join("mods");
    let Ok(entries) = std::fs::read_dir(&mods) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir() && entry.path().join("info.json").exists())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `setCyberpunkModConfig`: records whether the mods are switched on and which to load in the installed record, and pushes
/// the game (`pushGameToLibrary`). A game that is not installed is left alone.
pub fn set_cyberpunk_mod_config(ctx: &GogCtx, enabled: bool, mods_to_load: &[String]) {
    if game_info(ctx, CYBERPUNK).is_none() {
        return;
    }
    let edit = installed_edit();
    let mut list = installed_list(ctx);
    let Some(at) = list.iter().position(|record| is_app(record, CYBERPUNK)) else {
        return;
    };
    if let Json::Obj(record) = &mut list[at] {
        record.insert_js(
            "cyberpunk",
            Json::from(json!({ "modsEnabled": enabled, "modsToLoad": mods_to_load })),
        );
    }
    write_installed(ctx, list);
    drop(edit);
    refresh_installed(ctx);
    if let Some(game) = game_info(ctx, CYBERPUNK) {
        ctx.emitter()
            .emit("pushGameToLibrary", vec![game.to_value()]);
    }
}

/// What the deploy decided for the launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deploy {
    /// Go on and run gogdl; `prefer_task` adds `--prefer-task 0` (the deploy ran).
    Continue { prefer_task: bool },
    /// The launch ends here with this answer (the game was not started).
    Stop(bool),
}

/// The line REDmod prints to stderr when the deploy worked.
const DEPLOY_SUCCEEDED: &str = "deploy has succeeded";

/// Whether the deploy failed: the tool exited with an error, or said something on stderr that is not its success line. The TS read
/// the success line as the failure (`gog-redmod-success-launches-the-game`, D-13 (a)): a deploy that worked showed the failure
/// dialog and started no game, and one that failed went on to start it.
pub fn deploy_failed(output: &CommandOutput) -> bool {
    output.code.is_some_and(|code| code != 0)
        || (!output.stderr.trim().is_empty() && !output.stderr.contains(DEPLOY_SUCCEEDED))
}

/// The REDmod deploy of a modded launch (`games.ts:850-930`).
pub async fn deploy(
    ctx: &GogCtx,
    steps: &dyn LaunchSteps,
    writer: &GameLogWriter,
    install_path: &str,
    settings: &Value,
    mods_to_load: &[String],
) -> Result<Deploy, LaunchError> {
    let windows = ctx.platform == Platform::Windows;
    // `join(installPath, 'tools', 'redmod', 'bin')`: the host's own separators, as the TS `path.join` used.
    let start_folder = Path::new(install_path)
        .join("tools")
        .join("redmod")
        .join("bin")
        .to_string_lossy()
        .into_owned();
    if !Path::new(&start_folder).exists() {
        log_gog(ctx, Level::Error, "Unable to start modded game");
        return Ok(Deploy::Continue { prefer_task: false });
    }
    let install_directory = if windows {
        install_path.to_string()
    } else {
        steps.wine_path_win(install_path, settings).await?
    };

    let available = cyberpunk_mods(ctx);
    let mut able: Vec<String> = mods_to_load
        .iter()
        .filter(|name| available.contains(name))
        .cloned()
        .collect();
    if mods_to_load.is_empty() && !available.is_empty() {
        log_gog(
            ctx,
            Level::Warning,
            "No mods selected to load, loading all in alphabetic order",
        );
        able.extend(available);
    }

    let mut command = vec![
        "redMod.exe".to_string(),
        "deploy".to_string(),
        "-reportProgress".to_string(),
        "-root".to_string(),
        install_directory,
    ];
    for name in &able {
        command.push("-mod".to_string());
        command.push(name.clone());
    }
    let output = if windows {
        steps
            .spawn_command(&command[0], &command[1..], &start_folder)
            .await?
    } else {
        steps
            .run_wine_command(WineCommandRequest {
                command_parts: command,
                game_settings: settings.clone(),
                game_install_path: Some(install_path.to_string()),
                wait: true,
                start_folder: Some(start_folder),
            })
            .await?
    };
    // The tool's output is the game's own log (`gog-redmod-logs-to-the-game-log-under-gog`, D-13 (d)): the TS also wrote its stdout
    // into `gamelib.log`, where nothing else of a game's output goes.
    writer.raw(&format!(
        "\nMods deploy log:\n{}\n\n{}\n\n\n",
        output.stdout, output.stderr
    ));
    if deploy_failed(&output) {
        show_error_dialog(
            ctx,
            "Mod deploy failed",
            &format!(
                "Following logs are also available in game log\n\nredMod log:\n {}\n\n\n{}",
                output.stdout, output.stderr
            ),
        );
        return Ok(Deploy::Stop(false));
    }
    Ok(Deploy::Continue { prefer_task: true })
}
