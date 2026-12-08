//! Why a failed `legendary launch` could not sign in, and what the player is told (`launchFailure.ts`, quick
//! 261111-8b5), plus the dialog every aborted launch shows (`showDialogBoxModalAuto`).
//!
//! The classification itself is `parse::classify` (pinned by `golden/classify`): this module is the launch's side of it,
//! the bounded capture the run's output goes into and the dialog text. The captured output can carry tokens, so nothing
//! here logs it or echoes it: it is only pattern-matched.
//!
//! The capture keeps the **head** of the output, 16,000 characters
//! ([`LEGENDARY_LAUNCH_OUTPUT_CAP`]): legendary prints its login lines before the game starts, so a small head is
//! enough and the memory stays bounded for a whole play session. A sign-in failure printed after the cap, or cut by it,
//! is not seen (91.1-05 quirk 3, copied as recorded).

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::stream::OutputSink;
use serde_json::{json, Map, Value};

use crate::ctx::LegendaryCtx;
use crate::parse::classify::{self, LaunchFailure, LaunchInput, OutputCapture};

/// The head of the output a launch keeps, in characters (the TS `LEGENDARY_LAUNCH_OUTPUT_CAP`, `16_000`).
pub use crate::parse::classify::LEGENDARY_LAUNCH_OUTPUT_CAP;

/// The bounded capture as the run's output sink: the head of both pipes, interleaved as they arrived
/// (`createBoundedOutputCapture`).
pub struct LaunchOutputCapture {
    capture: Mutex<OutputCapture>,
}

impl LaunchOutputCapture {
    pub fn new() -> Arc<LaunchOutputCapture> {
        Arc::new(LaunchOutputCapture {
            capture: Mutex::new(OutputCapture::new(LEGENDARY_LAUNCH_OUTPUT_CAP)),
        })
    }

    /// What the capture holds.
    pub fn text(&self) -> String {
        self.capture
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .text()
            .to_string()
    }
}

impl OutputSink for LaunchOutputCapture {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.capture
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .on_output(text);
    }
}

/// `classifyLegendaryLaunchFailure`: why a failed launch could not sign in, or `None` for any other failure (a crash of
/// the game, an abort, a run that ended cleanly). Checked in order: credentials, network, the generic login line.
pub fn classify_launch_failure(
    output: &str,
    errored: bool,
    aborted: bool,
) -> Option<LaunchFailure> {
    classify::classify_launch_failure(&LaunchInput {
        output,
        errored,
        aborted,
    })
}

/// The in-app modal a launch refusal shows (`{ title, message, type: 'ERROR' }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchDialog {
    pub title: String,
    pub message: String,
}

fn title_param(title: &str) -> Map<String, Value> {
    let mut params = Map::new();
    params.insert("title".to_string(), json!(title));
    params
}

/// `t('box.error.launchAborted', 'Launch aborted')`.
fn aborted_title(ctx: &LegendaryCtx) -> String {
    ctx.launch.engine.i18n.t(
        "box.error.launchAborted",
        "Launch aborted",
        &Map::<String, Value>::new(),
    )
}

/// The dialog of a launch that was refused for `message` (a failed prepare).
pub fn launch_aborted_dialog(ctx: &LegendaryCtx, message: &str) -> LaunchDialog {
    LaunchDialog {
        title: aborted_title(ctx),
        message: message.to_string(),
    }
}

/// `legendaryLaunchFailureDialog(kind, gameTitle)`: the dialog that says why the Epic sign-in failed. The default text is
/// the shipped English catalog's, so a catalog that cannot be read still answers the same words.
pub fn launch_failure_dialog(ctx: &LegendaryCtx, kind: LaunchFailure, title: &str) -> LaunchDialog {
    let catalog = &ctx.launch.engine.i18n;
    let params = title_param(title);
    let message = match kind {
        LaunchFailure::Credentials => catalog.t(
            "gamelib:box.error.launch.epic.credentials",
            "Your Epic Games sign-in has expired, so {{title}} didn't start. Log out of Epic Games, log in again, then press Play.",
            &params,
        ),
        LaunchFailure::Network => catalog.t(
            "gamelib:box.error.launch.epic.network",
            "GameLib couldn't reach Epic Games to sign in, so {{title}} didn't start. Check your internet connection and try again. If this game can run offline, turn on Run offline on the Run tab of its settings.",
            &params,
        ),
        LaunchFailure::Login => catalog.t(
            "gamelib:box.error.launch.epic.loginFailed",
            "GameLib couldn't sign in to Epic Games, so {{title}} didn't start. Check your internet connection, or log out of Epic Games and log in again. If this game can run offline, turn on Run offline on the Run tab of its settings.",
            &params,
        ),
    };
    LaunchDialog {
        title: aborted_title(ctx),
        message,
    }
}

/// `showDialogBoxModalAuto(deps, dialog)` with the dialog type `ERROR`: the main window is raised, then the in-app
/// dialog is sent with no buttons and no acknowledgement id. A context with no UI (the CLI) shows nothing.
pub fn show_dialog_box_modal_auto(ctx: &LegendaryCtx, dialog: &LaunchDialog) {
    let Some(ui) = ctx.launch.engine.ui.as_deref() else {
        return;
    };
    ui.raise_main_window();
    ui.show_dialog(&dialog.title, &dialog.message, "ERROR", "");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_is_sixteen_thousand_characters() {
        assert_eq!(LEGENDARY_LAUNCH_OUTPUT_CAP, 16_000);
    }

    #[test]
    fn the_capture_keeps_the_head_and_never_more_than_the_cap() {
        let capture = LaunchOutputCapture::new();
        capture.chunk(Pipe::Stderr, &"a".repeat(15_990));
        capture.chunk(Pipe::Stdout, &"b".repeat(100));
        capture.chunk(Pipe::Stderr, "never kept");
        let text = capture.text();
        assert_eq!(text.chars().count(), LEGENDARY_LAUNCH_OUTPUT_CAP);
        assert!(text.ends_with(&"b".repeat(10)));
    }

    #[test]
    fn a_failure_is_classified_only_for_an_errored_unaborted_run() {
        let output = "ERROR: Stored credentials are no longer valid! Please sign in again.";
        assert_eq!(
            classify_launch_failure(output, true, false),
            Some(LaunchFailure::Credentials)
        );
        assert_eq!(classify_launch_failure(output, true, true), None);
        assert_eq!(classify_launch_failure(output, false, false), None);
    }
}
