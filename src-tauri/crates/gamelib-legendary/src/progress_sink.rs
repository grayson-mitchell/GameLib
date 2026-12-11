//! The `OutputSink` of an install or update run (D-14): each chunk legendary prints goes through the title's
//! [`ProgressState`] (the TS `onInstallOrUpdateOutput`), and each update the parser decides to send is
//!
//! 1. the info log line (`Progress for <title>: ...`),
//! 2. the renderer's `progressUpdate` message (`FrontendEmitter`), with the TS `GameStatus` payload unchanged, and
//! 3. the same payload as a `legendaryProgress` frame to the sidecar (`EngineUi::send_to_sidecar`; dropped when the
//!    engine has no UI, as headless), so the TS install-stall watchdog, which re-arms only on the backend bus
//!    `progressUpdate-<app>` event, keeps seeing progress until phase 93 replaces it (the frame's schema and
//!    listener are 91-19 and 91-20).
//!
//! The state lives in the context ([`LegendaryCtx::progress`]). A run start hands the app a fresh state, the parser reads whole lines (each pipe's unterminated tail is held
//! for the next piece, and read by [`ProgressSink::finish`] at the run's end), and the sink holds no timer or task.

use gamelib_core::process::Pipe;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::Level;

use crate::ctx::LegendaryCtx;
use crate::eos::EOS_OVERLAY_APP_NAME;
use crate::game::game_view;
use crate::parse::progress::{Action, ChunkOutcome};

/// The renderer message of an update.
pub const PROGRESS_UPDATE: &str = "progressUpdate";
/// The frame the sidecar's watchdog listener turns back into the backend bus event.
pub const PROGRESS_FRAME: &str = "legendaryProgress";
/// The title of the EOS overlay's progress lines. The overlay is not a library title, so it has no game info to read one from.
pub const EOS_OVERLAY_TITLE: &str = "EOS Overlay";

/// Feeds one run's chunks to the parser and sends what it emits. Created at a run's start: it resets the app's parser state.
pub struct ProgressSink {
    ctx: LegendaryCtx,
    app_name: String,
    action: Action,
    /// The manifest `download_size` in bytes, NaN when the install info had none.
    total_download_size: f64,
}

impl ProgressSink {
    pub fn new(
        ctx: &LegendaryCtx,
        app_name: &str,
        action: Action,
        total_download_size: f64,
    ) -> ProgressSink {
        ctx.progress()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(app_name.to_string())
            .or_default()
            .begin_run(action);
        ProgressSink {
            ctx: ctx.clone(),
            app_name: app_name.to_string(),
            action,
            total_download_size,
        }
    }
}

impl ProgressSink {
    /// The run is over: a last line the pipe never ended is read as it is, and what it completes is sent.
    pub fn finish(&self) {
        let outcomes = {
            let mut states = self
                .ctx
                .progress()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            states
                .entry(self.app_name.clone())
                .or_default()
                .finish_run(self.action, self.total_download_size)
        };
        for outcome in outcomes {
            self.send(&outcome);
        }
    }

    /// Sends the update an outcome holds, if it holds one.
    fn send(&self, outcome: &ChunkOutcome) {
        let Some(payload) = outcome.payload(&self.app_name) else {
            return;
        };
        // The title is read when the line is written, as the TS reads `getGameInfo()` there. The EOS overlay is not a library title: it has
        // a fixed title and no lookup, where the TS looked it up for every progress line, logged two false alarms (a warning and an error)
        // and wrote `Progress for : ...` with an empty title (todo 2026-12-02-legendary-eos-overlay-has-no-game-info-so-every-progress-line-logs-an-error,
        // delta `eos-overlay-progress-has-a-fixed-title`).
        let title = if self.app_name == EOS_OVERLAY_APP_NAME {
            EOS_OVERLAY_TITLE.to_string()
        } else {
            game_view(&self.ctx, &self.app_name)
                .map(|game| game.title)
                .unwrap_or_default()
        };
        if let Some(line) = outcome.log_line(&title) {
            self.ctx.log(Level::Info, &line);
        }
        let engine = &self.ctx.launch.engine;
        engine.emitter.emit(PROGRESS_UPDATE, vec![payload.clone()]);
        if let Some(ui) = &engine.ui {
            ui.send_to_sidecar(PROGRESS_FRAME, vec![payload]);
        }
    }
}

impl OutputSink for ProgressSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let outcome = {
            let mut states = self
                .ctx
                .progress()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            states
                .entry(self.app_name.clone())
                .or_default()
                .on_pipe_chunk(self.action, pipe, text, self.total_download_size)
        };
        self.send(&outcome);
    }
}
