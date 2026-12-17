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
        // Outside the `ui` branch: the stall watchdog's tap does not depend on a frame being delivered.
        gamelib_engine::install_observer::progress(&self.app_name, &payload);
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

/// What the unit tests of this crate's taps share: the test binary's one install observer (it is process-wide, so each
/// test uses an app name of its own) and a context rooted in a temporary folder.
#[cfg(test)]
pub(crate) mod observed {
    use gamelib_launch::runner::stream::LaunchLogSink;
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

    use crate::ctx::{GogCtx, GogPaths, Platform};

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
    pub(crate) fn ctx(root: &Path, ui: Option<Arc<Frames>>) -> GogCtx {
        ctx_with(root, ui, None)
    }

    /// [`ctx`], headless, whose launch context logs to `sink`.
    pub(crate) fn ctx_logging(root: &Path, sink: Arc<dyn LaunchLogSink>) -> GogCtx {
        ctx_with(root, None, Some(sink))
    }

    fn ctx_with(
        root: &Path,
        ui: Option<Arc<Frames>>,
        sink: Option<Arc<dyn LaunchLogSink>>,
    ) -> GogCtx {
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
        let mut launch = LaunchCtx::new(engine, knownfix, wine, info);
        if let Some(sink) = sink {
            launch = launch.with_log_sink(sink);
        }
        GogCtx::new(
            Arc::new(launch),
            GogPaths::derive(root, root, &root.join("tools")),
            Platform::Linux,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::observed::{ctx, recorder, Frames};
    use super::*;
    use gamelib_testutil::FakeHome;

    /// One gogdl progress report, as gogdl 1.3.0 prints it on stderr.
    fn report(percent: &str, done: u64, total: u64, downloaded: &str) -> String {
        format!(
            "[PROGRESS] INFO: = Progress: {percent} {done}/{total}, Running for: 00:00:05, ETA: 00:01:00\n\
             [PROGRESS] INFO: = Downloaded: {downloaded} MiB, Written: 0.00 MiB\n\
             [PROGRESS] INFO:  + Download\t- 1.00 MiB/s (raw) / 2.00 MiB/s (decompressed)\n\
             [PROGRESS] INFO:  + Disk\t- 3.00 MiB/s (write) / 0.00 MiB/s (read)\n"
        )
    }

    #[test]
    fn an_update_reaches_the_observer_with_the_payload_its_frame_carries() {
        let recorder = recorder();
        let home = FakeHome::new("gog-observer-frame-");
        let frames = Arc::new(Frames::default());
        let ctx = ctx(home.root(), Some(frames.clone()));
        let app = "observer-gog-frame";

        let sink = ProgressSink::new(&ctx, app, Action::Installing);
        sink.chunk(Pipe::Stderr, &report("12.50", 125, 1000, "1.25"));
        sink.finish();

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["progress"]["percent"].as_f64(), Some(12.5));
        assert_eq!(
            frames.sent(),
            vec![(PROGRESS_FRAME.to_string(), vec![seen[0].clone()])]
        );
    }

    #[test]
    fn an_update_reaches_the_observer_with_no_ui() {
        let recorder = recorder();
        let home = FakeHome::new("gog-observer-headless-");
        let ctx = ctx(home.root(), None);
        let app = "observer-gog-headless";

        let sink = ProgressSink::new(&ctx, app, Action::Updating);
        sink.chunk(Pipe::Stderr, &report("40.00", 400, 1000, "4.00"));
        sink.finish();

        let seen = recorder.progress_of(app);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["appName"], app);
        assert_eq!(seen[0]["status"], "updating");
    }

    fn percents_of(payloads: &[serde_json::Value]) -> Vec<f64> {
        payloads
            .iter()
            .map(|payload| payload["progress"]["percent"].as_f64().unwrap())
            .collect()
    }

    /// One `install` run of `app` as `game::install` drives it: a new sink on the shared context, each report as
    /// gogdl prints it, then `finish`. Answers the percents this run handed the observer.
    fn run(ctx: &GogCtx, app: &str, reports: &[(&str, u64, u64)]) -> Vec<f64> {
        let recorder = recorder();
        let before = recorder.progress_of(app).len();
        let sink = ProgressSink::new(ctx, app, Action::Installing);
        for (percent, done, total) in reports {
            sink.chunk(Pipe::Stderr, &report(percent, *done, *total, "1.25"));
        }
        sink.finish();
        percents_of(&recorder.progress_of(app)[before..])
    }

    /// The `gog-download-resume-from-zero` regression (D-08), through the real sink. A resumed gogdl counts from 0
    /// against the bytes that are left; the baselines the context keeps across the two runs fold the finished bytes
    /// back in. An aborted run clears nothing (`game::install` returns on `abort` before its `clear_baseline`).
    #[test]
    fn a_resumed_download_never_reports_below_the_first_runs_last_percent() {
        let home = FakeHome::new("gog-observer-resume-");
        let ctx = ctx(home.root(), None);
        let app = "observer-gog-resume";

        let first = run(
            &ctx,
            app,
            &[
                ("0.00", 0, 1000),
                ("12.50", 125, 1000),
                ("40.00", 400, 1000),
            ],
        );
        assert_eq!(first, [0.0, 12.5, 40.0]);
        assert_eq!(progress_for(&ctx).baseline(app), Some(1000.0));

        let second = run(
            &ctx.clone(),
            app,
            &[("0.00", 0, 600), ("25.00", 150, 600), ("100.00", 600, 600)],
        );
        assert_eq!(second, [40.0, 55.0, 100.0]);
        let last_of_first = *first.last().unwrap();
        assert!(second.iter().all(|percent| *percent >= last_of_first));
    }

    /// The control of the test above: it is the kept baseline that holds the percent up.
    #[test]
    fn without_the_kept_baseline_a_second_run_reports_from_zero() {
        let home = FakeHome::new("gog-observer-no-baseline-");
        let ctx = ctx(home.root(), None);
        let app = "observer-gog-no-baseline";

        assert_eq!(run(&ctx, app, &[("40.00", 400, 1000)]), [40.0]);
        clear_baseline(&ctx, app);
        assert_eq!(run(&ctx, app, &[("0.00", 0, 600)]), [0.0]);
    }

    /// The same two runs from gogdl 1.3.0's recorded output (`install-interrupted`, then `install-resumed`). gogdl keeps
    /// only the files it had finished, 87.8 of the 108.8 MB the first run had counted, so the second run opens at
    /// 18.96%: under the first run's last 23.48%, because those bytes really are downloaded again, and never at the 0%
    /// gogdl prints. An observer must not expect a percent to carry over a resume unchanged.
    #[test]
    fn the_recorded_interrupted_and_resumed_download_resumes_at_its_finished_bytes() {
        let recorder = recorder();
        let home = FakeHome::new("gog-observer-recorded-");
        let ctx = ctx(home.root(), None);
        let app = "observer-gog-recorded";

        let play = |case: &str| {
            let before = recorder.progress_of(app).len();
            let sink = ProgressSink::new(&ctx, app, Action::Installing);
            for chunk in crate::testing::load_transcript_named(case).chunks {
                let pipe = match chunk.pipe {
                    crate::testing::Pipe::Stdout => Pipe::Stdout,
                    crate::testing::Pipe::Stderr => Pipe::Stderr,
                };
                sink.chunk(pipe, &chunk.text);
            }
            sink.finish();
            percents_of(&recorder.progress_of(app)[before..])
        };

        let first = play("install-interrupted");
        assert_eq!(first.last(), Some(&23.48));
        let second = play("install-resumed");
        assert_eq!(second.first(), Some(&18.96));
        assert!(second.iter().all(|percent| *percent >= 18.96), "{second:?}");
        assert_eq!(second.last(), Some(&100.0));
    }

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
