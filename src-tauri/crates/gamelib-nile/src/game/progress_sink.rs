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
        // Outside the `ui` branch: the stall watchdog's tap does not depend on a frame being delivered.
        gamelib_engine::install_observer::progress(&self.app_name, &payload);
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

/// What the unit tests of this crate's taps share: the test binary's one install observer (it is process-wide, so each
/// test uses an app name of its own) and a context rooted in a temporary folder.
#[cfg(test)]
pub(crate) mod observed {
    use std::path::Path;
    use std::sync::{Arc, Mutex, OnceLock};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
    use gamelib_engine::install_observer::{self, InstallObserver};
    use gamelib_engine::sinks::EngineUi;
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_launch::ctx::LaunchCtx;
    use gamelib_proc::SpecProcRunner;
    use gamelib_store::host::StoreHost;
    use gamelib_wine::ctx::WineCtx;
    use serde_json::Value;

    use crate::ctx::{NileCtx, NilePaths, Platform};

    #[derive(Default)]
    pub(crate) struct Recorder {
        progress: Mutex<Vec<(String, Value)>>,
        awaiting: Mutex<Vec<(String, bool)>>,
    }

    impl Recorder {
        /// The progress payloads received for `app`, in order.
        pub(crate) fn progress_of(&self, app: &str) -> Vec<Value> {
            let seen = self.progress.lock().unwrap();
            let of_app = seen.iter().filter(|(name, _)| name == app);
            of_app.map(|(_, payload)| payload.clone()).collect()
        }

        /// The awaiting-user calls received for `app`, in order.
        pub(crate) fn awaiting_of(&self, app: &str) -> Vec<bool> {
            let seen = self.awaiting.lock().unwrap();
            let of_app = seen.iter().filter(|(name, _)| name == app);
            of_app.map(|(_, awaiting)| *awaiting).collect()
        }
    }

    impl InstallObserver for Recorder {
        fn progress(&self, app_name: &str, payload: &Value) {
            let mut seen = self.progress.lock().unwrap();
            seen.push((app_name.to_string(), payload.clone()));
        }

        fn awaiting_user(&self, app_name: &str, awaiting: bool) {
            let mut seen = self.awaiting.lock().unwrap();
            seen.push((app_name.to_string(), awaiting));
        }
    }

    pub(crate) fn recorder() -> Arc<Recorder> {
        static RECORDER: OnceLock<Arc<Recorder>> = OnceLock::new();
        Arc::clone(RECORDER.get_or_init(|| {
            let recorder = Arc::new(Recorder::default());
            assert!(
                install_observer::set(recorder.clone()),
                "another test of this binary set the install observer"
            );
            recorder
        }))
    }

    /// The frames a context sent at the sidecar.
    #[derive(Default)]
    pub(crate) struct Frames(Mutex<Vec<(String, Vec<Value>)>>);

    impl Frames {
        pub(crate) fn sent(&self) -> Vec<(String, Vec<Value>)> {
            self.0.lock().unwrap().clone()
        }
    }

    impl EngineUi for Frames {
        fn notify(&self, _title: &str, _body: &str) {}

        fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
            false
        }

        fn raise_main_window(&self) {}

        fn send_to_sidecar(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    /// A context rooted in `root`, with `ui` as its sidecar seam (`None`: headless). Nothing reads the real profile.
    pub(crate) fn ctx(root: &Path, ui: Option<Arc<Frames>>) -> NileCtx {
        let mut engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_proc(Arc::new(SpecProcRunner));
        if let Some(ui) = ui {
            engine = engine.with_ui(ui);
        }
        let engine = Arc::new(engine);
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "1.2.3",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                temp: root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        NileCtx::new(
            Arc::new(LaunchCtx::new(engine, knownfix, wine, info)),
            NilePaths::derive(root, root, &root.join("tools")),
            Platform::Linux,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::observed::{ctx, recorder, Frames};
    use super::*;
    use gamelib_testutil::FakeHome;

    /// One nile progress report.
    const REPORT: &str =
        "[PROGRESS] INFO: = Progress: 12.50 125/1000, Running for: 00:00:05, ETA: 00:01:00\n\
        [PROGRESS] INFO: = Downloaded: 1.25 MiB, Written: 0.00 MiB\n\
        [PROGRESS] INFO:  + Download\t- 1.00 MiB/s (raw) / 2.00 MiB/s (decompressed)\n\
        [PROGRESS] INFO:  + Disk\t- 3.00 MiB/s (write) / 0.00 MiB/s (read)\n";

    #[test]
    fn an_update_reaches_the_observer_with_the_payload_its_frame_carries() {
        let recorder = recorder();
        let home = FakeHome::new("nile-observer-frame-");
        let frames = Arc::new(Frames::default());
        let ctx = ctx(home.root(), Some(frames.clone()));
        let app = "observer-nile-frame";

        ProgressSink::new(&ctx, app, Action::Installing).chunk(Pipe::Stderr, REPORT);

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["appName"], app);
        assert_eq!(seen[0]["progress"]["percent"].as_f64(), Some(12.5));
        assert_eq!(
            frames.sent(),
            vec![(PROGRESS_FRAME.to_string(), vec![seen[0].clone()])]
        );
    }

    #[test]
    fn an_update_reaches_the_observer_with_no_ui() {
        let recorder = recorder();
        let home = FakeHome::new("nile-observer-headless-");
        let ctx = ctx(home.root(), None);
        let app = "observer-nile-headless";

        ProgressSink::new(&ctx, app, Action::Updating).chunk(Pipe::Stderr, REPORT);

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["status"], "updating");
    }
}
