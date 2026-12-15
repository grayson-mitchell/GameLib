//! The overlay's setup steps and their fail-open notice lines (`overlayNotice.ts`, Phase 60 D-08, ported in 97.2-01).
//!
//! A step that cannot run reports a [`OverlayStepError`] and the launch goes on without the overlay. The notice line is
//! one whitespace-free token per field, so no cause can forge a second `[bridge-notice]` field or a second log line
//! (T-97.2-02).

use serde_json::{Map, Value};

use super::steps::OverlayStatePort;
use crate::head::notices::{is_js_space, normalise_cause};
use crate::head::ports::NoticePorts;

/// The closed set of overlay setup steps (`OVERLAY_STEPS`), in the order the setup runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayStep {
    SteamDylibs,
    Shim,
    CrossoverDetect,
    Clone,
    Resign,
    Env,
}

impl OverlayStep {
    /// Every step, in the TypeScript's order. The engine keeps its own copy of the words
    /// (`gamelib_engine::state::publish::OVERLAY_STEPS`); a unit test holds the two equal.
    pub const ALL: [OverlayStep; 6] = [
        OverlayStep::SteamDylibs,
        OverlayStep::Shim,
        OverlayStep::CrossoverDetect,
        OverlayStep::Clone,
        OverlayStep::Resign,
        OverlayStep::Env,
    ];

    /// The wire word (`steam-dylibs`, ...): what the log line and the renderer notice name.
    pub fn as_str(self) -> &'static str {
        match self {
            OverlayStep::SteamDylibs => "steam-dylibs",
            OverlayStep::Shim => "shim",
            OverlayStep::CrossoverDetect => "crossover-detect",
            OverlayStep::Clone => "clone",
            OverlayStep::Resign => "resign",
            OverlayStep::Env => "env",
        }
    }

    /// The step a wire word names, or `None`.
    pub fn from_wire(word: &str) -> Option<OverlayStep> {
        OverlayStep::ALL
            .into_iter()
            .find(|step| step.as_str() == word)
    }
}

/// A step's failure (`OverlayStepError`): the step and a normalised, bounded cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayStepError {
    pub step: OverlayStep,
    pub cause: String,
}

/// `overlayStepError`: the error arm for any cause text. The cause is normalised as the DRM's is: control characters read
/// as spaces, runs of whitespace as one, at most 160 UTF-16 units, and `unknown` for nothing.
pub fn overlay_step_error(step: OverlayStep, cause: &str) -> OverlayStepError {
    OverlayStepError {
        step,
        cause: normalise_cause(cause),
    }
}

/// `safeId`: the appId when it is one to ten ASCII digits, else `invalid`.
pub(crate) fn safe_id(app_id: &str) -> &str {
    let plain =
        !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|b| b.is_ascii_digit());
    if plain {
        app_id
    } else {
        "invalid"
    }
}

/// `[bridge-notice] appId=<id> reason=overlay-<step> cause=<token>` (`formatOverlayNoticeLine`). The cause is one
/// whitespace-free token of the characters `A-Za-z0-9._:/@+=,-`, anything else `_` (one per UTF-16 unit), so a game- or
/// filesystem-supplied string cannot inject a second field or line.
pub fn format_overlay_notice_line(app_id: &str, step: OverlayStep, cause: &str) -> String {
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
        "[bridge-notice] appId={} reason=overlay-{} cause={token}",
        safe_id(app_id),
        step.as_str()
    )
}

/// `[bridge-notice] appId=<id> reason=overlay-exit-abnormal` (`formatOverlayExitNoticeLine`).
pub fn format_overlay_exit_notice_line(app_id: &str) -> String {
    format!(
        "[bridge-notice] appId={} reason=overlay-exit-abnormal",
        safe_id(app_id)
    )
}

/// `OVERLAY_STEP_TEXT`: each step with its catalogue key and its English sentence, in step order.
pub const OVERLAY_STEP_TEXT: [(OverlayStep, &str, &str); 6] = [
    (
        OverlayStep::SteamDylibs,
        "steam.overlay.step.steamDylibs",
        "Mac Steam's overlay files were not found.",
    ),
    (
        OverlayStep::Shim,
        "steam.overlay.step.shim",
        "GameLib's overlay helper is missing from this build.",
    ),
    (
        OverlayStep::CrossoverDetect,
        "steam.overlay.step.crossoverDetect",
        "CrossOver could not be found.",
    ),
    (
        OverlayStep::Clone,
        "steam.overlay.step.clone",
        "The overlay copy of CrossOver could not be prepared.",
    ),
    (
        OverlayStep::Resign,
        "steam.overlay.step.resign",
        "The overlay copy of CrossOver could not be signed.",
    ),
    (
        OverlayStep::Env,
        "steam.overlay.step.env",
        "An overlay path contains a character GameLib cannot pass to the game.",
    ),
];

/// `notifyOverlaySetupFailed` (Phase 60 D-08, D-09): an overlay setup failure is a log line, an in-app toast and an OS
/// notification on EVERY affected launch, never a dialog and never deduped. It is the opposite of the DRM mode's fail-closed
/// rule: the overlay is an enhancement, so the game still launches and the caller goes on.
///
/// The order is the TypeScript's, and Pitfall 12 pins it: the `[bridge-notice]` warn line, the in-app push, the
/// `overlay notice surface=in-app pushed=<bool>` line, then the OS notification. A refused push is only the missing in-app
/// toast: it logs `overlay notice could not be pushed` (the TypeScript added the thrown error's text, which a Node error
/// can fill with a path; the Rust logs fixed words, RESEARCH delta 3) and the OS notification still goes out. The step is
/// always one of the closed set here (the enum is closed), so the TypeScript's `includes` guard has nothing to refuse.
///
/// The two-level translation (Pitfall 12): the step's sentence is translated first and placed, unescaped, into the body's
/// `{{step}}`, because an OS notification shows plain text (quick 261204-bjt).
pub async fn notify_overlay_setup_failed(
    notices: &dyn NoticePorts,
    state: &dyn OverlayStatePort,
    app_id: &str,
    step: OverlayStep,
    cause: &str,
) {
    notices.warn(&format_overlay_notice_line(app_id, step, cause));
    let pushed = match state.publish_overlay_notice(app_id.to_string(), step).await {
        Ok(published) => published,
        Err(_) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} overlay notice could not be pushed"
            ));
            false
        }
    };
    notices.info(&format!(
        "SteamGame: appId {app_id} overlay notice surface=in-app pushed={pushed}"
    ));
    let title = notices.copy(
        "gamelib:steam.overlay.toast.title",
        "Steam overlay unavailable",
        &Map::new(),
    );
    let (key, english) = step_text(step);
    let sentence = notices.copy(&format!("gamelib:{key}"), english, &Map::new());
    let mut params = Map::new();
    params.insert("step".to_string(), Value::String(sentence));
    let body = notices.copy(
        "gamelib:steam.overlay.toast.body",
        "{{step}} The game is launching without the Steam overlay.",
        &params,
    );
    notices.notify(&title, &body);
}

/// The catalogue key and the English sentence of a step (`OVERLAY_STEP_TEXT[step]`; the table is in step order, which a
/// unit test holds).
fn step_text(step: OverlayStep) -> (&'static str, &'static str) {
    let (_, key, english) = OVERLAY_STEP_TEXT[step as usize];
    (key, english)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_step_words_are_the_engines() {
        let ours: Vec<&str> = OverlayStep::ALL.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            ours,
            gamelib_engine::state::publish::OVERLAY_STEPS,
            "overlay::notice and the engine's notice name different steps"
        );
    }

    #[test]
    fn a_step_round_trips_through_its_word_and_the_text_table_is_in_step_order() {
        for (index, step) in OverlayStep::ALL.into_iter().enumerate() {
            assert_eq!(OverlayStep::from_wire(step.as_str()), Some(step));
            assert_eq!(OVERLAY_STEP_TEXT[index].0, step);
        }
        assert_eq!(OverlayStep::from_wire("Shim"), None);
        assert_eq!(OverlayStep::from_wire(""), None);
    }

    #[test]
    fn a_cause_cannot_forge_a_second_field_or_line() {
        let line = format_overlay_notice_line(
            "620",
            OverlayStep::Clone,
            "cp failed\n[bridge-notice] appId=1 reason=x",
        );
        assert!(!line.contains('\n'));
        let cause = line.split("cause=").nth(1).expect("a cause field");
        assert!(!cause.contains(char::is_whitespace), "{cause}");
        assert!(!cause.contains('['), "{cause}");
    }

    #[test]
    fn a_bad_app_id_is_invalid_and_an_empty_cause_is_unknown() {
        assert_eq!(
            format_overlay_notice_line("bad id", OverlayStep::Shim, ""),
            "[bridge-notice] appId=invalid reason=overlay-shim cause=unknown"
        );
        assert_eq!(
            format_overlay_exit_notice_line("12345678901"),
            "[bridge-notice] appId=invalid reason=overlay-exit-abnormal"
        );
    }
}
