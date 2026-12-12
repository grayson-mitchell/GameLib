//! The `OutputSink` of a gogdl install or update run (D-14): each chunk gogdl prints goes through the app's
//! [`ProgressState`] (the TS `onInstallOrUpdateOutput`), and each update the parser decides to send is
//!
//! 1. the info log line (`Progress for <title>: ...`, `Gog` prefix),
//! 2. the renderer's `progressUpdate` message (`ctx.emitter()`), with the TS `GameStatus` payload unchanged, and
//! 3. the same payload as a `gogProgress` frame to the sidecar (`ctx.ui()` `send_to_sidecar`; dropped when the engine
//!    has no UI, as headless), so the TS install-stall watchdog, which re-arms only on the backend bus event
//!    `progressUpdate-<app>`, keeps seeing progress until phase 93 replaces it (92.1 turns the frame back into the bus
//!    event; delta `gog-progress-bus-events-are-sidecar-frames`).
//!
//! **State.** `ctx.rs` holds no progress slot, so the state lives in a registry of this module keyed by the address of
//! the context's shared launch `Arc` (every clone of a [`GogCtx`] shares it, as it shares the library and auth state) and
//! checked through a `Weak`, so a dropped context's state is dropped with it and its address is never mistaken for a new
//! context's. One [`GogProgress`] per context: a `ProgressState` per app and the one [`ResumeBaselines`] the TS kept per
//! runtime (`gogRuntime.resumeBaselines`). A run start hands the app a fresh parser state (`gog-progress-fresh-state-per-run`);
//! the baselines stay, so a paused download folds its finished bytes back in when it resumes, and are cleared only by
//! [`clear_baseline`] (an error or a finished run). The sink holds no timer and no task.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use gamelib_core::process::Pipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;

use crate::ctx::GogCtx;
use crate::library::reads::game_info_or_stub;
use crate::parse::progress::{Action, ChunkOutcome, ProgressState, ResumeBaselines};

/// The renderer message of an update.
pub const PROGRESS_UPDATE: &str = "progressUpdate";
/// The frame the sidecar's watchdog listener turns back into the backend bus event `progressUpdate-<app>`.
pub const PROGRESS_FRAME: &str = "gogProgress";

#[derive(Default)]
struct Inner {
    states: HashMap<String, ProgressState>,
    baselines: ResumeBaselines,
}

/// One context's parser states (per app) and its resume baselines (one for every game).
#[derive(Default)]
pub struct GogProgress {
    inner: Mutex<Inner>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

impl GogProgress {
    /// The baseline held for `app` (the TS `Map` entry), for a test.
    pub fn baseline(&self, app: &str) -> Option<f64> {
        lock(&self.inner).baselines.baseline(app)
    }

    /// `clearResumeBaseline(app)`.
    pub fn clear_baseline(&self, app: &str) {
        lock(&self.inner).baselines.clear_resume_baseline(app);
    }

    fn begin(&self, app: &str, action: Action) {
        lock(&self.inner)
            .states
            .entry(app.to_string())
            .or_default()
            .begin_run(action);
    }

    fn chunk(&self, app: &str, action: Action, pipe: Pipe, text: &str) -> ChunkOutcome {
        let mut inner = lock(&self.inner);
        let Inner { states, baselines } = &mut *inner;
        states
            .entry(app.to_string())
            .or_default()
            .on_pipe_chunk(action, pipe, text, baselines, app)
    }

    fn finish(&self, app: &str, action: Action) -> Vec<ChunkOutcome> {
        let mut inner = lock(&self.inner);
        let Inner { states, baselines } = &mut *inner;
        states
            .entry(app.to_string())
            .or_default()
            .finish_run(action, baselines, app)
    }
}

type Registry = Mutex<Vec<(Weak<LaunchCtx>, Arc<GogProgress>)>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// The progress state of `ctx`: the one every clone of the context shares. A context that has been dropped is forgotten
/// here on the next call.
pub fn progress_for(ctx: &GogCtx) -> Arc<GogProgress> {
    let mut entries = registry().lock().unwrap_or_else(|e| e.into_inner());
    entries.retain(|(weak, _)| weak.strong_count() > 0);
    let key = Arc::as_ptr(&ctx.launch);
    if let Some((_, found)) = entries
        .iter()
        .find(|(weak, _)| std::ptr::eq(weak.as_ptr(), key))
    {
        return Arc::clone(found);
    }
    let fresh = Arc::new(GogProgress::default());
    entries.push((Arc::downgrade(&ctx.launch), Arc::clone(&fresh)));
    fresh
}

/// `resumeBaselines.clearResumeBaseline(app)` on the context's baselines.
pub fn clear_baseline(ctx: &GogCtx, app: &str) {
    progress_for(ctx).clear_baseline(app);
}

/// Feeds one run's chunks to the parser and sends what it emits. Created at a run's start: it resets the app's parser
/// state (the resume baselines stay).
pub struct ProgressSink {
    ctx: GogCtx,
    progress: Arc<GogProgress>,
    app_name: String,
    action: Action,
}

impl ProgressSink {
    pub fn new(ctx: &GogCtx, app_name: &str, action: Action) -> ProgressSink {
        let progress = progress_for(ctx);
        progress.begin(app_name, action);
        ProgressSink {
            ctx: ctx.clone(),
            progress,
            app_name: app_name.to_string(),
            action,
        }
    }

    /// The run is over: a last line the pipe never ended is read as it is, and what it completes is sent.
    pub fn finish(&self) {
        for outcome in self.progress.finish(&self.app_name, self.action) {
            self.send(&outcome);
        }
    }

    /// Sends the update an outcome holds, if it holds one.
    fn send(&self, outcome: &ChunkOutcome) {
        let Some(payload) = outcome.payload(&self.app_name) else {
            return;
        };
        // The title is read when the line is written, as the TS reads `getGameInfo()` there.
        let title = match game_info_or_stub(&self.ctx, &self.app_name).get("title") {
            Some(Json::Str(title)) => title.clone(),
            _ => String::new(),
        };
        if let Some(line) = outcome.log_line(&title) {
            self.ctx
                .launch
                .log_sink
                .general(Prefix::Gog, Level::Info, &line);
        }
        self.ctx
            .emitter()
            .emit(PROGRESS_UPDATE, vec![payload.clone()]);
        if let Some(ui) = self.ctx.ui() {
            ui.send_to_sidecar(PROGRESS_FRAME, vec![payload]);
        }
    }
}

impl OutputSink for ProgressSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let outcome = self.progress.chunk(&self.app_name, self.action, pipe, text);
        self.send(&outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_baseline_is_kept_until_it_is_cleared() {
        let progress = GogProgress::default();
        {
            let mut inner = lock(&progress.inner);
            let parsed = crate::parse::progress::GogdlProgress {
                percent: 10.0,
                done: 10.0,
                total: 100.0,
            };
            inner.baselines.resume_adjusted_percent("1", &parsed);
        }
        assert_eq!(progress.baseline("1"), Some(100.0));
        progress.begin("1", Action::Installing);
        assert_eq!(progress.baseline("1"), Some(100.0), "a run start keeps it");
        progress.clear_baseline("1");
        assert_eq!(progress.baseline("1"), None);
    }
}
