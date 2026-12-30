//! TCP engine selection (97-09, `selectLaunchEngine` of `bridgeLaunchNotices.ts`).
//!
//! A fresh pre-flight and engine decision for every TCP bridge launch (Phase 59 D-05/D-06/D-07/D-09/D-14/D-15):
//! [`select_launch_engine`] downloads the built-in engine on first need, registers the choice, prepares the bottle for
//! it and answers the bridge bottle settings every later spawn of the launch uses. The decision, the preflight, the
//! switch and the record are `gamelib-engine`'s ([`EnginePorts`]); what this module holds is the orchestration and the
//! refusal dialogs, in the TypeScript's order:
//!
//! 1. the offline refusal (G22/G25): offline, with the override `automatic` or `crossover`, some launches cannot start
//!    on any branch, so it refuses now ([`offline_launch_certainly_blocked`]);
//! 2. the Rust launch decision (`unavailable` is the `override-unavailable` dialog);
//! 3. the built-in engine download when the decision needs one;
//! 4. the selection check ([`validate_selection`]) and its registration;
//! 5. the bottle prepare, with its refusal arms;
//! 6. the decision's log lines, the recorded launch decision and the built-in-engine toast;
//! 7. the settings re-read ([`bridge_bottle_settings`]).
//!
//! **A refusal only explains** (D-07/D-09 of 59, kept): a refused launch selects nothing, routes nothing to bottled
//! Steam and launches nothing. Each refusal after the selection was registered clears it again; the caller owns the
//! launch's own `done` status and the clear every refused launch gets (`head::run`, 97-10). A rejected decision record
//! never stops a launch that is otherwise ready.
//!
//! **Nothing here spawns or arms a timer** (D-09's rule applied to the head): the download and the bottle switch are
//! `gamelib-engine` calls that hold their own `global()` shutdown registrants and spawn through `gamelib-proc`.
//!
//! Named delta: a rejected engine call prints the engine's fixed word where the TypeScript printed a JavaScript
//! `Error: <word>`, as `head::notices` does for the notice counter's refusal.

use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::ids::{parse_engine_override, AUTOMATIC, CROSSOVER};
use gamelib_engine::key::engine_key_for;
use gamelib_engine::offline::{
    offline_launch_certainly_blocked as engine_blocked, MarkerKind, OfflineArm, OfflineRefusalInput,
};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Map, Value};

use super::known_fixes::settings_value;
use super::notices::{show_engine_dialog, BOTTLE_BUSY, BOTTLE_BUSY_TAG};
use super::ports::{EnginePorts, EnsureOutcome, NoticePorts, SettingsSource};
use super::settings::{bridge_bottle_settings, RunnerRegistry};
use crate::verdict::{BridgeMode, BridgeVerdict, DrmWrapper, VerdictDrm};

/// The Steam runner id the shared engine state is keyed by (`STEAM_ENGINE_RUNNER`).
pub const STEAM_ENGINE_RUNNER: &str = "steam";

/// The word for an engine reply the head did not understand (`launchDecisionFrom` threw): a defect on the other side of
/// the wire, so the launch fails rather than running on a guess.
pub const REPLY_NOT_UNDERSTOOD: &str = "steambridge:head-engine-reply-not-understood";

/// What the head asks of the engine for one launch.
#[derive(Debug, Clone, Copy)]
pub struct EngineRequest<'a> {
    /// The Steam app id, which is also the engine key.
    pub app_id: &'a str,
    /// The game's title, for the dialogs and the toast.
    pub title: &'a str,
    /// The title's bridge bottle (`current.wineCrossoverBottle`).
    pub bottle: &'a str,
    /// The fresh offline reading taken at Play (the monitor's can be stale, 59-40).
    pub offline: bool,
}

/// What [`select_launch_engine`] answered.
#[derive(Debug, Clone)]
pub enum EngineChoice {
    /// The engine is chosen, registered and prepared: the bridge bottle settings every later spawn starts from.
    Ready(Box<GameSettingsView>),
    /// The launch is refused and has said why (or, for the silent arms, logged why). Nothing is selected, routed or
    /// launched; the caller sends the `done` status and clears the selection once more, as the TypeScript's did.
    Refused,
    /// A call the TypeScript let throw (a rejected engine op, a reply that was not understood, settings that could not
    /// be composed): the caller reports the launch as failed. The word is fixed, never a path (T-28-04).
    Failed(String),
}

// ---------------------------------------------------------------------------------------------
// The offline refusal
// ---------------------------------------------------------------------------------------------

/// What the offline refusal reads (`OfflineRefusalInput`).
#[derive(Debug, Clone)]
pub struct OfflineFacts {
    pub offline: bool,
    /// The parsed override id (`automatic`, `crossover`, `pinned:<id>` or `wine-manager:<version>`).
    pub override_id: String,
    /// `isCrossoverMissing`: an error in the lookup is "unknown", which never refuses (G25), so only `true` counts.
    pub crossover_missing: bool,
    pub marker_kind: Option<MarkerKind>,
    pub current_pin_installed: bool,
    pub restore_needs_absent_pin: bool,
}

/// The offline refusal's verdict (`{ blocked: false }` or `{ blocked: true, arm }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineRefusal {
    Allowed,
    Blocked(OfflineArm),
}

/// G25: whether an offline launch is certain to be blocked, from already-computed inputs (`offlineRefusal.ts`). No I/O,
/// so it cannot slow Play. The rule is `gamelib-engine`'s (`offline::offline_launch_certainly_blocked`, the same twin the
/// engine state reads), so the head and the game page cannot drift apart.
///
/// Arms: `crossover-missing` (CrossOver missing and override `automatic` needs the current pin, and the pin is absent;
/// that cannot succeed offline) and `restore-needs-pin` (a non-CrossOver marker whose restore needs an absent pin; with
/// override `automatic` and the current pin installed this does not refuse, an unhealthy CrossOver falls back to the
/// pin and a surviving DXVK copy needs no pin). It only ever refuses: it never selects an engine or routes to bottled
/// Steam.
pub fn offline_launch_certainly_blocked(facts: &OfflineFacts) -> OfflineRefusal {
    let input = OfflineRefusalInput {
        offline: facts.offline,
        override_id: facts.override_id.clone(),
        crossover_missing: facts.crossover_missing,
        marker_kind: facts.marker_kind,
        current_pin_installed: facts.current_pin_installed,
        restore_needs_absent_pin: facts.restore_needs_absent_pin,
    };
    engine_blocked(&input).map_or(OfflineRefusal::Allowed, OfflineRefusal::Blocked)
}

// ---------------------------------------------------------------------------------------------
// The selection check
// ---------------------------------------------------------------------------------------------

/// The check `setSteamEngineSelection` made before it registered a selection (T-87-93): the key must be a Steam app id,
/// and a non-CrossOver selection must name a wine and a wineserver binary that exist. `exists` answers `existsSync`.
pub fn validate_selection(
    app_id: &str,
    selection: &EngineSelection,
    exists: &dyn Fn(&str) -> bool,
) -> bool {
    if engine_key_for(STEAM_ENGINE_RUNNER, app_id).as_deref() != Some(app_id) {
        return false;
    }
    match selection.engine() {
        Some(engine) => exists(&engine.wine_bin) && exists(&engine.wineserver_bin),
        None => true,
    }
}

/// `engineLabelForLog`: what the selection-rejected line names.
fn label_for_log(selection: &EngineSelection) -> String {
    match selection {
        EngineSelection::Crossover { .. } => "crossover".to_string(),
        EngineSelection::Pinned { engine, .. } => format!("pinned {}", engine.label),
        EngineSelection::WineManager { engine, .. } => format!("wine-manager {}", engine.label),
    }
}

/// The reason word of a selection (`sel.reason`): the head reads it for the overlay's preparation, which decides from it
/// whether the engine pre-flight's probe left a stock wineserver up.
pub(crate) fn reason_of(selection: &EngineSelection) -> &str {
    match selection {
        EngineSelection::Crossover { reason, .. }
        | EngineSelection::Pinned { reason, .. }
        | EngineSelection::WineManager { reason, .. } => reason,
    }
}

// ---------------------------------------------------------------------------------------------
// The engine state facts
// ---------------------------------------------------------------------------------------------

/// `isDrmModeFromVerdict` (WR-07, WR-01): whether a persisted verdict means the engine override has no effect. A CEG
/// verdict wins whatever the mode says (a CEG launch is refused); otherwise a persisted `mode` decides; a title
/// installed before the mode was persisted is resolved from its steamstub scan. Read-only.
pub fn is_drm_mode_from_verdict(verdict: Option<&BridgeVerdict>) -> bool {
    let Some(verdict) = verdict else {
        return false;
    };
    if verdict.drm == Some(VerdictDrm::Ceg) {
        return true;
    }
    if let Some(mode) = verdict.mode {
        return mode == BridgeMode::SteamclientLayer;
    }
    verdict.scan.as_ref().and_then(|scan| scan.drm_wrapper) == Some(DrmWrapper::Steamstub)
}

/// `steamEngineStateFacts`: a Steam title's engine state as the values the engine's `engine_state_record_decision` takes.
/// `found_bottle` is where the bridge install lives (`findBridgeInstallBottle`). An override only applies in the
/// title's own per-game bottle, outside DRM mode; the overlay toggle applies to every bridge title (Phase 60 D-02); the
/// Wine tools apply only in the own bottle. (Not named for the bottled-Steam install entry, which `bottled_no_widening`
/// counts by name.)
pub fn engine_state_facts(app_id: &str, found_bottle: Option<&str>, drm_mode: bool) -> Value {
    let own = bridge_bottle_name_for(app_id);
    let in_own = found_bottle.is_some() && found_bottle == own.as_deref();
    json!({
        "bottle": found_bottle,
        "overrideEligible": found_bottle == own.as_deref() && !drm_mode,
        "overlayEligible": true,
        "wineToolsEligible": in_own,
        "prefixKind": "bottle",
        "perGameBottleName": own,
    })
}

// ---------------------------------------------------------------------------------------------
// The decision
// ---------------------------------------------------------------------------------------------

/// What the launch decision answered, narrowed (`launchDecisionFrom`). The selection and the preflight also travel
/// untouched, because the prepare and the record carry them as the engine answered.
pub(crate) enum Decision {
    Unavailable { override_id: String, detail: String },
    Use(Box<Chosen>),
}

pub(crate) struct Chosen {
    pub(crate) selection: EngineSelection,
    pub(crate) selection_value: Value,
    pub(crate) preflight: Value,
    pub(crate) pin_id: Option<String>,
    pub(crate) needs_download: bool,
    override_id: String,
    log_lines: Vec<String>,
}

fn string_member(reply: &Value, key: &str) -> Option<String> {
    reply.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Rust encodes the TypeScript `LaunchDecision` exactly (pinned by the crate's own tests): a reply that is neither of
/// its two shapes is a defect on the other side of the wire.
pub(crate) fn decision_from(reply: &Value) -> Result<Decision, String> {
    let bad = || REPLY_NOT_UNDERSTOOD.to_string();
    let object = reply.as_object().ok_or_else(bad)?;
    match object.get("kind").and_then(Value::as_str) {
        Some("unavailable") => Ok(Decision::Unavailable {
            override_id: string_member(reply, "override").unwrap_or_default(),
            detail: string_member(reply, "detail").unwrap_or_default(),
        }),
        Some("use") => {
            let selection_value = object
                .get("selection")
                .filter(|v| v.is_object())
                .ok_or_else(bad)?;
            let log_lines = object
                .get("logLines")
                .and_then(Value::as_array)
                .ok_or_else(bad)?;
            let selection: EngineSelection =
                serde_json::from_value(selection_value.clone()).map_err(|_| bad())?;
            Ok(Decision::Use(Box::new(Chosen {
                selection,
                selection_value: selection_value.clone(),
                preflight: object.get("preflight").cloned().unwrap_or(Value::Null),
                pin_id: object
                    .get("pin")
                    .and_then(|pin| pin.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                needs_download: object.get("needsDownload").and_then(Value::as_bool) == Some(true),
                override_id: string_member(reply, "override").unwrap_or_default(),
                log_lines: log_lines
                    .iter()
                    .filter_map(|l| l.as_str().map(str::to_string))
                    .collect(),
            })))
        }
        _ => Err(bad()),
    }
}

/// The bottle prepare's answer (`PrepareOutcome`).
pub(crate) enum Prepared {
    Ok { changed: bool },
    Refused { reason: String, detail: String },
}

fn prepared_from(reply: &Value) -> Result<Prepared, String> {
    let bad = || REPLY_NOT_UNDERSTOOD.to_string();
    match reply.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(Prepared::Ok {
            changed: reply.get("changed").and_then(Value::as_bool) == Some(true),
        }),
        Some(false) => Ok(Prepared::Refused {
            reason: string_member(reply, "reason").ok_or_else(bad)?,
            detail: string_member(reply, "detail").unwrap_or_default(),
        }),
        None => Err(bad()),
    }
}

/// Detail Rust answers a restore whose DXVK source is missing (the switch refuses before any stop).
const NO_RESTORE_SOURCE: &str = "no DXVK source to restore";

/// `prepareBottle` (`engine/prepareBottle.ts`): the engine switch is Rust's; what cannot be one value crosses here. A
/// restore to CrossOver whose DXVK source is the pinned engine answers `dxvk-failed` ("no DXVK source to restore")
/// before it stops, installs or writes anything, so the bottle and its marker are exactly as they were; the pin is
/// made available and the call is made once more. A refusal stands otherwise.
pub(crate) async fn prepare_bottle(
    engine: &dyn EnginePorts,
    request: &Value,
    selection: &EngineSelection,
    app_id: &str,
    bottle: &str,
) -> Result<Prepared, String> {
    let first = prepared_from(&engine.prepare_bottle(request.clone()).await?)?;
    let restore_without_source = matches!(
        &first,
        Prepared::Refused { reason, detail }
            if reason == "dxvk-failed" && detail.starts_with(NO_RESTORE_SOURCE)
    ) && matches!(selection, EngineSelection::Crossover { .. });
    if !restore_without_source {
        return Ok(first);
    }
    let pin_id = engine.restore_pin_id(bottle);
    // The download's own answer is not read: a pin that did not arrive answers the second call's refusal again.
    let _ = engine.ensure_pinned_engine(&pin_id, app_id).await;
    prepared_from(&engine.prepare_bottle(request.clone()).await?)
}

// ---------------------------------------------------------------------------------------------
// The selection
// ---------------------------------------------------------------------------------------------

/// A port's error as a log token: the crate's own code (`engine_selection_clear:shutdown`, `steambridge:not-ready`: lowercase
/// words, digits, `-`, `_` joined by `:`) when `error` is exactly one, else a fixed word. Free text can carry a path or the user's home (T-28-04), so it is never
/// formatted into a line.
fn error_code(error: &str) -> &str {
    let mut words = error.split(':');
    let word_ok = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
    };
    let first_ok = words
        .next()
        .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_lowercase()) && word_ok(w));
    if error.len() <= 64 && first_ok && words.all(word_ok) {
        error
    } else {
        "unspecified"
    }
}

/// `dropEngineSelection`: the registry's selection for `app_id`, gone. A clear that does not arrive is logged and does
/// not stop the launch or its cleanup.
async fn drop_selection(engine: &dyn EnginePorts, notices: &dyn NoticePorts, app_id: &str) {
    if let Err(error) = engine.clear_selection(app_id).await {
        notices.warn(&format!(
            "engine: appId {app_id} clear-failed ({})",
            error_code(&error)
        ));
    }
}

/// A dialog and a toast for a refusal (`showEngineDialog`): `body` is plain text.
fn refuse(
    notices: &dyn NoticePorts,
    request: &EngineRequest<'_>,
    body: &str,
    tag: &str,
) -> EngineChoice {
    show_engine_dialog(notices, request.app_id, request.title, body, tag);
    EngineChoice::Refused
}

/// The "could not download the built-in engine" copy (`gamelib:steam.engine.downloadFailed`).
pub(crate) fn download_failed_text(notices: &dyn NoticePorts, reason: &str) -> String {
    let mut params = Map::new();
    params.insert("reason".to_string(), Value::String(reason.to_string()));
    notices.copy(
        "gamelib:steam.engine.downloadFailed",
        "GameLib couldn't download its built-in engine ({{reason}}). Check your connection and try again.",
        &params,
    )
}

/// A copy that names the game (`{{title}}`).
fn titled_text(notices: &dyn NoticePorts, key: &str, default: &str, title: &str) -> String {
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title.to_string()));
    notices.copy(key, default, &params)
}

/// The toast of an automatic fall back to the built-in engine (`gamelib:steam.engine.toast.*`).
fn fallback_toast_text(notices: &dyn NoticePorts, reason: &str) -> String {
    let none = Map::new();
    match reason {
        "cx-expired" => notices.copy(
            "gamelib:steam.engine.toast.cxExpired",
            "CrossOver trial expired \u{2014} using built-in engine",
            &none,
        ),
        "cx-broken" => notices.copy(
            "gamelib:steam.engine.toast.cxBroken",
            "CrossOver isn't working \u{2014} using built-in engine",
            &none,
        ),
        _ => notices.copy(
            "gamelib:steam.engine.toast.cxMissing",
            "CrossOver not found \u{2014} using built-in engine",
            &none,
        ),
    }
}

/// Phase 59 (D-05/D-06/D-07/D-09/D-14/D-15): a fresh pre-flight and engine decision for every TCP bridge launch.
/// Downloads the built-in engine on first need, registers the choice, prepares the bottle for it, and re-reads the
/// settings so every later spawn uses the registered engine. See the module for the order and the refusal rules.
///
/// `settings` and `runners` compose the answer ([`bridge_bottle_settings`]); a runner registered for the app (the DRM
/// and overlay arms) wins over the engine, as it did.
pub async fn select_launch_engine(
    engine: &dyn EnginePorts,
    notices: &dyn NoticePorts,
    settings: &dyn SettingsSource,
    runners: &RunnerRegistry,
    request: &EngineRequest<'_>,
) -> EngineChoice {
    select_launch_engine_reasoned(engine, notices, settings, runners, request)
        .await
        .0
}

/// [`select_launch_engine`], and the reason word of the selection this run registered (`None` when it registered none: a
/// refusal before the registration, or a failure). The head hands it to the overlay's preparation, which the TypeScript read
/// back from the selection registry (`engineSelectionView.get(appId).reason`).
pub(crate) async fn select_launch_engine_reasoned(
    engine: &dyn EnginePorts,
    notices: &dyn NoticePorts,
    settings: &dyn SettingsSource,
    runners: &RunnerRegistry,
    request: &EngineRequest<'_>,
) -> (EngineChoice, Option<String>) {
    let mut reason = None;
    let choice = match select(engine, notices, settings, runners, request, &mut reason).await {
        Ok(choice) => choice,
        Err(word) => EngineChoice::Failed(word),
    };
    (choice, reason)
}

async fn select(
    engine: &dyn EnginePorts,
    notices: &dyn NoticePorts,
    settings: &dyn SettingsSource,
    runners: &RunnerRegistry,
    request: &EngineRequest<'_>,
    registered_reason: &mut Option<String>,
) -> Result<EngineChoice, String> {
    let app_id = request.app_id;
    let bottle = request.bottle;
    let stored_override = engine.stored_override(app_id);

    // G22/G25: offline, some launches cannot start on any branch. The offline reading is a fresh check taken at Play
    // (the monitor status can be stale, 59-40). This only refuses: no engine is selected and nothing is routed or
    // launched, so D-07/D-09 hold, and every launch that can start still probes below.
    let early_override = parse_engine_override(&stored_override);
    if request.offline && (early_override == AUTOMATIC || early_override == CROSSOVER) {
        let pins = engine.pin_facts(bottle);
        let crossover_missing = matches!(
            engine.is_crossover_missing(engine.wine_bin_hints()).await,
            Ok(true)
        );
        let verdict = offline_launch_certainly_blocked(&OfflineFacts {
            offline: request.offline,
            override_id: early_override,
            crossover_missing,
            marker_kind: pins.marker_kind,
            current_pin_installed: pins.current_pin_installed,
            restore_needs_absent_pin: pins.restore_needs_absent_pin,
        });
        if let OfflineRefusal::Blocked(arm) = verdict {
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
            notices.warn(&format!(
                "SteamGame: appId {app_id} launch blocked before pre-flight: {why} ({})",
                arm.as_str()
            ));
            let body = download_failed_text(notices, "offline");
            return Ok(refuse(notices, request, &body, "engine-download-failed"));
        }
    }

    // 87-54: the decision is Rust's; the stored override, the monitor's phase and the wine-binary hints go as values.
    let mut decide = Map::new();
    decide.insert("key".to_string(), json!(app_id));
    decide.insert("bottleName".to_string(), json!(bottle));
    if !stored_override.is_null() {
        decide.insert("override".to_string(), stored_override);
    }
    decide.insert(
        "monitorPhase".to_string(),
        json!(engine.monitor_phase(app_id).await),
    );
    decide.insert("hintWineBins".to_string(), json!(engine.wine_bin_hints()));
    let reply = engine.decide_launch(Value::Object(decide)).await?;
    let chosen = match decision_from(&reply)? {
        Decision::Unavailable {
            override_id,
            detail,
        } => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} engine override {override_id} is unavailable"
            ));
            let mut params = Map::new();
            params.insert("detail".to_string(), Value::String(detail));
            let body = notices.copy(
                "gamelib:steam.engine.overrideUnavailable",
                "The engine chosen for this game in Wine settings is not available ({{detail}}). Choose Automatic or install it.",
                &params,
            );
            return Ok(refuse(notices, request, &body, "override-unavailable"));
        }
        Decision::Use(chosen) => *chosen,
    };

    if chosen.needs_download {
        if let Some(pin_id) = &chosen.pin_id {
            match engine.ensure_pinned_engine(pin_id, app_id).await {
                EnsureOutcome::Ready => {}
                EnsureOutcome::Aborted => {
                    // 59-REVIEW WR-01: a cancel or quit is not a download failure.
                    notices.info(&format!(
                        "built-in engine download aborted for steam {app_id}"
                    ));
                    return Ok(EngineChoice::Refused);
                }
                EnsureOutcome::Failed {
                    reason,
                    error,
                    close_status,
                } => {
                    notices.warn(&format!(
                        "built-in engine unavailable for steam {app_id} ({reason}, {})",
                        error_code(&error)
                    ));
                    if close_status {
                        notices.send_status(json!({
                            "appName": app_id,
                            "runner": STEAM_ENGINE_RUNNER,
                            "status": "done",
                        }));
                    }
                    let body = download_failed_text(notices, &reason);
                    return Ok(refuse(notices, request, &body, "engine-download-failed"));
                }
            }
        }
    }

    let selection = &chosen.selection;
    if !validate_selection(app_id, selection, &|path| engine.path_exists(path)) {
        notices.warn(&format!(
            "SteamGame: appId {app_id} engine selection was rejected ({}); not launching",
            label_for_log(selection)
        ));
        let mut params = Map::new();
        let named = match selection.engine() {
            None => "CrossOver".to_string(),
            Some(found) => found.label.clone(),
        };
        params.insert("engine".to_string(), Value::String(named));
        let body = notices.copy(
            "gamelib:steam.engine.selectionRejected",
            "GameLib couldn't set up {{engine}} for this game, so it did not start. Check the launch log (Settings > Logs).",
            &params,
        );
        return Ok(refuse(notices, request, &body, "engine-selection-rejected"));
    }
    engine.register_selection(app_id, selection);
    *registered_reason = Some(reason_of(selection).to_string());
    notices.info(&format!("Engine: {app_id} uses {}", selection.log_label()));

    let monitor_phase = engine.monitor_phase(app_id).await;
    let crossover_settings = match selection {
        EngineSelection::Crossover { .. } => {
            // 59-UAT G10: an override to CrossOver on an expired bottle must not run the DXVK restore through it.
            let view = bridge_bottle_settings(settings, runners, app_id).map_err(str::to_string)?;
            Some(settings_value(&view))
        }
        _ => None,
    };
    let mut prepare = Map::new();
    prepare.insert("key".to_string(), json!(app_id));
    prepare.insert("bottleName".to_string(), json!(bottle));
    prepare.insert("next".to_string(), chosen.selection_value.clone());
    prepare.insert(
        "crossoverHealthy".to_string(),
        json!(chosen.preflight.get("kind").and_then(Value::as_str) == Some("healthy")),
    );
    prepare.insert("monitorPhase".to_string(), json!(monitor_phase));
    prepare.insert(
        "ownBottle".to_string(),
        json!({ "name": bridge_bottle_name_for(app_id) }),
    );
    if let Some(crossover) = crossover_settings {
        prepare.insert("crossoverSettings".to_string(), crossover);
    }
    prepare.insert("fallbackSettings".to_string(), settings.global_settings());
    prepare.insert("registerSelection".to_string(), json!(true));
    let prepare = Value::Object(prepare);

    match prepare_bottle(engine, &prepare, selection, app_id, bottle).await? {
        Prepared::Ok { changed } => {
            // IN-05 (59-22): a real engine switch is "setting up", not a stale "Downloading (100%)", until the
            // monitor's launching status.
            if changed {
                notices.send_status(json!({
                    "appName": app_id,
                    "runner": STEAM_ENGINE_RUNNER,
                    "status": "engine-download",
                    "context": "setting-up",
                }));
            }
        }
        Prepared::Refused { reason, .. } => {
            let is_crossover = matches!(selection, EngineSelection::Crossover { .. });
            if reason == "dxvk-failed" && is_crossover {
                // CR-03 (D-03/D-07): never start on CrossOver over DXVK-macOS DLLs. No reroute to bottled Steam; the
                // switch is retried on the next launch.
                drop_selection(engine, notices, app_id).await;
                notices.warn(&format!(
                    "SteamGame: appId {app_id} could not switch back to CrossOver (switch-failed); not launching"
                ));
                let body = titled_text(
                    notices,
                    "gamelib:steam.engine.restoreFailed",
                    "GameLib couldn't finish switching {{title}} back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch.",
                    request.title,
                );
                return Ok(refuse(notices, request, &body, "engine-restore-failed"));
            }
            if reason == "dxvk-failed" {
                // The built-in engine is best-effort: missing DXVK degrades Direct3D but is not a launch blocker.
                notices.warn(&format!(
                    "SteamGame: appId {app_id} DXVK setup failed (dxvk-failed); continuing"
                ));
            } else {
                drop_selection(engine, notices, app_id).await;
                notices.warn(&format!(
                    "SteamGame: appId {app_id} cannot switch engine ({reason}); not launching"
                ));
                return Ok(match reason.as_str() {
                    // 59-REVIEW WR-06: refuse, kill nothing, and say why.
                    "shared-bottle" => {
                        let body = titled_text(
                            notices,
                            "gamelib:steam.engine.sharedBottle",
                            "{{title}} is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle.",
                            request.title,
                        );
                        refuse(notices, request, &body, "engine-shared-bottle")
                    }
                    // 95 IN-05: a busy bottle is another running game, not a shared one. The text names no game.
                    "bottle-busy" => {
                        let (key, default) = BOTTLE_BUSY;
                        let body = notices.copy(key, default, &Map::new());
                        refuse(notices, request, &body, BOTTLE_BUSY_TAG)
                    }
                    // Quick 261109-w52: the bottle's engine marker is from a newer GameLib build.
                    "marker-newer" => {
                        let body = titled_text(
                            notices,
                            "gamelib:steam.engine.markerNewer",
                            "{{title}}'s game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib.",
                            request.title,
                        );
                        refuse(notices, request, &body, "engine-marker-newer")
                    }
                    _ => EngineChoice::Refused,
                });
            }
        }
    }

    // Engine and version on every launch (D-14) plus the untested-build line (D-15), written from the decision so they
    // cannot drift from it.
    for line in &chosen.log_lines {
        notices.info(&format!("SteamGame: appId {app_id} {line}"));
    }
    // 87-54: the record is Rust's (it pushes `engineStateChanged` itself); the bridge's facts go as values. A refused
    // record must not stop a launch that is otherwise ready.
    let record = json!({
        "runner": STEAM_ENGINE_RUNNER,
        "appName": app_id,
        "bottleName": bottle,
        "override": chosen.override_id,
        "selection": chosen.selection_value,
        "preflight": chosen.preflight,
        "facts": engine.state_facts(app_id),
    });
    if let Err(error) = engine.record_decision(record).await {
        notices.warn(&format!(
            "SteamGame: appId {app_id} could not record the launch decision ({})",
            error_code(&error)
        ));
    }

    if selection.engine().is_some()
        && chosen.override_id == AUTOMATIC
        && reason_of(selection) != "cx-inconclusive"
    {
        let body = fallback_toast_text(notices, reason_of(selection));
        notices.notify(request.title, &body);
    }
    // 59-01 `nag_blocks: no`: a CrossOver trial reminder does not block a launch, so no nag handling exists here. An
    // expired bottle does hang behind CodeWeavers' own dialog; the launch deadline bounds that. GameLib never edits
    // NagTime, the registry or the licence and never suppresses CodeWeavers' prompts.

    let view = bridge_bottle_settings(settings, runners, app_id).map_err(str::to_string)?;
    Ok(EngineChoice::Ready(Box::new(view)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{ScanArch, ScanStatus, ScanVerdict};
    use gamelib_engine::engines::NonCrossoverEngine;

    fn facts(override_id: &str) -> OfflineFacts {
        OfflineFacts {
            offline: true,
            override_id: override_id.to_string(),
            crossover_missing: false,
            marker_kind: None,
            current_pin_installed: false,
            restore_needs_absent_pin: false,
        }
    }

    /// The vectors of `offlineRefusal.test.ts`, case for case: its `base` input and every row of its table.
    fn base() -> OfflineFacts {
        OfflineFacts {
            offline: true,
            override_id: "automatic".to_string(),
            crossover_missing: false,
            marker_kind: Some(MarkerKind::NonCrossover),
            current_pin_installed: false,
            restore_needs_absent_pin: true,
        }
    }

    #[test]
    fn the_typescript_unit_tests_arms_are_the_same() {
        let blocked = |facts: &OfflineFacts| offline_launch_certainly_blocked(facts);
        // G25: UAT 34 run 1 (CrossOver missing, non-crossover marker, DXVK copy present) is blocked.
        let run1 = OfflineFacts {
            crossover_missing: true,
            restore_needs_absent_pin: false,
            ..base()
        };
        assert_eq!(
            blocked(&run1),
            OfflineRefusal::Blocked(OfflineArm::CrossoverMissing)
        );
        // G25: UAT 34 run 2 (CrossOver present, DXVK copy present) is not blocked.
        let run2 = OfflineFacts {
            restore_needs_absent_pin: false,
            ..base()
        };
        assert_eq!(blocked(&run2), OfflineRefusal::Allowed);
        // G25: CrossOver present, restore needs the absent pin, is blocked.
        assert_eq!(
            blocked(&base()),
            OfflineRefusal::Blocked(OfflineArm::RestoreNeedsPin)
        );
        // WR-02: crossover override, pin installed, restore needs absent pin -> blocked.
        let wr02a = OfflineFacts {
            override_id: "crossover".into(),
            current_pin_installed: true,
            ..base()
        };
        assert_eq!(
            blocked(&wr02a),
            OfflineRefusal::Blocked(OfflineArm::RestoreNeedsPin)
        );
        // WR-02: automatic, pin installed, restore needs absent pin -> not blocked.
        let wr02b = OfflineFacts {
            current_pin_installed: true,
            ..base()
        };
        assert_eq!(blocked(&wr02b), OfflineRefusal::Allowed);
        // WR-02: crossover override, CrossOver missing, pin installed -> not blocked.
        let wr02c = OfflineFacts {
            override_id: "crossover".into(),
            crossover_missing: true,
            current_pin_installed: true,
            ..base()
        };
        assert_eq!(blocked(&wr02c), OfflineRefusal::Allowed);
    }

    #[test]
    fn the_typescript_unit_tests_table_is_the_same() {
        let markers = [
            Some(MarkerKind::Crossover),
            Some(MarkerKind::NonCrossover),
            None,
        ];
        // Missing, automatic, pin absent: blocked whatever the marker and the restore need say.
        for marker_kind in markers {
            for restore_needs_absent_pin in [true, false] {
                let facts = OfflineFacts {
                    crossover_missing: true,
                    marker_kind,
                    restore_needs_absent_pin,
                    ..base()
                };
                assert!(
                    matches!(offline_launch_certainly_blocked(&facts), OfflineRefusal::Blocked(_)),
                    "missing, automatic, pin absent, marker {marker_kind:?}, restore {restore_needs_absent_pin}"
                );
            }
        }
        let rows: [(&str, OfflineFacts, bool); 9] = [
            (
                "online",
                OfflineFacts {
                    offline: false,
                    crossover_missing: true,
                    ..base()
                },
                false,
            ),
            (
                "pinned override",
                OfflineFacts {
                    override_id: "pinned:x".into(),
                    crossover_missing: true,
                    ..base()
                },
                false,
            ),
            (
                "wine-manager override",
                OfflineFacts {
                    override_id: "wine-manager:9".into(),
                    crossover_missing: true,
                    ..base()
                },
                false,
            ),
            (
                "missing, pin installed",
                OfflineFacts {
                    crossover_missing: true,
                    current_pin_installed: true,
                    ..base()
                },
                false,
            ),
            (
                "missing, crossover override",
                OfflineFacts {
                    crossover_missing: true,
                    override_id: "crossover".into(),
                    ..base()
                },
                false,
            ),
            (
                "present, crossover override, restore needs pin",
                OfflineFacts {
                    override_id: "crossover".into(),
                    ..base()
                },
                true,
            ),
            (
                "present, marker crossover",
                OfflineFacts {
                    marker_kind: Some(MarkerKind::Crossover),
                    ..base()
                },
                false,
            ),
            (
                "present, marker null",
                OfflineFacts {
                    marker_kind: None,
                    ..base()
                },
                false,
            ),
            (
                "present, pin installed",
                OfflineFacts {
                    current_pin_installed: true,
                    ..base()
                },
                false,
            ),
        ];
        for (name, facts, expected) in rows {
            let got = matches!(
                offline_launch_certainly_blocked(&facts),
                OfflineRefusal::Blocked(_)
            );
            assert_eq!(got, expected, "{name}");
        }
    }

    #[test]
    fn online_and_an_explicit_engine_never_refuse() {
        let mut online = facts("automatic");
        online.offline = false;
        online.crossover_missing = true;
        assert_eq!(
            offline_launch_certainly_blocked(&online),
            OfflineRefusal::Allowed
        );
        let mut pinned = facts("pinned:wine-staging-11.20");
        pinned.crossover_missing = true;
        assert_eq!(
            offline_launch_certainly_blocked(&pinned),
            OfflineRefusal::Allowed
        );
    }

    #[test]
    fn crossover_missing_refuses_only_under_automatic_with_the_pin_absent() {
        let mut missing = facts("automatic");
        missing.crossover_missing = true;
        assert_eq!(
            offline_launch_certainly_blocked(&missing),
            OfflineRefusal::Blocked(OfflineArm::CrossoverMissing)
        );
        missing.current_pin_installed = true;
        assert_eq!(
            offline_launch_certainly_blocked(&missing),
            OfflineRefusal::Allowed
        );
        // A CrossOver override with CrossOver missing is left to the decision's own immediate dialog.
        let mut forced = facts("crossover");
        forced.crossover_missing = true;
        assert_eq!(
            offline_launch_certainly_blocked(&forced),
            OfflineRefusal::Allowed
        );
    }

    #[test]
    fn restore_needs_pin_refuses_under_crossover_even_with_the_current_pin_installed() {
        let mut restore = facts("crossover");
        restore.marker_kind = Some(MarkerKind::NonCrossover);
        restore.restore_needs_absent_pin = true;
        restore.current_pin_installed = true;
        assert_eq!(
            offline_launch_certainly_blocked(&restore),
            OfflineRefusal::Blocked(OfflineArm::RestoreNeedsPin)
        );
        restore.override_id = "automatic".to_string();
        assert_eq!(
            offline_launch_certainly_blocked(&restore),
            OfflineRefusal::Allowed
        );
        restore.current_pin_installed = false;
        assert_eq!(
            offline_launch_certainly_blocked(&restore),
            OfflineRefusal::Blocked(OfflineArm::RestoreNeedsPin)
        );
    }

    #[test]
    fn a_crossover_marker_or_no_restore_need_never_refuses() {
        let mut crossover = facts("automatic");
        crossover.marker_kind = Some(MarkerKind::Crossover);
        crossover.restore_needs_absent_pin = true;
        assert_eq!(
            offline_launch_certainly_blocked(&crossover),
            OfflineRefusal::Allowed
        );
        let mut nothing = facts("automatic");
        nothing.marker_kind = Some(MarkerKind::NonCrossover);
        assert_eq!(
            offline_launch_certainly_blocked(&nothing),
            OfflineRefusal::Allowed
        );
        assert_eq!(
            offline_launch_certainly_blocked(&facts("automatic")),
            OfflineRefusal::Allowed
        );
    }

    fn pinned(wine: &str, server: &str) -> EngineSelection {
        EngineSelection::Pinned {
            pin_id: "p".into(),
            reason: "cx-missing".into(),
            engine: NonCrossoverEngine {
                wine_bin: wine.into(),
                wineserver_bin: server.into(),
                label: "Engine".into(),
                version: "1".into(),
                dxvk: None,
            },
        }
    }

    #[test]
    fn a_selection_needs_a_steam_app_id_and_for_non_crossover_both_binaries() {
        let both = |_: &str| true;
        let only_wine = |p: &str| p == "/w";
        let crossover = EngineSelection::Crossover {
            reason: "cx-healthy".into(),
            crossover_build: None,
            bin_dir: "/cx".into(),
        };
        assert!(validate_selection("206060", &pinned("/w", "/s"), &both));
        assert!(!validate_selection(
            "206060",
            &pinned("/w", "/s"),
            &only_wine
        ));
        assert!(!validate_selection("abc", &pinned("/w", "/s"), &both));
        assert!(!validate_selection("", &crossover, &both));
        assert!(!validate_selection("12345678901", &crossover, &both));
        // CrossOver names no binary of its own to check.
        assert!(validate_selection("206060", &crossover, &|_| false));
    }

    #[test]
    fn the_rejected_selection_is_named_as_the_typescript_named_it() {
        assert_eq!(label_for_log(&pinned("/w", "/s")), "pinned Engine");
        assert_eq!(
            label_for_log(&EngineSelection::Crossover {
                reason: "r".into(),
                crossover_build: None,
                bin_dir: "/cx".into(),
            }),
            "crossover"
        );
    }

    fn verdict(json: Value) -> BridgeVerdict {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn a_drm_verdict_is_ceg_first_then_the_mode_then_the_scan() {
        assert!(!is_drm_mode_from_verdict(None));
        assert!(is_drm_mode_from_verdict(Some(&verdict(
            json!({ "drm": "ceg", "mode": "tcp" })
        ))));
        assert!(is_drm_mode_from_verdict(Some(&verdict(
            json!({ "mode": "steamclient-layer" })
        ))));
        assert!(!is_drm_mode_from_verdict(Some(&verdict(
            json!({ "mode": "tcp" })
        ))));
        let steamstub = BridgeVerdict {
            scan: Some(ScanVerdict {
                status: ScanStatus::Clean,
                arch: ScanArch::X86,
                missing_symbols: Vec::new(),
                interface_versions: Map::new(),
                stubbed_interfaces: Vec::new(),
                shim_export_set_version: "v".into(),
                scanned_at: "t".into(),
                drm_wrapper: Some(DrmWrapper::Steamstub),
                managed_scan: None,
                original_fingerprints: None,
                missing_imports: None,
                missing_imports_notice_shown: None,
            }),
            ..BridgeVerdict::default()
        };
        assert!(is_drm_mode_from_verdict(Some(&steamstub)));
        // A persisted mode outranks the scan.
        let mut tcp = steamstub.clone();
        tcp.mode = Some(BridgeMode::Tcp);
        assert!(!is_drm_mode_from_verdict(Some(&tcp)));
    }

    #[test]
    fn the_state_facts_are_eligible_only_in_the_titles_own_bottle() {
        let own = engine_state_facts("206060", Some("GameLibSteamBridge-206060"), false);
        assert_eq!(own["overrideEligible"], json!(true));
        assert_eq!(own["wineToolsEligible"], json!(true));
        assert_eq!(own["overlayEligible"], json!(true));
        assert_eq!(own["prefixKind"], json!("bottle"));
        assert_eq!(own["perGameBottleName"], json!("GameLibSteamBridge-206060"));
        let drm = engine_state_facts("206060", Some("GameLibSteamBridge-206060"), true);
        assert_eq!(drm["overrideEligible"], json!(false));
        assert_eq!(drm["wineToolsEligible"], json!(true));
        let shared = engine_state_facts("206060", Some("GameLibSteamBridge"), false);
        assert_eq!(shared["overrideEligible"], json!(false));
        assert_eq!(shared["wineToolsEligible"], json!(false));
        let none = engine_state_facts("206060", None, false);
        assert_eq!(none["bottle"], Value::Null);
        assert_eq!(none["overrideEligible"], json!(false));
        assert_eq!(none["wineToolsEligible"], json!(false));
    }

    #[test]
    fn a_decision_reply_is_one_of_its_two_shapes() {
        assert!(matches!(
            decision_from(&json!({ "kind": "unavailable", "override": "pinned", "detail": "d" })),
            Ok(Decision::Unavailable { .. })
        ));
        for bad in [
            json!(null),
            json!("use"),
            json!({ "kind": "use" }),
            json!({ "kind": "use", "selection": {}, "logLines": [] }),
            json!({ "kind": "use", "selection": { "kind": "crossover" }, "logLines": "x" }),
            json!({ "kind": "other" }),
        ] {
            assert_eq!(
                decision_from(&bad).err().as_deref(),
                Some(REPLY_NOT_UNDERSTOOD),
                "{bad}"
            );
        }
    }
}
