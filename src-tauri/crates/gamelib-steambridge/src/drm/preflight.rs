//! The DRM arm's preflight (`gameBridgeLaunch.ts` and `gameEngineDialogs.ts`, Phase 97.1-10): what runs between the head's
//! hand-off and the setup, and every way it stops a launch.
//!
//! DRM mode stays CrossOver-only (phase 59): a clear message instead of a hang, never the built-in engine, never the engine
//! decision. In the TypeScript's order:
//!
//! 1. [`EnginePorts::reconcile_marker`]: persist the bottle's engine marker before CrossOver's demo-status probe adds a
//!    timestamp to `cxbottle.conf`, so a Staging bottle is never inferred as CrossOver (76 CR-01);
//! 2. [`drm_offline_precheck`] (phase 76, audit S9): offline, refuse up front when returning the bottle to CrossOver cannot
//!    happen, with the override hard-coded to `crossover`;
//! 3. the CrossOver pre-flight: not healthy is [`notify_crossover_required`]`('drm', ..)`;
//! 4. [`prepare_drm_bottle_for_crossover`]: the marker-keyed switch back to CrossOver; every refusal shows one dialog.
//!
//! Each refusal answers [`PreflightOutcome::Refused`] after sending the TypeScript's notice; the caller (the seam) sends the
//! terminal `done` exactly once (WR-01, Pitfall 7). A reply the engine could not give (a rejected call or a reply that is not
//! its shape) is a refusal with one warning and no notice: the TypeScript threw out of the launch body there.

use serde_json::{json, Value};

use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;

use crate::head::engine::{
    download_failed_text, offline_launch_certainly_blocked, prepare_bottle, OfflineFacts,
    OfflineRefusal, Prepared, STEAM_ENGINE_RUNNER,
};
use crate::head::known_fixes::settings_value;
use crate::head::notices::{
    drm_switch_refusal_text, notify_crossover_required, show_engine_dialog, CrossoverRequiredKind,
    PreflightKind,
};
use crate::head::ports::{DrmSetupArgs, EnginePorts, NoticePorts, SettingsSource};
use crate::head::settings::{bridge_bottle_settings, RunnerRegistry};
use gamelib_engine::offline::OfflineArm;

/// What the preflight decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightOutcome {
    /// Every check passed: the setup runs next.
    Proceed,
    /// The launch stops here. The notice has been sent; the caller sends the terminal `done`.
    Refused,
}

/// What the preflight reaches the world through: the engine, the notices, the settings the prepare request is composed from
/// and the head's runner registry.
pub struct PreflightPorts<'a> {
    pub engine: &'a dyn EnginePorts,
    pub notices: &'a dyn NoticePorts,
    pub settings: &'a dyn SettingsSource,
    pub runners: &'a RunnerRegistry,
}

/// The game's title (`getGameInfo().title`): the library's, else the app id.
fn title_of(notices: &dyn NoticePorts, app_id: &str) -> String {
    let title = notices.library_title(app_id);
    if title.is_empty() {
        app_id.to_string()
    } else {
        title
    }
}

/// `drmOfflinePrecheck`: the TCP path's offline up-front refusal for a DRM-mode launch (phase 76, audit S9, D-02/D-04). DRM
/// mode is CrossOver-only, so the override is hard-coded to `crossover` (the per-game override is ineffective here). Runs before
/// the CrossOver pre-flight; only refuses, never selects or switches anything.
pub async fn drm_offline_precheck(
    ports: &PreflightPorts<'_>,
    app_id: &str,
    bottle: &str,
    offline: bool,
) -> PreflightOutcome {
    if !offline {
        return PreflightOutcome::Proceed;
    }
    let pins = ports.engine.pin_facts(bottle);
    // An error in the lookup is "unknown", which never refuses (G25), so only `true` counts.
    let crossover_missing = matches!(
        ports
            .engine
            .is_crossover_missing(ports.engine.wine_bin_hints())
            .await,
        Ok(true)
    );
    let verdict = offline_launch_certainly_blocked(&OfflineFacts {
        offline,
        override_id: "crossover".to_string(),
        crossover_missing,
        marker_kind: pins.marker_kind,
        current_pin_installed: pins.current_pin_installed,
        restore_needs_absent_pin: pins.restore_needs_absent_pin,
    });
    let OfflineRefusal::Blocked(arm) = verdict else {
        return PreflightOutcome::Proceed;
    };
    let why = match arm {
        OfflineArm::CrossoverMissing => format!(
            "offline, CrossOver is missing and the built-in engine {} is not installed",
            pins.current_pin_id
        ),
        OfflineArm::RestoreNeedsPin => {
            "offline, and returning this bottle to CrossOver needs an engine pin that is not on disk"
                .to_string()
        }
    };
    ports.notices.warn(&format!(
        "SteamGame: appId {app_id} launch blocked before pre-flight: {why} ({})",
        arm.as_str()
    ));
    let body = download_failed_text(ports.notices, "offline");
    show_engine_dialog(
        ports.notices,
        app_id,
        &title_of(ports.notices, app_id),
        &body,
        "engine-download-failed",
    );
    PreflightOutcome::Refused
}

/// A healthy CrossOver pre-flight's two facts (`{ kind: 'healthy', binDir, build }`), as the engine answered them.
struct Healthy {
    build: Value,
    bin_dir: Value,
}

/// What the CrossOver pre-flight found.
enum Pre {
    Healthy(Healthy),
    NotHealthy(PreflightKind),
}

fn pre_from(reply: &Value) -> Option<Pre> {
    match reply.get("kind").and_then(Value::as_str)? {
        "healthy" => Some(Pre::Healthy(Healthy {
            build: reply.get("build").cloned().unwrap_or(Value::Null),
            bin_dir: reply.get("binDir").cloned().unwrap_or(Value::Null),
        })),
        word @ ("expired" | "broken" | "missing") => {
            Some(Pre::NotHealthy(PreflightKind::from_wire(word)))
        }
        _ => None,
    }
}

/// `prepareDrmBottleForCrossover` (phase 76, audit S9, D-01/D-03/D-05/D-06): after a healthy pre-flight, return the bottle to
/// CrossOver through the marker-based switch before a DRM-mode launch. No engine decision, no registry selection, no custom
/// ledger (the switch's own busy and game-running refusals are the guard). Silent on success; every refusal shows one dialog.
async fn prepare_drm_bottle_for_crossover(
    ports: &PreflightPorts<'_>,
    app_id: &str,
    bottle: &str,
    healthy: &Healthy,
) -> PreflightOutcome {
    let notices = ports.notices;
    let next = json!({
        "kind": "crossover",
        "reason": "cx-healthy",
        "crossoverBuild": healthy.build,
        "binDir": healthy.bin_dir,
    });
    let Ok(selection) = serde_json::from_value::<EngineSelection>(next.clone()) else {
        notices.warn(&format!(
            "SteamGame: appId {app_id} DRM launch could not read CrossOver's pre-flight; not launching"
        ));
        return PreflightOutcome::Refused;
    };
    let monitor_phase = ports.engine.monitor_phase(app_id).await;
    let crossover_settings = match bridge_bottle_settings(ports.settings, ports.runners, app_id) {
        Ok(view) => settings_value(&view),
        Err(word) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} bridge settings could not be composed: {word}"
            ));
            return PreflightOutcome::Refused;
        }
    };
    let request = json!({
        "key": app_id,
        "bottleName": bottle,
        "next": next,
        "monitorPhase": monitor_phase,
        "ownBottle": { "name": bridge_bottle_name_for(app_id) },
        "crossoverSettings": crossover_settings,
        "fallbackSettings": ports.settings.global_settings(),
        "registerSelection": true,
    });
    match prepare_bottle(ports.engine, &request, &selection, app_id, bottle).await {
        Ok(Prepared::Ok { changed }) => {
            // The switch's own status: a real engine switch is "setting up", not a stale "Downloading (100%)".
            if changed {
                notices.send_status(json!({
                    "appName": app_id,
                    "runner": STEAM_ENGINE_RUNNER,
                    "status": "engine-download",
                    "context": "setting-up",
                }));
            }
            PreflightOutcome::Proceed
        }
        Ok(Prepared::Refused { reason, detail }) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} DRM launch cannot switch the bottle back to CrossOver ({reason}: {detail}); not launching"
            ));
            let title = title_of(notices, app_id);
            let (body, tag) = drm_switch_refusal_text(notices, &reason, &title);
            show_engine_dialog(notices, app_id, &title, &body, tag);
            PreflightOutcome::Refused
        }
        Err(word) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} DRM launch could not prepare the bottle for CrossOver ({word}); not launching"
            ));
            PreflightOutcome::Refused
        }
    }
}

/// The whole preflight, in the TypeScript's order. See the module doc.
pub async fn run_preflight(ports: &PreflightPorts<'_>, args: &DrmSetupArgs) -> PreflightOutcome {
    let app_id = args.app_id.as_str();
    let bottle = args.bottle_name.as_str();
    if let Err(word) = ports.engine.reconcile_marker(bottle).await {
        ports.notices.warn(&format!(
            "SteamGame: appId {app_id} DRM launch could not reconcile the bottle's engine marker ({word}); not launching"
        ));
        return PreflightOutcome::Refused;
    }
    if drm_offline_precheck(ports, app_id, bottle, args.offline).await == PreflightOutcome::Refused
    {
        return PreflightOutcome::Refused;
    }
    let request = json!({
        "bottleName": bottle,
        "hintWineBins": ports.engine.wine_bin_hints(),
    });
    let reply = match ports.engine.preflight_crossover(request).await {
        Ok(reply) => reply,
        Err(word) => {
            ports.notices.warn(&format!(
                "SteamGame: appId {app_id} DRM launch could not run CrossOver's pre-flight ({word}); not launching"
            ));
            return PreflightOutcome::Refused;
        }
    };
    match pre_from(&reply) {
        None => {
            ports.notices.warn(&format!(
                "SteamGame: appId {app_id} DRM launch got a pre-flight it could not read; not launching"
            ));
            PreflightOutcome::Refused
        }
        Some(Pre::NotHealthy(kind)) => {
            notify_crossover_required(
                ports.notices,
                app_id,
                &title_of(ports.notices, app_id),
                CrossoverRequiredKind::Drm,
                kind,
            );
            PreflightOutcome::Refused
        }
        Some(Pre::Healthy(healthy)) => {
            prepare_drm_bottle_for_crossover(ports, app_id, bottle, &healthy).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pre_flight_reads_as_its_kind() {
        let healthy =
            pre_from(&json!({ "kind": "healthy", "build": "24.0.2", "binDir": "/cx/bin" }));
        assert!(matches!(healthy, Some(Pre::Healthy(h)) if h.build == json!("24.0.2")));
        for word in ["expired", "broken", "missing"] {
            assert!(matches!(
                pre_from(&json!({ "kind": word })),
                Some(Pre::NotHealthy(_))
            ));
        }
        assert!(pre_from(&json!({ "kind": "other" })).is_none());
        assert!(pre_from(&json!(null)).is_none());
    }
}
