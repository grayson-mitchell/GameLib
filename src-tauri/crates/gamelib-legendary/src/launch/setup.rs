//! `legendarySetup` (the store's `prepareLaunch` hook): what a Wine prefix needs once, the first time it is created or
//! updated for a game, run from `prepare_wine_launch` between the begin and the finish halves.
//!
//! The order is the TS one: the `redist` status, the `HKEY_CLASSES_ROOT\com.epicgames.launcher` key, the game's
//! prerequisites installer (a Windows install that is not EA or Ubisoft managed), the EA App or Ubisoft Connect
//! installer, then the EOS overlay on Linux. A prerequisites lookup or run that fails is logged and the setup goes on; the
//! key write and the overlay check are not in a `try`, so their failure is the hook's.

use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::builders::wrappers::split;
use gamelib_launch::runner::call_runner::{join_path, RunnerHost};
use gamelib_log::Level;
use serde_json::{json, Value};

use super::{get_game_info, GameLogWriter, LaunchError, LaunchSteps, WineCommandRequest};
use crate::ctx::{LegendaryCtx, Platform};
use crate::eos::{self, EosError};
use crate::library;

/// The platforms legendary names a Windows install.
const WIN_PLATFORMS: [&str; 3] = ["Windows", "Win32", "windows"];

fn eos_failure(error: EosError, op: &str) -> LaunchError {
    LaunchError::new(format!("Error: {}", error.text(op)))
}

/// What a failed overlay step means for the launch: `None` for one that went silent and was ended, because the game runs
/// without its overlay and a wedged check must not stop it (91.2 review WR-06). Any other failure ends the launch, as in the TS.
fn overlay_failure(error: EosError, op: &str) -> Option<LaunchError> {
    match error {
        EosError::TimedOut(_) => None,
        other => Some(eos_failure(other, op)),
    }
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// Enables the overlay in the game's prefix when it is installed and not enabled yet. `Err` names the call that failed.
async fn enable_overlay(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    log: &GameLogWriter,
) -> Result<(), (EosError, &'static str)> {
    // A launch asks quietly: a first launch has no prefix yet, and the launch's own flow reports (D-54).
    let enabled = eos::is_enabled_reporting(ctx, host, Some(app_name), eos::Report::Silent)
        .await
        .map_err(|e| (e, "isEnabled"))?;
    if enabled {
        return Ok(());
    }
    let status = eos::status(ctx).map_err(|e| (e, "getStatus"))?;
    if status["isInstalled"].as_bool() == Some(true) {
        log.info("EOS Overlay: Enabling");
        eos::enable_reporting(ctx, host, app_name, eos::Report::Silent)
            .await
            .map_err(|e| (e, "enable"))?;
    } else {
        log.info("EOS Overlay: Not Installed");
    }
    Ok(())
}

/// One `runWineCommand` of the setup: waited on, under the `run` verb.
fn request(
    settings: &Value,
    parts: Vec<String>,
    install_path: Option<String>,
) -> WineCommandRequest {
    WineCommandRequest {
        command_parts: parts,
        game_settings: settings.clone(),
        game_install_path: install_path,
        wait: true,
        proton_verb: Some("run".to_string()),
    }
}

/// The prerequisites installer the game's cached install info names, as the words `runWineCommand` runs: the installer
/// under the install folder, then its arguments split as a shell would. `Ok(None)` when there is nothing to run.
fn prerequisites_command(
    ctx: &LegendaryCtx,
    info: &Value,
    install_path: &str,
) -> Result<Option<Vec<String>>, String> {
    let prerequisites = &info["manifest"]["prerequisites"];
    if !js_truthy(prerequisites) {
        return Ok(None);
    }
    // `prerequisites.path.length`: a missing path is a TypeError, which the surrounding `try` logs.
    let Some(path) = prerequisites.get("path").and_then(Value::as_str) else {
        return Err(
            "TypeError: Cannot read properties of undefined (reading 'length')".to_string(),
        );
    };
    if path.is_empty() {
        return Ok(None);
    }
    let args = text_of(prerequisites, "args").unwrap_or_default();
    let mut parts = vec![join_path(
        ctx.platform == Platform::Windows,
        install_path,
        path,
    )];
    parts.extend(split(args).map_err(|e| format!("Error: {}", e.message()))?);
    Ok(Some(parts))
}

/// `legendarySetup(deps, appName, logWriter)`.
pub async fn legendary_setup(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    steps: &dyn LaunchSteps,
    app_name: &str,
    log: &GameLogWriter,
) -> Result<(), LaunchError> {
    // `getGameInfo` answers an empty object for a game it does not know, so the TS early return is never taken.
    let game_info = get_game_info(ctx, app_name)?;

    ctx.launch.engine.emitter.emit(
        "gameStatusUpdate",
        vec![json!({
            "appName": app_name,
            "runner": "legendary",
            "status": "redist",
            "context": "EPIC",
        })],
    );

    let settings = steps.game_settings(app_name);

    // Fixes games like Fallout New Vegas and Dishonored: Death of the Outsider.
    steps
        .run_wine_command(request(
            &settings,
            vec![
                "reg".to_string(),
                "add".to_string(),
                "HKEY_CLASSES_ROOT\\com.epicgames.launcher".to_string(),
                "/f".to_string(),
            ],
            None,
        ))
        .await?;

    let ea_managed = game_info.get("isEAManaged").is_some_and(js_truthy);
    let ubisoft_managed = game_info.get("isUbisoftManaged").is_some_and(js_truthy);
    let install_path = game_info["install"]
        .get("install_path")
        .and_then(Value::as_str)
        .map(str::to_string);

    if let Some(platform) = text_of(&game_info["install"], "platform")
        .filter(|p| WIN_PLATFORMS.contains(p) && !ea_managed && !ubisoft_managed)
    {
        let outcome: Result<(), String> = async {
            let info = library::get_install_info(ctx, host, app_name, platform).await?;
            let info = info.to_value();
            if let Some(parts) =
                prerequisites_command(ctx, &info, install_path.as_deref().unwrap_or_default())?
            {
                steps
                    .run_wine_command(request(&settings, parts, install_path.clone()))
                    .await
                    .map_err(|e| e.general)?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = outcome {
            // An `Error` rendered by a template literal is `Error: <message>`; a thrown install-info failure carries
            // its message only.
            let rendered = if error.starts_with("Error: ") || error.starts_with("TypeError: ") {
                error
            } else {
                format!("Error: {error}")
            };
            ctx.log_as(
                gamelib_log::Prefix::General,
                Level::Error,
                &format!("getInstallInfo failed with {rendered}"),
            );
        }
    }

    if ea_managed {
        let installer = join_path(
            ctx.platform == Platform::Windows,
            &ctx.paths.redist_dir.to_string_lossy(),
            "EAappInstaller.exe",
        );
        if let Err(error) = steps
            .run_wine_command(request(
                &settings,
                vec![
                    installer,
                    "EAX_LAUNCH_CLIENT=0".to_string(),
                    "IGNORE_INSTALLED=1".to_string(),
                ],
                None,
            ))
            .await
        {
            ctx.log(
                Level::Error,
                &format!("Failed to run EA App installer {}", error.general),
            );
        }
    } else if ubisoft_managed {
        let installer = join_path(
            ctx.platform == Platform::Windows,
            &ctx.paths.redist_dir.to_string_lossy(),
            "UbisoftConnectInstaller.exe",
        );
        if let Err(error) = steps
            .run_wine_command(request(&settings, vec![installer, "/S".to_string()], None))
            .await
        {
            ctx.log(
                Level::Error,
                &format!("Failed to run Ubisoft installer {}", error.general),
            );
        }
    }

    // We only want to enable the EOS Overlay on Linux: on Windows the overlay is installed globally and on macOS it
    // does not work.
    if ctx.platform == Platform::Linux {
        if let Err((error, op)) = enable_overlay(ctx, host, app_name, log).await {
            match overlay_failure(error, op) {
                Some(failure) => return Err(failure),
                None => ctx.log(
                    Level::Warning,
                    "EOS Overlay: the check timed out, launching without it",
                ),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_overlay_step_that_timed_out_lets_the_launch_go_on() {
        let timed_out = EosError::TimedOut("legendary_eos-overlay:idle-timeout".to_string());
        assert!(overlay_failure(timed_out, "isEnabled").is_none());
        let failure = overlay_failure(EosError::Run("no such file".to_string()), "isEnabled");
        assert_eq!(failure.unwrap().general, "Error: no such file");
        assert!(overlay_failure(EosError::Failed, "enable").is_some());
    }
}
