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
//! bounded, whitespace-free token ([`format_drm_notice_line`]).

use serde_json::Map;

use super::ports::NoticePorts;
use crate::ports::BridgeStore;
use crate::verdict::{mark_limited_notice_shown, set_identity_fallback, BridgeVerdict};

/// The app id as a log line names it: a plain number of one to ten digits, or `invalid` (the TypeScript's
/// `formatDrmNoticeLine` guard, applied to every notice line so a hostile id cannot forge a second line).
fn log_id(app_id: &str) -> &str {
    let plain =
        !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|b| b.is_ascii_digit());
    if plain {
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

/// D-51-02/D-51-04: the one-time "limited Steam features" notice plus the every-launch `[bridge-notice]` log line
/// (`maybeNotifyBridgeLimited`). Called once the helper has reported ready or fallback-identity, before the wine
/// command, and never for a no-steam-api game (it spawns no helper and has nothing to stub).
///
/// `identityFallback` is persisted on EVERY call (true or false), so a game that regains real-AppID init after a
/// prior fallback clears the stale flag. The log line and the toast fire only when there is something limited to
/// report (stubbed interfaces or an identity fallback); a clean verdict with no fallback logs nothing and notifies
/// nothing. The toast is gated again by `verdict.limitedNoticeShown` (shown once per game, logged every time), and
/// `limitedNoticeShown` is persisted the first time it fires. A store that refuses a write (no entry for the app) is
/// the library owner's to answer: the writers log their own reason and the notice goes on.
pub fn notify_bridge_limited(
    ports: &dyn NoticePorts,
    store: &dyn BridgeStore,
    app_id: &str,
    verdict: Option<&BridgeVerdict>,
    identity_fallback: bool,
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
    let mut body = ports.copy(
        "gamelib:steam.bridge.limited.body",
        "Achievements and cloud saves do not sync for this game via the bridge.",
        &none,
    );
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
