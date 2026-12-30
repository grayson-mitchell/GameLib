//! The notices the bridge launch head sends (97-08): `bridgeLaunchNotices.ts`, `gameEngineDialogs.ts`,
//! `bridgeDirectLaunchOutcome.ts` and the frames of `gameBridgeLaunch.ts`, ported dark (D-13).
//!
//! Every notice is copy a player reads, so each is held to the `notices` golden family (`tests/golden_notices.rs`)
//! byte for byte in English: the copy comes through [`NoticePorts::copy`] with the TypeScript key and its inline
//! English default, and the order of the side effects (log line, toast, window raise, dialog frame, display ack) is
//! the TypeScript's.
//!
//! T-28-04: a notice, a frame and a log line carry what the recorded TypeScript carried and nothing more. An app id
//! is printed only when it is a plain number (`invalid` otherwise), and a DRM step's cause reaches the log as one
//! bounded, whitespace-free token ([`format_drm_notice_line`]); the dialog body carries the cause as handed in, so the
//! caller hands a cause it has normalised ([`normalise_cause`]).
//!
//! No notice reroutes a launch: [`notify_drm_mode_failed`] and [`show_engine_dialog`] never mark the bridge failed and
//! never send [`SetupReason`]'s frame, whose dialog offers the bottled fallback (D-13, RESEARCH A9/F10).

use serde_json::{json, Map, Value};

use super::ports::{AckResult, NoticePorts};
use crate::coverage::uncovered;
use crate::helper::cloud_sync::{CloudOff, CloudVerdict, HasCloud};
use crate::ports::BridgeStore;
use crate::verdict::{
    mark_limited_notice_shown, mark_missing_imports_notice_shown, set_identity_fallback,
    BridgeVerdict,
};

/// The app id as a log line names it: a plain number of one to ten digits, or `invalid` (the TypeScript's
/// `formatDrmNoticeLine` guard, applied to every notice line so a hostile id cannot forge a second line).
pub(super) fn log_id(app_id: &str) -> &str {
    if crate::app_id::is_steam_app_id(app_id) {
        app_id
    } else {
        "invalid"
    }
}

/// The line the TypeScript's `notify()` logs after the hand-off to the notification plugin. The title is the
/// notice's own (a catalogue title, or the game's title for the engine dialogs).
pub fn notify_line(title: &str) -> String {
    format!("notify(): \"{title}\" handed to tauri-plugin-notification (delivery not confirmable)")
}

/// The line a display ack logs when it settles: `<prefix> display=confirmed elapsedMs=<n>` or
/// `<prefix> display=unconfirmed timeout=<n>`. The prefix is the notice's own (`[bridge-notice] appId=<id>`, or
/// `[engine-notice] appId=<id> tag=<tag>`).
pub fn ack_line(prefix: &str, result: &AckResult) -> String {
    match result {
        AckResult::Confirmed { elapsed_ms } => {
            format!("{prefix} display=confirmed elapsedMs={elapsed_ms}")
        }
        AckResult::Unconfirmed { timeout_ms } => {
            format!("{prefix} display=unconfirmed timeout={timeout_ms}")
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The limited-features notice
// ---------------------------------------------------------------------------------------------

/// D-51-02/D-51-04: the one-time "limited Steam features" notice plus the every-launch `[bridge-notice]` log line
/// (`maybeNotifyBridgeLimited`). Called once the helper has reported ready or fallback-identity, before the wine
/// command, and never for a no-steam-api game (it spawns no helper and has nothing to stub).
///
/// `identityFallback` is persisted on EVERY call (true or false), so a game that regains real-AppID init after a
/// prior fallback clears the stale flag. The log line and the toast fire only when there is something limited to
/// report (stubbed interfaces or an identity fallback); a clean verdict with no fallback logs nothing and notifies
/// nothing. When this launch's Steam Cloud is on (`cloud_ready`, 261230-vn4) and the fallback is not in use, the
/// body does not say cloud saves do not sync. The toast is gated again by `verdict.limitedNoticeShown` (shown once per game, logged every time), and
/// `limitedNoticeShown` is persisted the first time it fires. A store that refuses a write (no entry for the app) is
/// the library owner's to answer: the writers log their own reason and the notice goes on.
pub fn notify_bridge_limited(
    ports: &dyn NoticePorts,
    store: &dyn BridgeStore,
    app_id: &str,
    verdict: Option<&BridgeVerdict>,
    identity_fallback: bool,
    cloud_ready: bool,
) {
    let _ = set_identity_fallback(store, app_id, identity_fallback);

    let stubbed: &[String] = verdict
        .and_then(|v| v.scan.as_ref())
        .map_or(&[], |scan| scan.stubbed_interfaces.as_slice());
    if !identity_fallback && stubbed.is_empty() {
        return;
    }

    let reason = if identity_fallback {
        "identity-fallback".to_string()
    } else {
        format!("stubbed:{}", stubbed.join(","))
    };
    ports.info(&format!(
        "[bridge-notice] appId={} reason={reason}",
        log_id(app_id)
    ));

    if verdict.is_some_and(|v| v.limited_notice_shown == Some(true)) {
        return;
    }

    let none = Map::new();
    let (key, default) = if cloud_ready && !identity_fallback {
        (
            "gamelib:steam.bridge.limited.bodyCloudOn",
            "Some Steam features do not work for this game via the bridge.",
        )
    } else {
        (
            "gamelib:steam.bridge.limited.body",
            "Achievements and cloud saves do not sync for this game via the bridge.",
        )
    };
    let mut body = ports.copy(key, default, &none);
    if identity_fallback {
        body.push(' ');
        body.push_str(&ports.copy(
            "gamelib:steam.bridge.limited.identityFallback",
            "Steam would not run this game under its own ID, so it runs with your Steam identity only.",
            &none,
        ));
    }
    let title = ports.copy(
        "gamelib:steam.bridge.limited.title",
        "Some Steam features are limited",
        &none,
    );
    ports.notify(&title, &body);
    let _ = mark_limited_notice_shown(store, app_id);
}

// ---------------------------------------------------------------------------------------------
// Steam Cloud (261230-vn4)
// ---------------------------------------------------------------------------------------------

/// The sentence a conflict adds, on both routes: GameLib never resolves one (D-03).
fn cloud_conflict_sentence(ports: &dyn NoticePorts) -> String {
    ports.copy(
        "gamelib:steam.bridge.cloudConflict",
        "Steam has a different save in the cloud. Open Steam to sort it out.",
        &Map::new(),
    )
}

/// Whether a cloud toast goes out: every time for a game known to keep saves in Steam Cloud, and once per game per app
/// run when nobody could say, so a lasting failure does not toast on every launch.
fn cloud_toast_due(ports: &dyn NoticePorts, app_id: &str, verdict: CloudVerdict) -> bool {
    verdict.has_cloud() != HasCloud::Unknown
        || ports.claim_drm_notice(&format!("cloud-unknown|{app_id}"))
}

/// D-02: a bridged game is running with Steam Cloud off. One toast per launch, after the game started; nothing when
/// cloud is on or there is nothing to tell ([`CloudVerdict::to_tell`]).
pub fn notify_cloud_off(ports: &dyn NoticePorts, app_id: &str, verdict: CloudVerdict) {
    let Some(reason) = verdict.to_tell() else {
        return;
    };
    ports.info(&format!(
        "[bridge-notice] appId={} reason=cloud-off:{}",
        log_id(app_id),
        reason.as_str()
    ));
    if !cloud_toast_due(ports, app_id, verdict) {
        return;
    }
    let none = Map::new();
    let mut body = ports.copy(
        "gamelib:steam.bridge.cloudOff.body",
        "The game is running without Steam Cloud this time. New saves will not reach the cloud, and a game that only saves there may not save at all.",
        &none,
    );
    if reason == CloudOff::Conflict {
        body.push(' ');
        body.push_str(&cloud_conflict_sentence(ports));
    }
    let title = ports.copy(
        "gamelib:steam.bridge.cloudOff.title",
        "Steam Cloud is off this time",
        &none,
    );
    ports.notify(&title, &body);
}

/// The same for a DRM-mode launch, which reaches Steam itself: cloud is not off there, so the toast says only that
/// the download before the start did not finish.
pub fn notify_drm_cloud_stale(ports: &dyn NoticePorts, app_id: &str, verdict: CloudVerdict) {
    let Some(reason) = verdict.to_tell() else {
        return;
    };
    ports.info(&format!(
        "[bridge-notice] appId={} reason=cloud-stale:{}",
        log_id(app_id),
        reason.as_str()
    ));
    if !cloud_toast_due(ports, app_id, verdict) {
        return;
    }
    let none = Map::new();
    let mut body = ports.copy(
        "gamelib:steam.bridge.cloudStale.body",
        "GameLib could not get your latest Steam Cloud saves before the game started. Check that your save is the one you expect.",
        &none,
    );
    if reason == CloudOff::Conflict {
        body.push(' ');
        body.push_str(&cloud_conflict_sentence(ports));
    }
    let title = ports.copy(
        "gamelib:steam.bridge.cloudStale.title",
        "Your saves may be out of date",
        &none,
    );
    ports.notify(&title, &body);
}

/// How many function names the missing-imports toast shows; the log line has them all.
const MISSING_IMPORTS_SHOWN: usize = 3;

/// Quick 261230-r7h: warns, before the game starts, that a file of the game imports Steam functions the shim does not
/// export, which usually ends in a crash (Portal: `unimplemented function steam_api.dll.SteamAPI_UseBreakpadCrashHandler`).
/// The launch goes on: the importing file may be one this launch never loads. Logged on every launch, shown once per scan.
/// The stored names are tested against the current shim, so one that has gained them says nothing.
pub fn notify_missing_imports(
    ports: &dyn NoticePorts,
    store: &dyn BridgeStore,
    app_id: &str,
    verdict: Option<&BridgeVerdict>,
) {
    let Some(scan) = verdict.and_then(|v| v.scan.as_ref()) else {
        return;
    };
    let missing = uncovered(scan.arch, scan.missing_imports.as_deref().unwrap_or(&[]));
    if missing.is_empty() {
        return;
    }
    ports.warn(&format!(
        "[bridge-notice] appId={} reason=missing-imports:{}",
        log_id(app_id),
        missing.join(",")
    ));
    if scan.missing_imports_notice_shown == Some(true) {
        return;
    }

    let mut symbols = missing
        .iter()
        .take(MISSING_IMPORTS_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if missing.len() > MISSING_IMPORTS_SHOWN {
        symbols.push_str(", …");
    }
    let mut params = Map::new();
    params.insert("title".to_string(), json!(ports.library_title(app_id)));
    params.insert("symbols".to_string(), json!(symbols));
    let title = ports.copy(
        "gamelib:steam.bridge.missingImports.title",
        "This game may crash when it starts",
        &Map::new(),
    );
    let body = ports.copy(
        "gamelib:steam.bridge.missingImports.body",
        "{{title}} uses Steam functions that GameLib's Steam bridge does not have yet: {{symbols}}.",
        &params,
    );
    ports.notify(&title, &body);
    let _ = mark_missing_imports_notice_shown(store, app_id);
}

// ---------------------------------------------------------------------------------------------
// A DRM-mode step failed
// ---------------------------------------------------------------------------------------------

/// The steps of the steamclient-layer DRM mode, in the order the launch takes them (`DRM_STEPS`): the Mac Steam
/// check, the CrossOver support check, the component download and its check, the runner clone and patch, the Valve
/// client fetch and its check, then bottle staging. The head's DRM hand-off and 97.1's DRM setup both report a
/// failure through one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrmStep {
    SteamNotRunning,
    UnsupportedCrossover,
    ComponentMissing,
    ComponentVerify,
    RunnerClone,
    RunnerPatch,
    ValveFetch,
    ValveVerify,
    BottleStage,
}

impl DrmStep {
    /// Every step, in the TypeScript's order.
    pub const ALL: [DrmStep; 9] = [
        DrmStep::SteamNotRunning,
        DrmStep::UnsupportedCrossover,
        DrmStep::ComponentMissing,
        DrmStep::ComponentVerify,
        DrmStep::RunnerClone,
        DrmStep::RunnerPatch,
        DrmStep::ValveFetch,
        DrmStep::ValveVerify,
        DrmStep::BottleStage,
    ];

    /// The wire word (`steam-not-running`, ...): what the log line and the latch key name.
    pub fn as_str(self) -> &'static str {
        match self {
            DrmStep::SteamNotRunning => "steam-not-running",
            DrmStep::UnsupportedCrossover => "unsupported-crossover",
            DrmStep::ComponentMissing => "component-missing",
            DrmStep::ComponentVerify => "component-verify",
            DrmStep::RunnerClone => "runner-clone",
            DrmStep::RunnerPatch => "runner-patch",
            DrmStep::ValveFetch => "valve-fetch",
            DrmStep::ValveVerify => "valve-verify",
            DrmStep::BottleStage => "bottle-stage",
        }
    }

    /// `isDrmStep`: the step a wire word names, or `None`.
    pub fn from_wire(word: &str) -> Option<DrmStep> {
        DrmStep::ALL.into_iter().find(|step| step.as_str() == word)
    }

    /// `drmNoticeReason`: `drm-<step>`.
    pub fn reason(self) -> String {
        format!("drm-{}", self.as_str())
    }
}

/// The most characters of a DRM cause a log line keeps (`DRM_CAUSE_MAX_CHARS`; UTF-16 units, as the TypeScript cut it).
const DRM_CAUSE_MAX_UNITS: usize = 160;

/// JavaScript's `\s` and `String.prototype.trim` whitespace: not Rust's (which holds U+0085 and not U+FEFF).
pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `normaliseCause`: control characters read as spaces, runs of whitespace as one space, the ends trimmed, at most 160
/// UTF-16 units kept, and `unknown` for nothing. The readable form a DRM step's error carries and the dialog shows.
pub fn normalise_cause(cause: &str) -> String {
    let mut spaced = String::with_capacity(cause.len());
    let mut in_space = false;
    for ch in cause.chars() {
        let code = ch as u32;
        let space = code <= 0x1f || code == 0x7f || is_js_space(ch);
        if space {
            if !in_space {
                spaced.push(' ');
            }
            in_space = true;
        } else {
            spaced.push(ch);
            in_space = false;
        }
    }
    let spaced = spaced.trim_matches(is_js_space);
    // `.slice(0, 160)` counts UTF-16 units; a cut through a surrogate pair leaves a lone surrogate, which is not text.
    let units: Vec<u16> = spaced.encode_utf16().take(DRM_CAUSE_MAX_UNITS).collect();
    let cut = String::from_utf16_lossy(&units);
    let out = cut.trim_matches(is_js_space);
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out.to_string()
    }
}

/// `[bridge-notice] appId=<id> reason=drm-<step> cause=<token>` (`formatDrmNoticeLine`). The cause is one
/// whitespace-free token of the characters `A-Za-z0-9._:/@+=,-`, anything else `_` (one per UTF-16 unit), so a game- or
/// filesystem-supplied string cannot inject a second log line or a forged `[bridge-drm]` prefix.
pub fn format_drm_notice_line(app_id: &str, step: DrmStep, cause: &str) -> String {
    let mut token = String::new();
    for ch in normalise_cause(cause).chars() {
        if is_js_space(ch) {
            token.push('-');
        } else if ch.is_ascii_alphanumeric() || "._:/@+=,-".contains(ch) {
            token.push(ch);
        } else {
            for _ in 0..ch.len_utf16() {
                token.push('_');
            }
        }
    }
    if token.is_empty() {
        token.push_str("unknown");
    }
    format!(
        "[bridge-notice] appId={} reason={} cause={token}",
        log_id(app_id),
        step.reason()
    )
}

/// `drmStepNoticeText`: the sentence that says what `step` could not do.
pub fn drm_step_notice_text(ports: &dyn NoticePorts, step: DrmStep) -> String {
    let (key, default) = match step {
        DrmStep::SteamNotRunning => (
            "gamelib:steam.bridge.drm.step.steamNotRunning",
            "Mac Steam is not running, and this game needs it. Open Steam, sign in, then press Play again.",
        ),
        DrmStep::UnsupportedCrossover => (
            "gamelib:steam.bridge.drm.step.unsupportedCrossover",
            "This game needs a version of CrossOver that GameLib supports. The details name the version you have and the versions GameLib supports.",
        ),
        DrmStep::ComponentMissing => (
            "gamelib:steam.bridge.drm.step.componentMissing",
            "GameLib could not download the compatibility component this game needs. Check your internet connection, then press Play again.",
        ),
        DrmStep::ComponentVerify => (
            "gamelib:steam.bridge.drm.step.componentVerify",
            "The compatibility component GameLib downloaded failed its integrity check, so GameLib did not use it.",
        ),
        DrmStep::RunnerClone => (
            "gamelib:steam.bridge.drm.step.runnerClone",
            "GameLib could not prepare its own copy of CrossOver for this game.",
        ),
        DrmStep::RunnerPatch => (
            "gamelib:steam.bridge.drm.step.runnerPatch",
            "GameLib could not prepare its own copy of CrossOver for this game, because CrossOver's files did not match what GameLib expects.",
        ),
        DrmStep::ValveFetch => (
            "gamelib:steam.bridge.drm.step.valveFetch",
            "GameLib could not download the Steam client files this game needs from Valve. Check your internet connection, then press Play again.",
        ),
        DrmStep::ValveVerify => (
            "gamelib:steam.bridge.drm.step.valveVerify",
            "The Steam client files downloaded from Valve failed their integrity check, so GameLib did not use them.",
        ),
        DrmStep::BottleStage => (
            "gamelib:steam.bridge.drm.step.bottleStage",
            "GameLib could not prepare this game's bottle to run it with its Steam DRM.",
        ),
    };
    ports.copy(key, default, &Map::new())
}

/// The toast and the in-app dialog of one notice, in the TypeScript's order: the toast, the window raise, a tracked
/// display ack, the `showDialog` frame, and the `dispatched` line. `prefix` is the notice's own log prefix
/// (`[bridge-notice] appId=<id>`, or `[engine-notice] appId=<id> tag=<tag>`).
fn dialog_with_toast(ports: &dyn NoticePorts, prefix: &str, title: &str, body: &str) {
    ports.notify(title, body);
    // The failure usually lands while the game is in front. Bring GameLib up first, or the dialog renders into a window
    // nobody can see (display=unconfirmed in the 56-16 gate).
    ports.raise_main_window();
    let ack_id = ports.new_ack_id();
    ports.track_ack(&ack_id, prefix);
    let sent = ports.show_dialog(title, body, &ack_id);
    ports.info(&format!(
        "{prefix} dispatched=in-app-dialog+notify dialog-frame-sent={sent} display=pending"
    ));
}

/// D-13 (56-12): a steamclient-layer DRM mode step failed (`maybeNotifyDrmModeFailed`). Logs the `[bridge-notice]` line
/// on every attempt, and shows the dialog and the toast once per `(app, step)` per session, naming the failed step and
/// its cause. Does not launch, and has no fallback to the Phase 52 forwarder or to bottled Steam: it never marks the
/// bridge failed (RESEARCH A9/F10: that would send the next Play to bottled Steam) and never sends
/// [`SetupReason`]'s frame. The `cause` in the body is the readable form the caller normalised
/// ([`normalise_cause`]), placed verbatim; the log line carries the tokenised form.
pub fn notify_drm_mode_failed(ports: &dyn NoticePorts, app_id: &str, step: DrmStep, cause: &str) {
    ports.info(&format_drm_notice_line(app_id, step, cause));
    let key = format!("{app_id}|{}", step.as_str());
    if !ports.claim_drm_notice(&key) {
        return;
    }
    let title = ports.copy(
        "gamelib:steam.bridge.drm.title",
        "This game could not start",
        &Map::new(),
    );
    let mut params = Map::new();
    params.insert("cause".to_string(), Value::String(cause.to_string()));
    let body = format!(
        "{} {}",
        drm_step_notice_text(ports, step),
        ports.copy(
            "gamelib:steam.bridge.drm.detail",
            "Details: {{cause}}",
            &params
        )
    );
    dialog_with_toast(
        ports,
        &format!("[bridge-notice] appId={}", log_id(app_id)),
        &title,
        &body,
    );
}

// ---------------------------------------------------------------------------------------------
// Launch done, the engine dialog, CrossOver required
// ---------------------------------------------------------------------------------------------

/// Terminal `done` status for a launch that will not start (`sendLaunchDone`; idempotent).
pub fn send_launch_done(ports: &dyn NoticePorts, app_id: &str) {
    ports.send_status(json!({ "appName": app_id, "runner": "steam", "status": "done" }));
}

/// Phase 59: a toast plus an in-app dialog (`showEngineDialog`), the surface [`notify_drm_mode_failed`] has. Never marks
/// the bridge failed and never sends [`SetupReason`]'s frame (no path reroutes to bottled Steam). `title` and `body` are
/// plain text (an OS notification and a `MESSAGE` frame), so a caller renders its values unescaped.
pub fn show_engine_dialog(
    ports: &dyn NoticePorts,
    app_id: &str,
    title: &str,
    body: &str,
    tag: &str,
) {
    dialog_with_toast(
        ports,
        &format!("[engine-notice] appId={} tag={tag}", log_id(app_id)),
        title,
        body,
    );
}

/// What a CrossOver pre-flight found when it was not healthy (`CrossoverPreflight['kind']`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightKind {
    Expired,
    Broken,
    Missing,
}

impl PreflightKind {
    /// The wire word the pre-flight reports; anything but `expired` and `broken` reads as missing, as the TypeScript's
    /// last arm did.
    pub fn from_wire(word: &str) -> PreflightKind {
        match word {
            "expired" => PreflightKind::Expired,
            "broken" => PreflightKind::Broken,
            _ => PreflightKind::Missing,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PreflightKind::Expired => "expired",
            PreflightKind::Broken => "broken",
            PreflightKind::Missing => "missing",
        }
    }
}

/// Which launch needs CrossOver (`'drm' | 'bottled'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossoverRequiredKind {
    Drm,
    Bottled,
}

impl CrossoverRequiredKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CrossoverRequiredKind::Drm => "drm",
            CrossoverRequiredKind::Bottled => "bottled",
        }
    }
}

/// Phase 59: DRM-mode and bottled-Steam launches are CrossOver-only (`notifyCrossoverRequired`). Shown on every blocked
/// attempt (the player pressed Play and nothing else will tell them why it did nothing). `title` is the game's own.
pub fn notify_crossover_required(
    ports: &dyn NoticePorts,
    app_id: &str,
    title: &str,
    kind: CrossoverRequiredKind,
    preflight_kind: PreflightKind,
) {
    let none = Map::new();
    let reason = match preflight_kind {
        PreflightKind::Expired => ports.copy(
            "gamelib:steam.engine.reason.cxExpired",
            "CrossOver trial expired",
            &none,
        ),
        PreflightKind::Broken => ports.copy(
            "gamelib:steam.engine.reason.cxBroken",
            "CrossOver isn't working",
            &none,
        ),
        PreflightKind::Missing => ports.copy(
            "gamelib:steam.engine.reason.cxMissing",
            "CrossOver not found",
            &none,
        ),
    };
    ports.warn(&format!(
        "SteamGame: appId {} {} launch needs CrossOver but pre-flight is {}; not launching (no built-in engine, no fallback)",
        log_id(app_id),
        kind.as_str(),
        preflight_kind.as_str()
    ));
    let mut params = Map::new();
    params.insert("reason".to_string(), Value::String(reason));
    let body = match kind {
        CrossoverRequiredKind::Drm => ports.copy(
            "gamelib:steam.engine.crossoverRequired.drm",
            "This game uses Steam DRM support that needs CrossOver ({{reason}}). Install or renew CrossOver, then try again.",
            &params,
        ),
        CrossoverRequiredKind::Bottled => ports.copy(
            "gamelib:steam.engine.crossoverRequired.bottled",
            "This game runs through Windows Steam, which needs CrossOver ({{reason}}). Install or renew CrossOver, then try again.",
            &params,
        ),
    };
    show_engine_dialog(
        ports,
        app_id,
        title,
        &body,
        &format!("crossover-required-{}", kind.as_str()),
    );
}

/// The busy-bottle refusal's copy (key, English default), shared by the engine dialog (`head::engine`) and the DRM switch
/// text below. `gamelib-engine` holds the same text as its `launch::step::BOTTLE_BUSY`.
pub(crate) const BOTTLE_BUSY: (&str, &str) = (
    "gamelib:engine.bottleBusy",
    "Another game is running in this game's bottle, so GameLib can't switch its engine now. Quit the other game, then try again.",
);

/// The tag of a busy-bottle refusal.
pub(crate) const BOTTLE_BUSY_TAG: &str = "engine-bottle-busy";

/// `drmSwitchRefusalText`: the dialog body and tag for a refused DRM-mode switch back to CrossOver. `reason` is the
/// engine prepare's refusal word and `title` the game's own; the values are placed unescaped.
pub fn drm_switch_refusal_text(
    ports: &dyn NoticePorts,
    reason: &str,
    title: &str,
) -> (String, &'static str) {
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title.to_string()));
    match reason {
        "dxvk-failed" => (
            ports.copy(
                "gamelib:steam.engine.restoreFailed",
                "GameLib couldn't finish switching {{title}} back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch.",
                &params,
            ),
            "engine-restore-failed",
        ),
        "shared-bottle" => (
            ports.copy(
                "gamelib:steam.engine.sharedBottle",
                "{{title}} is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle.",
                &params,
            ),
            "engine-shared-bottle",
        ),
        // 95 IN-05: a busy bottle is another running game, not a shared one. The text names no game.
        "bottle-busy" => (
            ports.copy(BOTTLE_BUSY.0, BOTTLE_BUSY.1, &Map::new()),
            BOTTLE_BUSY_TAG,
        ),
        "marker-newer" => (
            ports.copy(
                "gamelib:steam.engine.markerNewer",
                "{{title}}'s game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib.",
                &params,
            ),
            "engine-marker-newer",
        ),
        _ => {
            params.insert("reason".to_string(), Value::String(reason.to_string()));
            (
                ports.copy(
                    "gamelib:steam.engine.drmSwitchRefused",
                    "{{title}} could not start in Steam DRM mode because GameLib couldn't switch its game files back to CrossOver ({{reason}}). Close any game running from this bottle and try again.",
                    &params,
                ),
                "engine-drm-switch-refused",
            )
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Launch without Steam
// ---------------------------------------------------------------------------------------------

/// A game launched without Steam whose process is gone sooner than this after it started probably needs the Steam app
/// (`DIRECT_LAUNCH_EARLY_EXIT_MS`). Both routes use this one constant.
pub const DIRECT_LAUNCH_EARLY_EXIT_MS: u64 = 15_000;

/// Which route a launch without Steam took (`DirectLaunchKind`). `gamelib-steamlaunch` names the same two words; it sits
/// above this crate, so the head names its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectLaunchKind {
    Bridge,
    MacNative,
}

impl DirectLaunchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DirectLaunchKind::Bridge => "bridge",
            DirectLaunchKind::MacNative => "mac-native",
        }
    }
}

/// The closed notice kinds the head pushes for a launch without Steam (`DirectLaunchNoticeKind`). The renderer renders
/// the strings from the kind (T-pvk-01), so the head sends no free text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectLaunchNotice {
    Failed,
    NeedsSteam,
}

impl DirectLaunchNotice {
    pub fn as_str(self) -> &'static str {
        match self {
            DirectLaunchNotice::Failed => "direct-launch-failed",
            DirectLaunchNotice::NeedsSteam => "direct-launch-needs-steam",
        }
    }
}

/// True when the process ended within the early-exit window; a non-finite or negative span is false
/// (`isDirectLaunchEarlyExit`).
pub fn is_direct_launch_early_exit(started_at: f64, stopped_at: f64) -> bool {
    if !started_at.is_finite() || !stopped_at.is_finite() {
        return false;
    }
    let elapsed = stopped_at - started_at;
    (0.0..DIRECT_LAUNCH_EARLY_EXIT_MS as f64).contains(&elapsed)
}

/// How a failed read of the notice counter reads in the warning: the refusal word, or what the reply was
/// (`non-numeric notice seq <reply>`).
fn seq_failure(reply: Result<Value, String>) -> String {
    match reply {
        Err(word) => word,
        Ok(Value::String(text)) => format!("non-numeric notice seq {text}"),
        Ok(other) => format!("non-numeric notice seq {other}"),
    }
}

/// `noticeSeq`: the next notice seq from the Rust counter. Never fails: when the counter cannot be read it answers the
/// midpoint between the highest seq seen and the next integer, newer than every seq handed out and never equal to or
/// ahead of the next one Rust issues (80-REVIEW C-WR-03), so a failure notice still reaches the player.
fn notice_seq(ports: &dyn NoticePorts, app_id: &str) -> Value {
    let last = ports.notice_seq_last();
    match ports.next_notice_seq() {
        Ok(Value::Number(seq)) if seq.as_f64().is_some_and(f64::is_finite) => {
            ports.set_notice_seq_last(last.max(seq.as_f64().unwrap_or(0.0)));
            Value::Number(seq)
        }
        other => {
            let fallback = (last + last.floor() + 1.0) / 2.0;
            ports.warn(&format!(
                "SteamGame: notice seq read failed for appId {}, using local seq {fallback}: {}",
                log_id(app_id),
                seq_failure(other)
            ));
            ports.set_notice_seq_last(fallback);
            json!(fallback)
        }
    }
}

/// Pushes the in-app notice (the request slot of the bottom-right notice stack, `pushDirectLaunchNotice`). Never fails:
/// a notice must not change a launch's result.
pub fn push_direct_launch_notice(ports: &dyn NoticePorts, app_id: &str, kind: DirectLaunchNotice) {
    let title = ports.library_title(app_id);
    let seq = notice_seq(ports, app_id);
    ports.send_frame(
        "steamRequestNotice",
        json!({ "appId": app_id, "title": title, "kind": kind.as_str(), "seq": seq }),
    );
    ports.info(&format!(
        "launch without Steam notice {} pushed for appId {} (surface=in-app)",
        kind.as_str(),
        log_id(app_id)
    ));
}

/// Logs the early exit and pushes the needs-Steam notice (`reportDirectLaunchEarlyExit`).
pub fn report_direct_launch_early_exit(
    ports: &dyn NoticePorts,
    app_id: &str,
    kind: DirectLaunchKind,
    elapsed_ms: u64,
) {
    ports.info(&format!(
        "launch without Steam: appId {} (kind {}) ended {elapsed_ms} ms after start, under the {DIRECT_LAUNCH_EARLY_EXIT_MS} ms early-exit window; it probably needs the Steam app",
        log_id(app_id),
        kind.as_str()
    ));
    push_direct_launch_notice(ports, app_id, DirectLaunchNotice::NeedsSteam);
}

// ---------------------------------------------------------------------------------------------
// The setup-required frame and the already-launching toast
// ---------------------------------------------------------------------------------------------

/// Why a bridged Play did not start and asks the player to look at the bridge (`steamBridgeSetupRequired.reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupReason {
    /// No Windows launch executable resolved for the game.
    LaunchExeNotResolved,
    /// The game is marked installed but the bridge bottle or exe is absent on disk.
    BridgeNotInstalled,
    /// The game's x64 shim is not built (D-51-13).
    Win64NoShim,
    /// The shim could not be (re)placed.
    ShimRefreshFailed,
    /// The exe carries Steam CEG DRM, which a bridge bottle cannot serve.
    DrmWrapped,
    /// The wine launch itself failed.
    BridgeLaunchFailed,
    /// The same account is playing on another Steam client.
    OtherSessionPlaying,
}

impl SetupReason {
    /// The wire word the renderer reads.
    pub fn as_str(self) -> &'static str {
        match self {
            SetupReason::LaunchExeNotResolved => "launch-exe-not-resolved",
            SetupReason::BridgeNotInstalled => "bridge-not-installed",
            SetupReason::Win64NoShim => "win64-no-shim",
            SetupReason::ShimRefreshFailed => "shim-refresh-failed",
            SetupReason::DrmWrapped => "drm-wrapped",
            SetupReason::BridgeLaunchFailed => "bridge-launch-failed",
            SetupReason::OtherSessionPlaying => "other-session-playing",
        }
    }

    /// Whether the frame offers the bottled-Steam fallback (`fallbackAvailable`). Every reason offers it but
    /// `OtherSessionPlaying`, where another Steam client is playing and the bottle would only fight it. Research Open
    /// Question 4, accepted default, D-12: `BridgeLaunchFailed` and `Win64NoShim` keep it `true`, so the player can still
    /// choose the bottle and nothing reroutes silently.
    pub fn fallback_available(self) -> bool {
        !matches!(self, SetupReason::OtherSessionPlaying)
    }
}

/// `steamBridgeSetupRequired { appName, reason, fallbackAvailable }`: the bridge is not ready for this game's Play.
pub fn setup_required(ports: &dyn NoticePorts, app_id: &str, reason: SetupReason) {
    ports.send_frame(
        "steamBridgeSetupRequired",
        json!({
            "appName": app_id,
            "reason": reason.as_str(),
            "fallbackAvailable": reason.fallback_available(),
        }),
    );
}

/// G26: a Play that joins a bridge launch already in flight says so (`gamelib:steam.bridge.alreadyLaunching`), under
/// the game's own title.
pub fn notify_already_launching(ports: &dyn NoticePorts, title: &str) {
    let body = ports.copy(
        "gamelib:steam.bridge.alreadyLaunching",
        "This game is already starting. Wait for its window to open.",
        &Map::new(),
    );
    ports.notify(title, &body);
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// One thing a notice did, in order.
    #[derive(Debug, Clone, PartialEq)]
    enum Event {
        Info(String),
        Warn(String),
        Notify(String, String),
        Raise,
        Track(String, String),
        Dialog(String, String, String),
        Frame(String, Value),
        Status(Value),
    }

    /// A port that answers each copy with its inline default and records every effect.
    #[derive(Default)]
    struct Fake {
        events: Mutex<Vec<Event>>,
        claimed: Mutex<Vec<String>>,
        acks: Mutex<u32>,
        seq: Mutex<Option<Result<Value, String>>>,
        last: Mutex<f64>,
    }

    impl Fake {
        fn events(&self) -> Vec<Event> {
            self.events.lock().unwrap().clone()
        }

        fn push(&self, event: Event) {
            self.events.lock().unwrap().push(event);
        }
    }

    impl NoticePorts for Fake {
        fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
            let _ = key;
            let mut out = default.to_string();
            for (name, value) in params {
                out = out.replace(
                    &format!("{{{{{name}}}}}"),
                    value.as_str().unwrap_or_default(),
                );
            }
            out
        }

        fn info(&self, line: &str) {
            self.push(Event::Info(line.to_string()));
        }

        fn warn(&self, line: &str) {
            self.push(Event::Warn(line.to_string()));
        }

        fn notify(&self, title: &str, body: &str) {
            self.push(Event::Notify(title.to_string(), body.to_string()));
        }

        fn raise_main_window(&self) {
            self.push(Event::Raise);
        }

        fn new_ack_id(&self) -> String {
            let mut n = self.acks.lock().unwrap();
            *n += 1;
            format!("ack-{n}")
        }

        fn track_ack(&self, ack_id: &str, line_prefix: &str) {
            self.push(Event::Track(ack_id.to_string(), line_prefix.to_string()));
        }

        fn show_dialog(&self, title: &str, message: &str, ack_id: &str) -> bool {
            self.push(Event::Dialog(
                title.to_string(),
                message.to_string(),
                ack_id.to_string(),
            ));
            true
        }

        fn claim_drm_notice(&self, key: &str) -> bool {
            let mut claimed = self.claimed.lock().unwrap();
            if claimed.iter().any(|k| k == key) {
                return false;
            }
            claimed.push(key.to_string());
            true
        }

        fn send_frame(&self, channel: &str, payload: Value) {
            self.push(Event::Frame(channel.to_string(), payload));
        }

        fn send_status(&self, payload: Value) {
            self.push(Event::Status(payload));
        }

        fn library_title(&self, _app_id: &str) -> String {
            "Fixture".to_string()
        }

        fn next_notice_seq(&self) -> Result<Value, String> {
            self.seq
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| Err("steampoll:not-ready".to_string()))
        }

        fn notice_seq_last(&self) -> f64 {
            *self.last.lock().unwrap()
        }

        fn set_notice_seq_last(&self, last: f64) {
            *self.last.lock().unwrap() = last;
        }
    }

    fn frame_of(events: &[Event]) -> Value {
        events
            .iter()
            .find_map(|e| match e {
                Event::Frame(_, payload) => Some(payload.clone()),
                _ => None,
            })
            .expect("a frame was sent")
    }

    struct OneRecord(Mutex<Option<Value>>);

    impl BridgeStore for OneRecord {
        fn bridge_record(&self, _: &str) -> Option<Value> {
            self.0.lock().unwrap().clone()
        }
        fn replace_bridge_record(&self, _: &str, record: Option<Value>) -> Result<bool, String> {
            *self.0.lock().unwrap() = record;
            Ok(true)
        }
    }

    /// The events of one launch over a stored scan of an x86 game with these missing names and imports.
    fn missing_imports_launch(store: &OneRecord) -> Vec<Event> {
        let ports = Fake::default();
        let verdict = crate::verdict::read_bridge_verdict(store, "400");
        notify_missing_imports(&ports, store, "400", verdict.as_ref());
        ports.events()
    }

    fn scanned(missing: &[&str], imports: Option<&[&str]>) -> OneRecord {
        let mut scan = json!({
            "status": "miss", "arch": "x86", "missingSymbols": missing, "interfaceVersions": {},
            "stubbedInterfaces": [], "shimExportSetVersion": "v", "scannedAt": "t"
        });
        if let Some(imports) = imports {
            scan["missingImports"] = json!(imports);
        }
        OneRecord(Mutex::new(Some(json!({ "scan": scan }))))
    }

    #[test]
    fn a_missing_import_is_logged_on_every_launch_and_shown_once_per_scan() {
        let store = scanned(&["NoA", "NoB"], Some(&["NoA", "NoB"]));
        let warned = Event::Warn("[bridge-notice] appId=400 reason=missing-imports:NoA,NoB".into());
        assert_eq!(
            missing_imports_launch(&store),
            [
                warned.clone(),
                Event::Notify(
                    "This game may crash when it starts".into(),
                    "Fixture uses Steam functions that GameLib's Steam bridge does not have yet: NoA, NoB."
                        .into()
                ),
            ]
        );
        assert_eq!(missing_imports_launch(&store), [warned]);

        // A new scan replaces the stored one, marker included.
        let again = scanned(&["NoA"], Some(&["NoA"]))
            .0
            .into_inner()
            .unwrap()
            .unwrap();
        crate::verdict::write_scan_verdict(&store, "400", &again["scan"]).unwrap();
        assert_eq!(missing_imports_launch(&store).len(), 2);
    }

    #[test]
    fn a_long_list_of_missing_imports_is_cut_in_the_toast_only() {
        let names = ["NoA", "NoB", "NoC", "NoD"];
        let events = missing_imports_launch(&scanned(&names, Some(&names)));
        assert!(matches!(&events[0], Event::Warn(l) if l.ends_with(":NoA,NoB,NoC,NoD")));
        assert!(matches!(&events[1], Event::Notify(_, b) if b.ends_with("NoA, NoB, NoC, ….")));
    }

    #[test]
    fn a_miss_that_is_no_import_or_that_the_shim_now_exports_warns_of_nothing() {
        assert_eq!(missing_imports_launch(&scanned(&["NoA"], None)), []);
        assert_eq!(
            missing_imports_launch(&scanned(&["SteamAPI_Init"], Some(&["SteamAPI_Init"]))),
            []
        );
        assert_eq!(missing_imports_launch(&OneRecord(Mutex::new(None))), []);
    }

    #[test]
    fn the_wire_words_of_the_drm_steps_round_trip() {
        for step in DrmStep::ALL {
            assert_eq!(DrmStep::from_wire(step.as_str()), Some(step));
            assert_eq!(step.reason(), format!("drm-{}", step.as_str()));
        }
        assert_eq!(DrmStep::from_wire("drm-steam-not-running"), None);
        assert_eq!(DrmStep::ALL.len(), 9);
    }

    #[test]
    fn a_cause_is_one_bounded_whitespace_free_token_in_the_log_line() {
        let cause = format!(
            "line one\nline two\t[bridge-drm] forged {}",
            "x".repeat(200)
        );
        let line = format_drm_notice_line("206060", DrmStep::RunnerPatch, &cause);
        assert!(line.starts_with("[bridge-notice] appId=206060 reason=drm-runner-patch cause="));
        let token = line.split("cause=").nth(1).unwrap();
        assert!(!token.contains(char::is_whitespace));
        assert!(token.starts_with("line-one-line-two-_bridge-drm_-forged-x"));
        // 160 units of readable text, the cut trimmed.
        assert_eq!(token.chars().count(), 160);
    }

    #[test]
    fn an_empty_or_blank_cause_reads_as_unknown() {
        assert_eq!(normalise_cause(""), "unknown");
        assert_eq!(normalise_cause(" \t\n \u{feff}"), "unknown");
        assert!(format_drm_notice_line("1", DrmStep::ValveVerify, "").ends_with("cause=unknown"));
    }

    #[test]
    fn an_astral_character_is_two_underscores_as_two_utf16_units_were() {
        assert!(
            format_drm_notice_line("1", DrmStep::BottleStage, "a\u{1F600}b")
                .ends_with("cause=a__b")
        );
    }

    #[test]
    fn the_cause_cut_through_a_surrogate_pair_leaves_one_underscore() {
        // 159 ASCII units then an astral character: the cut keeps its high surrogate only.
        let cause = format!("{}\u{1F600}", "y".repeat(159));
        let line = format_drm_notice_line("1", DrmStep::BottleStage, &cause);
        assert!(line.ends_with(&format!("{}_", "y".repeat(159))));
    }

    #[test]
    fn a_hostile_app_id_is_named_invalid_in_every_line() {
        let line = format_drm_notice_line("1\n[bridge-drm] x", DrmStep::RunnerClone, "c");
        assert!(line.starts_with("[bridge-notice] appId=invalid reason="));
        assert_eq!(log_id("12345678901"), "invalid");
        assert_eq!(log_id("1234567890"), "1234567890");
        assert_eq!(log_id(""), "invalid");
    }

    #[test]
    fn a_drm_notice_claims_once_per_app_and_step_and_logs_every_time() {
        let ports = Fake::default();
        notify_drm_mode_failed(&ports, "206060", DrmStep::RunnerClone, "boom");
        notify_drm_mode_failed(&ports, "206060", DrmStep::RunnerClone, "boom again");
        notify_drm_mode_failed(&ports, "206060", DrmStep::ValveFetch, "boom");
        let events = ports.events();
        let dialogs = events
            .iter()
            .filter(|e| matches!(e, Event::Dialog(..)))
            .count();
        let logged = events
            .iter()
            .filter(|e| matches!(e, Event::Info(l) if l.contains("reason=drm-")))
            .count();
        assert_eq!(dialogs, 2, "the repeated step claims nothing");
        assert_eq!(logged, 3, "the line is logged on every attempt");
        assert!(events.contains(&Event::Dialog(
            "This game could not start".to_string(),
            "GameLib could not prepare its own copy of CrossOver for this game. Details: boom"
                .to_string(),
            "ack-1".to_string(),
        )));
    }

    #[test]
    fn a_drm_notice_never_marks_the_bridge_failed_or_asks_for_setup() {
        let ports = Fake::default();
        notify_drm_mode_failed(&ports, "206060", DrmStep::BottleStage, "boom");
        assert!(
            !ports.events().iter().any(|e| matches!(e, Event::Frame(..))),
            "the DRM failure sends no steamBridgeSetupRequired frame, whose dialog offers the bottle"
        );
    }

    #[test]
    fn the_cause_in_the_body_is_not_escaped() {
        let ports = Fake::default();
        notify_drm_mode_failed(&ports, "1", DrmStep::ComponentMissing, "a & <b> \"q\"");
        let body = ports
            .events()
            .into_iter()
            .find_map(|e| match e {
                Event::Notify(_, body) => Some(body),
                _ => None,
            })
            .unwrap();
        assert!(body.ends_with("Details: a & <b> \"q\""));
    }

    #[test]
    fn the_dialog_runs_in_the_typescripts_order() {
        let ports = Fake::default();
        show_engine_dialog(
            &ports,
            "206060",
            "Fixture",
            "Body",
            "engine-download-failed",
        );
        let prefix = "[engine-notice] appId=206060 tag=engine-download-failed".to_string();
        assert_eq!(
            ports.events(),
            [
                Event::Notify("Fixture".into(), "Body".into()),
                Event::Raise,
                Event::Track("ack-1".into(), prefix.clone()),
                Event::Dialog("Fixture".into(), "Body".into(), "ack-1".into()),
                Event::Info(format!(
                    "{prefix} dispatched=in-app-dialog+notify dialog-frame-sent=true display=pending"
                )),
            ]
        );
    }

    #[test]
    fn a_settled_ack_reads_as_the_recorded_line() {
        let prefix = "[bridge-notice] appId=1";
        assert_eq!(
            ack_line(prefix, &AckResult::Confirmed { elapsed_ms: 120 }),
            "[bridge-notice] appId=1 display=confirmed elapsedMs=120"
        );
        assert_eq!(
            ack_line(prefix, &AckResult::Unconfirmed { timeout_ms: 15000 }),
            "[bridge-notice] appId=1 display=unconfirmed timeout=15000"
        );
    }

    #[test]
    fn launch_done_is_the_done_status_of_the_steam_runner() {
        let ports = Fake::default();
        send_launch_done(&ports, "206060");
        assert_eq!(
            ports.events(),
            [Event::Status(
                json!({ "appName": "206060", "runner": "steam", "status": "done" })
            )]
        );
    }

    #[test]
    fn crossover_required_names_the_launch_kind_and_the_preflight_reason() {
        for (kind, pre, reason, lead) in [
            (
                CrossoverRequiredKind::Drm,
                PreflightKind::Expired,
                "CrossOver trial expired",
                "This game uses Steam DRM support that needs CrossOver",
            ),
            (
                CrossoverRequiredKind::Bottled,
                PreflightKind::Broken,
                "CrossOver isn't working",
                "This game runs through Windows Steam, which needs CrossOver",
            ),
            (
                CrossoverRequiredKind::Bottled,
                PreflightKind::from_wire("anything else"),
                "CrossOver not found",
                "This game runs through Windows Steam, which needs CrossOver",
            ),
        ] {
            let ports = Fake::default();
            notify_crossover_required(&ports, "206060", "Fixture", kind, pre);
            let events = ports.events();
            assert!(
                matches!(&events[0], Event::Warn(l) if l.contains(kind.as_str()) && l.contains(pre.as_str()))
            );
            let Event::Notify(title, body) = &events[1] else {
                panic!("the toast follows the warning: {events:?}");
            };
            assert_eq!(title, "Fixture");
            assert_eq!(
                body,
                &format!("{lead} ({reason}). Install or renew CrossOver, then try again.")
            );
        }
    }

    #[test]
    fn a_refusal_names_its_tag_and_places_the_title_unescaped() {
        let ports = Fake::default();
        let (body, tag) = drm_switch_refusal_text(&ports, "shared-bottle", "Fixture & Co");
        assert_eq!(tag, "engine-shared-bottle");
        assert!(body.starts_with("Fixture & Co is installed in GameLib's shared bridge bottle"));
        let (body, tag) = drm_switch_refusal_text(&ports, "bottle-busy", "X");
        assert_eq!(tag, "engine-bottle-busy");
        assert!(body.starts_with("Another game is running in this game's bottle"));
        let (body, tag) = drm_switch_refusal_text(&ports, "something-else", "X");
        assert_eq!(tag, "engine-drm-switch-refused");
        assert!(body.contains("(something-else)"));
    }

    #[test]
    fn the_early_exit_window_is_open_below_fifteen_seconds_and_closed_on_a_bad_span() {
        assert!(is_direct_launch_early_exit(1000.0, 1000.0));
        assert!(is_direct_launch_early_exit(1000.0, 15999.0));
        assert!(!is_direct_launch_early_exit(1000.0, 16000.0));
        assert!(!is_direct_launch_early_exit(1000.0, 999.0));
        assert!(!is_direct_launch_early_exit(f64::NAN, 2000.0));
        assert!(!is_direct_launch_early_exit(1000.0, f64::INFINITY));
    }

    #[test]
    fn a_direct_notice_carries_the_library_title_and_the_counters_seq() {
        let ports = Fake::default();
        *ports.seq.lock().unwrap() = Some(Ok(json!(41)));
        push_direct_launch_notice(&ports, "206060", DirectLaunchNotice::Failed);
        assert_eq!(
            frame_of(&ports.events()),
            json!({ "appId": "206060", "title": "Fixture", "kind": "direct-launch-failed", "seq": 41 })
        );
        assert_eq!(*ports.last.lock().unwrap(), 41.0);
    }

    #[test]
    fn an_unreadable_counter_falls_back_to_the_midpoint_and_still_pushes() {
        let ports = Fake::default();
        push_direct_launch_notice(&ports, "1", DirectLaunchNotice::Failed);
        push_direct_launch_notice(&ports, "1", DirectLaunchNotice::Failed);
        let seqs: Vec<Value> = ports
            .events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Frame(_, payload) => Some(payload["seq"].clone()),
                _ => None,
            })
            .collect();
        assert_eq!(seqs, [json!(0.5), json!(0.75)]);
        *ports.seq.lock().unwrap() = Some(Ok(json!("soon")));
        push_direct_launch_notice(&ports, "1", DirectLaunchNotice::Failed);
        assert!(ports.events().iter().any(|e| matches!(
            e,
            Event::Warn(l) if l.ends_with("using local seq 0.875: non-numeric notice seq soon")
        )));
    }

    #[test]
    fn an_early_exit_logs_then_pushes_the_needs_steam_notice() {
        let ports = Fake::default();
        *ports.seq.lock().unwrap() = Some(Ok(json!(43)));
        report_direct_launch_early_exit(&ports, "206060", DirectLaunchKind::Bridge, 4200);
        let events = ports.events();
        assert_eq!(
            events[0],
            Event::Info("launch without Steam: appId 206060 (kind bridge) ended 4200 ms after start, under the 15000 ms early-exit window; it probably needs the Steam app".into())
        );
        assert_eq!(frame_of(&events)["kind"], "direct-launch-needs-steam");
    }

    #[test]
    fn setup_required_offers_the_fallback_for_every_reason_but_another_session_playing() {
        for reason in [
            SetupReason::LaunchExeNotResolved,
            SetupReason::BridgeNotInstalled,
            SetupReason::Win64NoShim,
            SetupReason::ShimRefreshFailed,
            SetupReason::DrmWrapped,
            SetupReason::BridgeLaunchFailed,
        ] {
            let ports = Fake::default();
            setup_required(&ports, "206060", reason);
            assert_eq!(
                ports.events(),
                [Event::Frame(
                    "steamBridgeSetupRequired".into(),
                    json!({ "appName": "206060", "reason": reason.as_str(), "fallbackAvailable": true })
                )]
            );
        }
        let ports = Fake::default();
        setup_required(&ports, "206060", SetupReason::OtherSessionPlaying);
        assert_eq!(
            frame_of(&ports.events()),
            json!({ "appName": "206060", "reason": "other-session-playing", "fallbackAvailable": false })
        );
    }

    #[test]
    fn the_two_launch_failures_that_used_to_fall_back_still_do() {
        // Research Open Question 4 (accepted default, D-12): the player can still choose the bottle.
        assert!(SetupReason::BridgeLaunchFailed.fallback_available());
        assert!(SetupReason::Win64NoShim.fallback_available());
        assert_eq!(SetupReason::Win64NoShim.as_str(), "win64-no-shim");
        assert_eq!(
            SetupReason::BridgeLaunchFailed.as_str(),
            "bridge-launch-failed"
        );
    }

    #[test]
    fn already_launching_is_a_toast_under_the_games_title() {
        let ports = Fake::default();
        notify_already_launching(&ports, "Fixture");
        assert_eq!(
            ports.events(),
            [Event::Notify(
                "Fixture".into(),
                "This game is already starting. Wait for its window to open.".into()
            )]
        );
    }
}
