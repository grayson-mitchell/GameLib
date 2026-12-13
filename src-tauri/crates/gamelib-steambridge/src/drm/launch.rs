//! The DRM launch's preparation after the setup (`launchDrmModeGame` of `drmModeLaunch.ts`, Phase 97.1-10).
//!
//! [`prepare_drm_launch`] is the success path of that function up to the wine launch: the check that Mac Steam's
//! `steamclient.dylib` is on disk (the patched `lsteamclient.so` `dlopen`s it), the per-launch trace file, the `[bridge-drm]`
//! anchor and the two `C:\` paths. It answers a [`DrmReady`], which the head's one fire step starts. It does not launch,
//! sends no notice and no status: a refusal is a [`DrmStepError`] the seam reports ([`crate::drm::seam`]).
//!
//! The DRM boundary: nothing here edits a game exe or stands in for a client. The check reads one path and the trace file is
//! GameLib's own, under its own trace root.
//!
//! The overlay's DRM hand-off (`prepareOverlayTokens` for the DRM clone) is 97.2's (97.2 SC1): [`DrmReady`] carries no
//! overlay in 97.1.

use std::path::{Path, PathBuf};

use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_wine::wine_cmd::env::GameSettingsView;

use super::env::{drm_bottle_win_path, MAC_STEAM_CLIENT_SUBPATH};
use super::mode::{drm_step_error, format_bridge_drm_anchor, BridgeDrmAnchorFields, DrmStepError};
use super::setup::DrmLaunchReady;
use super::trace::prepare_drm_trace_file;
use crate::head::notices::DrmStep;
use crate::head::ports::{DrmReady, DrmSetupArgs};

/// What the launch preparation reads of the machine: GameLib's own home, the one existence check and the clock.
pub trait DrmLaunchPorts: Send + Sync {
    /// The user's home, which Mac Steam's client directory and the game's bottle sit under.
    fn user_home(&self) -> PathBuf;

    /// `existsSync`.
    fn file_exists(&self, path: &Path) -> bool;

    /// The launch's start in milliseconds (`Date.now()`): the trace file's and the wine log's shared stamp.
    fn now_ms(&self) -> u64;
}

/// The directory that holds Mac Steam's `steamclient.dylib`, under `user_home`.
pub fn mac_steam_client_dir(user_home: &Path) -> PathBuf {
    MAC_STEAM_CLIENT_SUBPATH
        .iter()
        .fold(user_home.to_path_buf(), |dir, part| dir.join(part))
}

fn bottle_stage(cause: &str) -> DrmStepError {
    drm_step_error(DrmStep::BottleStage, cause)
}

/// The settings the setup registered, as the head's settings view (`ready.bottleSettings`).
fn settings_of(ready: &DrmLaunchReady) -> Result<GameSettingsView, DrmStepError> {
    serde_json::from_value(ready.bottle_settings.clone())
        .map_err(|_| bottle_stage("DRM bottle settings are unreadable"))
}

/// `launchDrmModeGame` up to the wine launch: every check in the TypeScript's order, then the [`DrmReady`] the fire step
/// starts. The error is the step and cause the seam reports (`steam-not-running` for the missing dylib, `bottle-stage` for
/// the trace file, the anchor and the `C:\` path).
pub async fn prepare_drm_launch(
    ports: &dyn DrmLaunchPorts,
    ready: &DrmLaunchReady,
    args: &DrmSetupArgs,
) -> Result<DrmReady, DrmStepError> {
    let home = ports.user_home();
    let mac_dir = mac_steam_client_dir(&home);
    if !ports.file_exists(&mac_dir.join("steamclient.dylib")) {
        return Err(drm_step_error(
            DrmStep::SteamNotRunning,
            &format!(
                "Mac Steam's steamclient.dylib was not found in {}",
                mac_dir.display()
            ),
        ));
    }
    let trace = prepare_drm_trace_file(&args.app_folder, &args.app_id, ports.now_ms())
        .map_err(bottle_stage)?;
    let anchor_line = format_bridge_drm_anchor(&BridgeDrmAnchorFields {
        app_id: args.app_id.clone(),
        crossover: ready.anchor.crossover.clone(),
        client: ready.anchor.client.clone(),
        trace: trace.path.to_string_lossy().into_owned(),
    })
    .ok_or_else(|| bottle_stage("invalid [bridge-drm] anchor fields"))?;
    let game_win_path = drm_bottle_win_path(
        &bottle_dir(&home, &args.bottle_name).to_string_lossy(),
        &args.exe_path.to_string_lossy(),
    )
    .ok_or_else(|| bottle_stage("game exe is not under the bottle's drive_c"))?;
    Ok(DrmReady {
        settings: settings_of(ready)?,
        anchor_line,
        trace_file: trace.path,
        launch_id: trace.launch_id,
        helper_win_path: ready.bottle.helper_win_path.clone(),
        game_win_path,
        mac_steam_client_dir: mac_dir,
        launch_form: ready.launch_form.to_string(),
        steam_dir_host: ready.bottle.steam_dir_host.clone(),
        windows_dll_dir: ready.runner.windows_dll_dir.clone(),
        unix_dll_dir: ready.runner.unix_dll_dir.clone(),
        crossover: ready.anchor.crossover.clone(),
        client: ready.anchor.client.clone(),
    })
}
