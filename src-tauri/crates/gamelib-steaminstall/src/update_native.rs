//! Update for a Steam-registered game (90.1-17, SC1), ported from `updateNative.ts`
//! `updateRegisteredSteamGame` and replayed from golden/update_native.
//!
//! Steam does the update (Phase 74, D-12). With the opt-in macOS InstallApp setting on, the running
//! client is asked through the bridge helper; otherwise (or when InstallApp is unavailable) the game's
//! page in the Steam library is opened, where Steam shows its Update button. The ACF only learns of an
//! update once Steam runs, so a PICS-stale registered game with Steam closed is handed off rather than
//! reported current. Either way the ACF is then polled so progress shows as "Updating..." (D-11).
//!
//! The setting is the shell's to read (the TS `isSteamExperimentalInstallAppEnabled`, its one reader)
//! and arrives in [`UpdateNativeArgs::experimental_install_app`]. The cached update state is the 89
//! owner's ([`LibOwner::update_state`]); the only write is its invalidation through
//! [`LibOwner::op`] (D-17).
//!
//! [`LibOwner::update_state`]: crate::ports::LibOwner::update_state
//! [`LibOwner::op`]: crate::ports::LibOwner::op

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::delete::is_numeric_app_id;
use crate::helper::{request_install_app, InstallAppOutcome};
use crate::install::start_install_poll;
use crate::location::resolve_steam_library_root;
use crate::ports::InstallCtx;
use crate::select::js;
use crate::update::{invalidate_update_state, read_acf_update_state, AcfSource, UpdateSettings};

/// What an update payload that does not decode answers.
pub const INVALID_ARGS: &str = "invalid-args";

/// StateFlags bit 4: "fully installed".
const STATE_FLAG_FULLY_INSTALLED: i64 = 0x4;

/// The `updateRegisteredSteamGame` op's input. `experimental_install_app` is the
/// `steamExperimentalInstallApp` setting the shell read.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateNativeArgs {
    pub app_id: String,
    #[serde(default)]
    pub experimental_install_app: bool,
}

impl UpdateNativeArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<UpdateNativeArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())
    }
}

fn error_result(error: impl Into<String>) -> Value {
    json!({ "status": "error", "error": error.into() })
}

/// `String(runningAppId)` for the integer the running read answers.
fn format_running(running: f64) -> String {
    if running.fract() == 0.0 && running.abs() < 1e15 {
        format!("{}", running as i64)
    } else {
        running.to_string()
    }
}

/// The ACF member `key` as a string, `None` when absent or not a string.
fn text<'a>(fields: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

/// `isAcfUpdatePending`: bit 2 (update required), a real target build, or a scheduled auto-update with
/// bytes still to fetch.
pub(crate) fn is_acf_update_pending(fields: &Map<String, Value>) -> bool {
    const STATE_FLAG_UPDATE_REQUIRED: i64 = 0x2;
    let flags = js::to_number(fields.get("stateFlags")) as i64;
    if flags & STATE_FLAG_UPDATE_REQUIRED != 0 {
        return true;
    }
    let buildid = text(fields, "buildid").unwrap_or_default();
    if let Some(target) = text(fields, "targetBuildId") {
        if !target.is_empty() && target != "0" && target != buildid {
            return true;
        }
    }
    js::to_number(fields.get("scheduledAutoUpdate")) > 0.0
        && js::to_number(fields.get("bytesToDownload"))
            > js::to_number(fields.get("bytesDownloaded"))
}

/// `startUpdatePoll`: the update-aware poll after the update was handed to Steam. True when that poll
/// owns the terminal status (the queue then sends no `done` of its own). The hand-off has happened, so
/// a rejected start is logged and reported as not owned, never as an error (80-REVIEW C-WR-03).
fn start_update_poll(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    awaiting: &Value,
) -> bool {
    let options = json!({ "delegatedToSteamClient": true, "awaitingUpdate": awaiting });
    match start_install_poll(ctx, settings, app_id, options) {
        Ok(owned) => owned == Value::Bool(true),
        Err(_) => {
            log::warn!(
                "SteamGame: update poll start failed for appId {app_id} after the Steam hand-off"
            );
            false
        }
    }
}

fn handed_off(owned: bool) -> Value {
    json!({ "status": "done", "handedOffToSteam": owned })
}

/// The `title` param of the update refusals: the owner entry's title, else the app id. A title is value
/// text, so it is placed as given (T-95.3-04), as the TS `escapeValue: false` did; the string goes to an
/// InstallResult `error`, which an ERROR frame escapes itself.
fn title_params(ctx: &InstallCtx, app_id: &str) -> Map<String, Value> {
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|entry| {
            entry
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| app_id.to_string());
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title));
    params
}

/// `updateRegisteredSteamGame`, branch for branch. Answers the TS `InstallResult`: `{ status: 'error',
/// error }` for a running game, an invalid app id, a game with no install record (no readable ACF and no
/// known target build, 90.5-03) or an InstallApp refusal; `{ status: 'done' }` for a game already current; `{ status: 'done', handedOffToSteam }` after a hand-off to Steam.
pub fn update_registered_game(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &UpdateNativeArgs,
) -> Value {
    let app_id = args.app_id.as_str();

    // T-03-01: the URL is built only from a numeric app id. Checked first (90.5-03): an id that can never
    // name a running game costs no poll-crate round trip.
    if !is_numeric_app_id(app_id) {
        log::warn!(
            "SteamGame: rejected a non-numeric appId; not constructing a steam:// URL (T-03-01)"
        );
        return error_result(format!("Invalid Steam appId {app_id}"));
    }

    // `readRunningAppId` (not strict): an unreadable registry reads as nothing running. It asks about this game, since
    // macOS otherwise answers the lowest of the games running.
    let running = ctx
        .poll
        .op(
            "steampoll_read_running_app_id",
            json!({ "strict": false, "appId": app_id }),
        )
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if running != 0.0 && format_running(running) == app_id {
        // Owner decision 3a: the copy names the game.
        let params = title_params(ctx, app_id);
        return error_result(ctx.catalog.t_unescaped(
            "gamelib:steam.update.refusedRunning",
            "Quit {{title}} before updating it.",
            &params,
        ));
    }

    let url = format!("steam://nav/games/details/{app_id}");

    let acf = read_acf_update_state(ctx, settings, app_id, AcfSource::Native);
    let known_target = ctx.owner.update_state(app_id).and_then(|state| {
        state
            .get("targetBuild")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    // 90.5-03: with no install record and no known target nothing says the game is installed, so there
    // is no update to hand to Steam and no build to poll from. Fail closed: no `steam://` open, no poll.
    if acf.is_none() && known_target.is_none() {
        log::warn!(
            "SteamGame: no readable ACF and no known target build for appId {app_id}; not handing an update to Steam"
        );
        let params = title_params(ctx, app_id);
        return error_result(ctx.catalog.t_unescaped(
            "gamelib:steam.update.noManifest",
            "Steam has no install record for {{title}}, so it can't be updated. Verify or reinstall the game.",
            &params,
        ));
    }
    let buildid = acf.as_ref().and_then(|f| text(f, "buildid"));
    let pics_says_newer = known_target.is_some() && known_target.as_deref() != buildid;
    let acf_pending = acf.as_ref().is_some_and(is_acf_update_pending);

    if let Some(fields) = &acf {
        let fully_installed =
            js::to_number(fields.get("stateFlags")) as i64 & STATE_FLAG_FULLY_INSTALLED != 0;
        if !acf_pending && fully_installed && !pics_says_newer {
            log::info!(
                "SteamGame: appId {app_id} is already current (build {}); nothing to hand to Steam",
                buildid.unwrap_or_default()
            );
            // A refusal is logged by `update.rs`; the game is current either way.
            let _ = invalidate_update_state(ctx, app_id);
            return json!({ "status": "done" });
        }
        if !acf_pending && pics_says_newer {
            log::info!(
                "SteamGame: appId {app_id} ACF says current (build {}) but Steam has build {}; handing the update to Steam",
                buildid.unwrap_or_default(),
                known_target.as_deref().unwrap_or_default()
            );
        }
    }

    let from_build = buildid.unwrap_or_default().to_string();
    // UAT 19: with Steam closed the ACF's TargetBuildID equals buildid until Steam itself sees the
    // update, so on the ACF-says-current path the PICS target is the only real one. WR-02: a target
    // equal to buildid (pending through StateFlags bit 2 alone) is no target.
    let acf_target = acf.as_ref().and_then(|f| {
        let target = text(f, "targetBuildId")?;
        (!target.is_empty() && target != "0" && Some(target) != text(f, "buildid"))
            .then(|| target.to_string())
    });
    let target_build = if pics_says_newer && !acf_pending {
        known_target.clone()
    } else {
        acf_target.or_else(|| known_target.clone())
    };
    let mut awaiting = json!({ "fromBuild": from_build });
    if let Some(target) = &target_build {
        awaiting["targetBuild"] = json!(target);
    }

    if args.experimental_install_app {
        let library = resolve_steam_library_root(&settings.default_steam_path, None);
        match request_install_app(ctx, app_id, library.as_deref()) {
            InstallAppOutcome::Ok { .. } => {
                log::info!("SteamGame: Steam is updating appId {app_id} via InstallApp");
                return handed_off(start_update_poll(ctx, settings, app_id, &awaiting));
            }
            InstallAppOutcome::Error { code } => {
                log::error!(
                    "SteamGame: Steam refused InstallApp update for appId {app_id} (EAppUpdateError {code})"
                );
                return error_result(format!(
                    "Steam refused the update of {app_id} (EAppUpdateError {code})"
                ));
            }
            InstallAppOutcome::Unavailable { reason } => {
                log::info!(
                    "SteamGame: InstallApp unavailable for appId {app_id} ({reason}); handing the update off to the Steam client"
                );
                // UAT 19 minor: Steam was closed, so the poll retries InstallApp once it is up.
                let mut retry = json!({ "attempts": 0 });
                if let Some(library) = library {
                    retry["libraryPath"] = json!(library);
                }
                awaiting["installAppRetry"] = retry;
            }
        }
    }

    log::info!("SteamGame: delegating update for appId {app_id} via {url}");
    if ctx.opener.open(&url).is_err() {
        // No poll: the TS rejected here, before any poll started (no Steam is behind the update).
        log::warn!("SteamGame: the steam:// link for the update of appId {app_id} did not open");
        return error_result(format!("Could not hand the update of {app_id} to Steam"));
    }
    handed_off(start_update_poll(ctx, settings, app_id, &awaiting))
}
