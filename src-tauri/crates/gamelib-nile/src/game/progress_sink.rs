//! The `OutputSink` of a nile install or update run (92.2-18, D-13, D-14): each piece nile prints goes through the app's
//! [`ProgressParser`] (the TS `onInstallOrUpdateOutput`), and each update the parser decides to send is
//!
//! 1. the info log line (`Progress for <title>: ...`, `Nile` prefix),
//! 2. the renderer's `progressUpdate` message (`ctx.emitter()`), with the TS `GameStatus` payload unchanged, and
//! 3. the same payload as a `nileProgress` frame to the sidecar (`ctx.ui()` `send_to_sidecar`; dropped when the engine has
//!    no UI, as headless), so the TS install-stall watchdog, which re-arms only on the backend bus event
//!    `progressUpdate-<app>`, keeps seeing progress until phase 93 replaces it (delta
//!    `nile-progress-and-setup-bus-events-are-sidecar-frames`).
//!
//! **State.** The TS kept `tmpProgress` on the game object, so it lived as long as the app did: a run that stopped part way
//! left its fields for the next run's first update (`install-resumed` pins the 142 updates that follow). `ctx.rs` holds no
//! progress slot, so the parsers live in a registry of this module keyed by the address of the context's shared launch
//! `Arc` (every clone of a [`NileCtx`] shares it, as it shares the library and auth state) and checked through a `Weak`, so a
//! dropped context's parsers are dropped with it. One [`ProgressParser`] per app, kept across runs as the TS did. The sink
//! holds no timer and no task.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use gamelib_core::process::Pipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;

use crate::ctx::NileCtx;
use crate::parse::progress::{Action, Progress, ProgressParser};

/// The renderer message of an update.
pub const PROGRESS_UPDATE: &str = "progressUpdate";
/// The frame the sidecar's watchdog listener turns back into the backend bus event `progressUpdate-<app>`.
pub const PROGRESS_FRAME: &str = "nileProgress";

/// One context's parsers, one per app.
#[derive(Default)]
pub struct NileProgress {
    parsers: Mutex<HashMap<String, ProgressParser>>,
}

fn lock(
    parsers: &Mutex<HashMap<String, ProgressParser>>,
) -> MutexGuard<'_, HashMap<String, ProgressParser>> {
    parsers.lock().unwrap_or_else(|e| e.into_inner())
}

impl NileProgress {
    fn chunk(&self, app: &str, text: &str) -> Option<Progress> {
        lock(&self.parsers)
            .entry(app.to_string())
            .or_default()
            .on_chunk(text)
    }
}

type Registry = Mutex<Vec<(Weak<LaunchCtx>, Arc<NileProgress>)>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// The progress state of `ctx`: the one every clone of the context shares. A context that has been dropped is forgotten here
/// on the next call.
pub fn progress_for(ctx: &NileCtx) -> Arc<NileProgress> {
    let mut entries = registry().lock().unwrap_or_else(|e| e.into_inner());
    entries.retain(|(weak, _)| weak.strong_count() > 0);
    let key = Arc::as_ptr(&ctx.launch);
    if let Some((_, found)) = entries
        .iter()
        .find(|(weak, _)| std::ptr::eq(weak.as_ptr(), key))
    {
        return Arc::clone(found);
    }
    let fresh = Arc::new(NileProgress::default());
    entries.push((Arc::downgrade(&ctx.launch), Arc::clone(&fresh)));
    fresh
}

/// Feeds one run's pieces to the app's parser and sends what it emits.
pub struct ProgressSink {
    ctx: NileCtx,
    progress: Arc<NileProgress>,
    app_name: String,
    action: Action,
}

impl ProgressSink {
    pub fn new(ctx: &NileCtx, app_name: &str, action: Action) -> ProgressSink {
        ProgressSink {
            ctx: ctx.clone(),
            progress: progress_for(ctx),
            app_name: app_name.to_string(),
            action,
        }
    }

    /// Sends the update, if there is one.
    fn send(&self, update: &Progress) {
        let payload = update.payload(&self.app_name, self.action);
        // The title is read when the line is written, as the TS reads `getGameInfo()` there (and logs the same error when the
        // library has no entry).
        let title = match super::game_info_or_stub(&self.ctx, &self.app_name).get("title") {
            Some(Json::Str(title)) => title.clone(),
            _ => String::new(),
        };
        self.ctx
            .launch
            .log_sink
            .general(Prefix::Nile, Level::Info, &update.log_line(&title));
        self.ctx
            .emitter()
            .emit(PROGRESS_UPDATE, vec![payload.clone()]);
        if let Some(ui) = self.ctx.ui() {
            ui.send_to_sidecar(PROGRESS_FRAME, vec![payload]);
        }
    }
}

impl OutputSink for ProgressSink {
    /// Both pipes alike: the TS `onOutput(data)` read a piece whichever pipe it came from.
    fn chunk(&self, _pipe: Pipe, text: &str) {
        if let Some(update) = self.progress.chunk(&self.app_name, text) {
            self.send(&update);
        }
    }
}
