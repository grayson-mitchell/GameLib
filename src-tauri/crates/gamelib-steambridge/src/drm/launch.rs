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
//! The overlay's DRM hand-off (`prepareOverlayTokens` for the DRM clone) is made by the DRM seam ([`crate::drm::seam`]) right
//! after this preparation (97.2-06): [`prepare_drm_launch`] answers a [`DrmReady`] with no overlay tokens, and the seam fills
//! them, because the overlay's policy, notices and paths are the head's overlay seam's and the DRM seam shares that one.

use std::path::{Path, PathBuf};

use gamelib_core::process::BoxFuture;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_wine::wine_cmd::env::GameSettingsView;

use super::env::{drm_bottle_win_path, MAC_STEAM_CLIENT_SUBPATH};
use super::mode::{drm_step_error, format_bridge_drm_anchor, BridgeDrmAnchorFields, DrmStepError};
use super::setup::DrmLaunchReady;
use super::trace::prepare_drm_trace_file;
use crate::head::notices::{notify_drm_mode_failed, setup_required, DrmStep, SetupReason};
use crate::head::ports::{DrmReady, DrmSetupArgs, NoticePorts};
use crate::helper::cloud_sync::{CloudVerdict, STALE_GUARD_MS};

/// What the launch preparation reads of the machine: GameLib's own home, the one existence check, the clock, the
/// other-session guard and the Steam Cloud download.
pub trait DrmLaunchPorts: Send + Sync {
    /// The user's home, which Mac Steam's client directory and the game's bottle sit under.
    fn user_home(&self) -> PathBuf;

    /// `existsSync`.
    fn file_exists(&self, path: &Path) -> bool;

    /// The launch's start in milliseconds (`Date.now()`): the trace file's and the wine log's shared stamp.
    fn now_ms(&self) -> u64;

    /// `steambridge_other_session` (96-17): whether a signed-in Mac Steam says another session of the account is playing now.
    /// Only a positive `playing` reading is `true`: an unreadable or failed reading answers `false`, as the TypeScript's guard
    /// did.
    fn other_session_playing(&self, app_id: &str) -> BoxFuture<bool>;

    /// The Steam Cloud download before the launch ([`crate::helper::cloud_sync::sync_before_launch`], 261230-vn4).
    /// It gates nothing here and never stops the launch.
    fn cloud_sync(&self, app_id: &str, offline: bool) -> BoxFuture<CloudVerdict>;
}

/// Why the launch preparation stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrmLaunchStop {
    /// Another session of the account is playing: Steam would refuse this launch's session.
    OtherSession,
    /// A step failed: the step and its cause.
    Failed(DrmStepError),
}

impl From<DrmStepError> for DrmLaunchStop {
    fn from(error: DrmStepError) -> DrmLaunchStop {
        DrmLaunchStop::Failed(error)
    }
}

/// Sends the notice of a stop (`otherSessionBlocksDrmLaunch` and `maybeNotifyDrmModeFailed`). A player is playing elsewhere:
/// the `steamBridgeSetupRequired` frame with `reason: 'other-session-playing'` and `fallbackAvailable: false` (the bottle
/// would only fight the other client; D-12: nothing reroutes to bottled Steam). Any other stop is a `drm-<step>` notice. Neither
/// marks the bridge failed. The terminal `done` is the caller's.
pub fn report_stop(notices: &dyn NoticePorts, app_id: &str, stop: &DrmLaunchStop) {
    match stop {
        DrmLaunchStop::OtherSession => {
            setup_required(notices, app_id, SetupReason::OtherSessionPlaying);
        }
        DrmLaunchStop::Failed(error) => {
            notify_drm_mode_failed(notices, app_id, error.step, &error.cause);
        }
    }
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

/// The other-session guard and `launchDrmModeGame` up to the wine launch: every check in the TypeScript's order, then the
/// [`DrmReady`] the fire step starts. The stop is the other-session guard, or the step and cause the seam reports
/// (`steam-not-running` for the missing dylib, `bottle-stage` for the trace file, the anchor and the `C:\` path).
///
/// The Steam Cloud download runs last, once nothing else can refuse the launch (261230-vn4). A download of 5 s or
/// more has the guard asked again.
pub async fn prepare_drm_launch(
    ports: &dyn DrmLaunchPorts,
    ready: &DrmLaunchReady,
    args: &DrmSetupArgs,
) -> Result<DrmReady, DrmLaunchStop> {
    if ports.other_session_playing(&args.app_id).await {
        return Err(DrmLaunchStop::OtherSession);
    }
    let home = ports.user_home();
    let mac_dir = mac_steam_client_dir(&home);
    if !ports.file_exists(&mac_dir.join("steamclient.dylib")) {
        // The TypeScript's cause named the directory (`... was not found in <dir>`), and the notice's log line carries the cause,
        // so the user's home reached `gamelib.log` (T-28-04, T-97.1-42). The directory is one fixed place under Mac Steam's own
        // app bundle; the sentence says what is missing and the dialog's step text says what to do.
        return Err(drm_step_error(
            DrmStep::SteamNotRunning,
            "Mac Steam's steamclient.dylib was not found",
        )
        .into());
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
    let mut launch = DrmReady {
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
        overlay_tokens: Vec::new(),
        cloud: CloudVerdict::NOT_ASKED,
    };
    let before = ports.now_ms();
    launch.cloud = ports.cloud_sync(&args.app_id, args.offline).await;
    // Another device may have started playing while the download ran.
    if ports.now_ms().saturating_sub(before) >= STALE_GUARD_MS
        && ports.other_session_playing(&args.app_id).await
    {
        return Err(DrmLaunchStop::OtherSession);
    }
    Ok(launch)
}
