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
        // Outside the `ui` branch: the stall watchdog's tap does not depend on a frame being delivered.
        gamelib_engine::install_observer::progress(&self.app_name, &payload);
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

    use crate::ctx::{LegendaryCtx, LegendaryPaths, Platform};

    #[derive(Default)]
    pub(crate) struct Recorder {
        progress: Mutex<Vec<(String, Value)>>,
    }

    impl Recorder {
        /// The progress payloads received for `app`, in order.
        pub(crate) fn progress_of(&self, app: &str) -> Vec<Value> {
            let seen = self.progress.lock().unwrap();
            let of_app = seen.iter().filter(|(name, _)| name == app);
            of_app.map(|(_, payload)| payload.clone()).collect()
        }
    }

    impl InstallObserver for Recorder {
        fn progress(&self, app_name: &str, payload: &Value) {
            let mut seen = self.progress.lock().unwrap();
            seen.push((app_name.to_string(), payload.clone()));
        }

        fn awaiting_user(&self, _app_name: &str, _awaiting: bool) {}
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
    pub(crate) fn ctx(root: &Path, ui: Option<Arc<Frames>>) -> LegendaryCtx {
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
        LegendaryCtx::new(
            Arc::new(LaunchCtx::new(engine, knownfix, wine, info)),
            LegendaryPaths::derive(root, &root.join("tools"), None),
            Platform::Linux,
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::observed::{ctx, recorder, Frames};
    use super::*;
    use gamelib_testutil::FakeHome;
    use std::sync::Arc;

    /// One legendary progress report, with the manifest size line its percent is computed from.
    const REPORT: &str = "[cli] INFO: Download size: 10.00 MiB (Compression savings: 0.0%)\n\
        [DLManager] INFO: = Progress: 12.50% (1/8), Running for 00:00:05, ETA: 00:01:00\n\
        [DLManager] INFO:  - Downloaded: 1.25 MiB, Written: 2.00 MiB\n\
        [DLManager] INFO:  + Download\t- 1.00 MiB/s (raw) / 2.00 MiB/s (decompressed)\n\
        [DLManager] INFO:  + Disk\t- 3.00 MiB/s (write) / 0.00 MiB/s (read)\n";

    #[test]
    fn a_chunk_outcome_reaches_the_observer_with_the_payload_its_frame_carries() {
        let recorder = recorder();
        let home = FakeHome::new("legendary-observer-frame-");
        let frames = Arc::new(Frames::default());
        let ctx = ctx(home.root(), Some(frames.clone()));
        let app = "observer-legendary-frame";

        let sink = ProgressSink::new(&ctx, app, Action::Installing, f64::NAN);
        sink.chunk(Pipe::Stderr, REPORT);
        sink.finish();

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["appName"], app);
        assert_eq!(seen[0]["runner"], "legendary");
        assert_eq!(seen[0]["progress"]["bytes"], "1.25MB");
        assert_eq!(
            frames.sent(),
            vec![(PROGRESS_FRAME.to_string(), vec![seen[0].clone()])]
        );
    }

    #[test]
    fn a_chunk_outcome_reaches_the_observer_with_no_ui() {
        let recorder = recorder();
        let home = FakeHome::new("legendary-observer-headless-");
        let ctx = ctx(home.root(), None);
        let app = "observer-legendary-headless";

        let sink = ProgressSink::new(&ctx, app, Action::Updating, f64::NAN);
        sink.chunk(Pipe::Stderr, REPORT);
        sink.finish();

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["status"], "updating");
    }
}
