//! The `OutputSink` of a gogdl install or update run (D-14): each chunk gogdl prints goes through the app's
//! [`ProgressState`] (the TS `onInstallOrUpdateOutput`), and each update the parser decides to send is
//!
//! 1. the info log line (`Progress for <title>: ...`, `Gog` prefix),
//! 2. the renderer's `progressUpdate` message (`ctx.emitter()`), with the TS `GameStatus` payload unchanged, and
//! 3. the same payload handed to the install observer (`gamelib_engine::install_observer`), which feeds the download
//!    queue's stall watchdog. Nothing goes to the sidecar (93-22; delta `gog-progress-bus-events-are-observer-calls`).
//!
//! **State.** `ctx.rs` holds no progress slot, so the state lives in a registry of this module keyed by the address of
//! the context's shared launch `Arc` (every clone of a [`GogCtx`] shares it, as it shares the library and auth state) and
//! checked through a `Weak`, so a dropped context's state is dropped with it and its address is never mistaken for a new
//! context's. One [`GogProgress`] per context: a `ProgressState` per app and the one [`ResumeBaselines`] the TS kept per
//! runtime (`gogRuntime.resumeBaselines`). A run start hands the app a fresh parser state (`gog-progress-fresh-state-per-run`);
//! the baselines stay, so a paused download folds its finished bytes back in when it resumes. They are cleared by
//! [`clear_baseline`] (a finished run) and by [`end_failed_run`] (a failed one). The sink holds no timer and no task.
//!
//! **Across processes (G-93-1).** A download outlives GameLib: gogdl keeps its finished files in `.gogdl-resume`, and
//! prints the size of the whole download only on the run that started it. So a baseline is also saved as it is learned,
//! one file per app under gogdl's state folder ([`SavedTotals`]), and offered to each run at its start; the parser takes
//! it up only when gogdl says the run continues an interrupted download. A finished run removes the file. A failed one
//! leaves it, for the retry.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use gamelib_core::process::Pipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::Json;

use crate::ctx::GogCtx;
use crate::library::reads::{game_info_or_stub, is_plain_app_name};
use crate::parse::progress::{Action, ChunkOutcome, ProgressState, ResumeBaselines};

/// The renderer message of an update.
pub const PROGRESS_UPDATE: &str = "progressUpdate";

/// The folder of the saved totals, under gogdl's state folder.
pub const SAVED_TOTALS_DIR: &str = "gamelib-resume-totals";

/// The line for a total that could not be saved. Fixed: no path and no OS message.
const SAVE_FAILED: &str =
    "Could not save the size of a GOG download; if it is resumed after a restart its progress will start at 0%";

/// The line for the total of a finished download that could not be removed.
const REMOVE_FAILED: &str = "Could not remove the saved size of a finished GOG download";

/// Whether a total can be a download's size: a baseline of 0, NaN or infinity is not saved and not read back.
fn is_size(total: f64) -> bool {
    total.is_finite() && total > 0.0
}

/// The saved baselines: one file per app in `dir`, holding the total in bytes. An app name that is not a plain file
/// name has none.
struct SavedTotals {
    dir: PathBuf,
}

impl SavedTotals {
    fn file(&self, app: &str) -> Option<PathBuf> {
        is_plain_app_name(app).then(|| self.dir.join(app))
    }

    fn read(&self, app: &str) -> Option<f64> {
        let text = std::fs::read_to_string(self.file(app)?).ok()?;
        text.trim().parse::<f64>().ok().filter(|t| is_size(*t))
    }

    fn write(&self, app: &str, total: f64) -> io::Result<()> {
        let Some(file) = self.file(app) else {
            return Ok(());
        };
        write_atomic(&file, total.to_string().as_bytes(), Durability::Synced)
    }

    fn remove(&self, app: &str) -> io::Result<()> {
        let Some(file) = self.file(app) else {
            return Ok(());
        };
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
struct Inner {
    states: HashMap<String, ProgressState>,
    baselines: ResumeBaselines,
}

/// One context's parser states (per app) and its resume baselines (one for every game).
#[derive(Default)]
pub struct GogProgress {
    inner: Mutex<Inner>,
    /// Where the baselines outlive the process; `None` (a default one) keeps them in memory only.
    saved: Option<SavedTotals>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

impl GogProgress {
    /// The baseline held for `app` (the TS `Map` entry), for a test.
    pub fn baseline(&self, app: &str) -> Option<f64> {
        lock(&self.inner).baselines.baseline(app)
    }

    /// The total saved for `app`'s interrupted download, if there is one.
    pub fn saved_total(&self, app: &str) -> Option<f64> {
        self.saved.as_ref()?.read(app)
    }

    /// A finished run of `app`: its baseline and its saved total are spent. `Err` is a saved total that could not be
    /// removed; the baseline is cleared either way.
    pub fn clear_baseline(&self, app: &str) -> io::Result<()> {
        lock(&self.inner).baselines.clear_resume_baseline(app);
        self.saved
            .as_ref()
            .map_or(Ok(()), |saved| saved.remove(app))
    }

    /// A failed run of `app`: the baseline it held is dropped and the saved total stays. gogdl keeps its resume file
    /// through a failure to reach GOG, so the retry takes the total up again.
    pub fn end_failed_run(&self, app: &str) {
        lock(&self.inner).baselines.clear_resume_baseline(app);
    }

    fn begin(&self, app: &str, action: Action) {
        let saved = self.saved_total(app);
        let mut inner = lock(&self.inner);
        inner.baselines.offer_saved_total(app, saved);
        inner
            .states
            .entry(app.to_string())
            .or_default()
            .begin_run(action);
    }

    /// Runs `read` on the parser state of `app`, and saves the app's baseline when what was read changed it (once a
    /// run at most: gogdl's total is fixed for a run). The second answer is how the save went.
    fn parse<T>(
        &self,
        app: &str,
        read: impl FnOnce(&mut ProgressState, &mut ResumeBaselines) -> T,
    ) -> (T, io::Result<()>) {
        let mut inner = lock(&self.inner);
        let Inner { states, baselines } = &mut *inner;
        let before = baselines.baseline(app);
        let answer = read(states.entry(app.to_string()).or_default(), baselines);
        let after = baselines.baseline(app);
        let save = match (&self.saved, after) {
            (Some(saved), Some(total)) if after != before && is_size(total) => {
                saved.write(app, total)
            }
            _ => Ok(()),
        };
        (answer, save)
    }

    fn chunk(
        &self,
        app: &str,
        action: Action,
        pipe: Pipe,
        text: &str,
    ) -> (ChunkOutcome, io::Result<()>) {
        self.parse(app, |state, baselines| {
            state.on_pipe_chunk(action, pipe, text, baselines, app)
        })
    }

    fn finish(&self, app: &str, action: Action) -> (Vec<ChunkOutcome>, io::Result<()>) {
        self.parse(app, |state, baselines| {
            state.finish_run(action, baselines, app)
        })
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
    let fresh = Arc::new(GogProgress {
        inner: Mutex::default(),
        saved: Some(SavedTotals {
            dir: ctx.paths.gogdl_config_path.join(SAVED_TOTALS_DIR),
        }),
    });
    entries.push((Arc::downgrade(&ctx.launch), Arc::clone(&fresh)));
    fresh
}

/// `resumeBaselines.clearResumeBaseline(app)` on the context's baselines, for a run that finished: the saved total
/// goes too.
pub fn clear_baseline(ctx: &GogCtx, app: &str) {
    if progress_for(ctx).clear_baseline(app).is_err() {
        ctx.launch
            .log_sink
            .general(Prefix::Gog, Level::Warning, REMOVE_FAILED);
    }
}

/// [`GogProgress::end_failed_run`] on the context's baselines, for a run that failed.
pub fn end_failed_run(ctx: &GogCtx, app: &str) {
    progress_for(ctx).end_failed_run(app);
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
        let (outcomes, save) = self.progress.finish(&self.app_name, self.action);
        self.note(save);
        for outcome in outcomes {
            self.send(&outcome);
        }
    }

    /// A baseline that could not be saved costs the display after a restart, never the run: it is one line.
    fn note(&self, save: io::Result<()>) {
        if save.is_err() {
            self.ctx
                .launch
                .log_sink
                .general(Prefix::Gog, Level::Warning, SAVE_FAILED);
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
        gamelib_engine::install_observer::progress(&self.app_name, &payload);
    }
}

impl OutputSink for ProgressSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let (outcome, save) = self.progress.chunk(&self.app_name, self.action, pipe, text);
        self.note(save);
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

        fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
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
    fn an_update_reaches_the_observer_and_sends_the_sidecar_no_frame() {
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
        assert_eq!(frames.sent(), []);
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
        let home = FakeHome::new("gog-observer-recorded-");
        let ctx = ctx(home.root(), None);
        let app = "observer-gog-recorded";

        let first = play(&ctx, app, "install-interrupted");
        assert_eq!(first.last(), Some(&23.48));
        let second = play(&ctx, app, "install-resumed");
        assert_eq!(second.first(), Some(&18.96));
        assert!(second.iter().all(|percent| *percent >= 18.96), "{second:?}");
        assert_eq!(second.last(), Some(&100.0));
    }

    /// The same two recordings with a quit and a relaunch between them (G-93-1).
    #[test]
    fn the_recorded_download_resumed_in_a_new_process_resumes_at_its_finished_bytes() {
        let home = FakeHome::new("gog-observer-recorded-relaunch-");
        let app = "observer-gog-recorded-relaunch";

        let process = ctx(home.root(), None);
        assert_eq!(
            play(&process, app, "install-interrupted").last(),
            Some(&23.48)
        );
        drop(process);

        let process = ctx(home.root(), None);
        let second = play(&process, app, "install-resumed");
        assert_eq!(second.first(), Some(&18.96));
        assert!(second.iter().all(|percent| *percent >= 18.96), "{second:?}");
        assert_eq!(second.last(), Some(&100.0));
    }

    /// Feeds one recorded gogdl run to a new sink on `ctx`, chunk for chunk. Answers the percents it handed the observer.
    fn play(ctx: &GogCtx, app: &str, case: &str) -> Vec<f64> {
        let recorder = recorder();
        let before = recorder.progress_of(app).len();
        let sink = ProgressSink::new(ctx, app, Action::Installing);
        for chunk in crate::testing::load_transcript_named(case).chunks {
            let pipe = match chunk.pipe {
                crate::testing::Pipe::Stdout => Pipe::Stdout,
                crate::testing::Pipe::Stderr => Pipe::Stderr,
            };
            sink.chunk(pipe, &chunk.text);
        }
        sink.finish();
        percents_of(&recorder.progress_of(app)[before..])
    }

    /// What gogdl prints before the first report of a run that found its `.gogdl-resume` file.
    const CONTINUING: &str = "[TASK_EXEC] INFO: Attempting to continue the download\n";

    /// [`run`], for a run gogdl says it is continuing.
    fn resumed_run(ctx: &GogCtx, app: &str, reports: &[(&str, u64, u64)]) -> Vec<f64> {
        let recorder = recorder();
        let before = recorder.progress_of(app).len();
        let sink = ProgressSink::new(ctx, app, Action::Installing);
        sink.chunk(Pipe::Stderr, CONTINUING);
        for (percent, done, total) in reports {
            sink.chunk(Pipe::Stderr, &report(percent, *done, *total, "1.25"));
        }
        sink.finish();
        percents_of(&recorder.progress_of(app)[before..])
    }

    /// G-93-1, with the job totals of the Alan Wake download it was found on. Each context over the one folder is a
    /// process: dropping it drops everything the process held in memory, as a quit does. gogdl counts a resumed
    /// download from 0 against the bytes that are left, so only a total that outlived the process can place it.
    #[test]
    fn a_download_resumed_after_a_relaunch_reports_against_the_whole_game() {
        const WHOLE: u64 = 9_670_254_802;
        const AFTER_QUIT: u64 = 7_771_771_512;
        const AFTER_STOP: u64 = 3_430_614_218;
        let home = FakeHome::new("gog-observer-relaunch-");
        let app = "observer-gog-relaunch";

        let process = ctx(home.root(), None);
        assert_eq!(
            run(
                &process,
                app,
                &[("0.00", 0, WHOLE), ("22.02", 2_129_390_107, WHOLE)]
            ),
            [0.0, 22.02]
        );
        drop(process);

        // Quit and relaunch: the finished files are 19.63% of the game.
        let process = ctx(home.root(), None);
        assert_eq!(
            resumed_run(&process, app, &[("0.00", 0, AFTER_QUIT)]),
            [19.63]
        );
        // Stopped before another file finished, and Install pressed again: the same place.
        assert_eq!(
            resumed_run(&process, app, &[("0.00", 0, AFTER_QUIT)]),
            [19.63]
        );
        drop(process);

        // A second relaunch, more files finished. The total is still the first run's, not the second's.
        let process = ctx(home.root(), None);
        assert_eq!(
            resumed_run(&process, app, &[("2.18", 74_823_724, AFTER_STOP)]),
            [65.3]
        );
    }

    /// A process that started a download of 1000 bytes and was quit at 40%.
    fn interrupted_at_40_percent(root: &std::path::Path, app: &str) {
        let process = ctx(root, None);
        assert_eq!(run(&process, app, &[("40.00", 400, 1000)]), [40.0]);
    }

    /// The saved total belongs to the download gogdl continues. A download it starts over (the files were deleted, or
    /// other options were chosen) is measured against its own size, or it would open part done with nothing on disk.
    #[test]
    fn a_fresh_download_after_a_relaunch_does_not_take_up_the_saved_total() {
        let home = FakeHome::new("gog-observer-fresh-");
        let app = "observer-gog-fresh";
        interrupted_at_40_percent(home.root(), app);

        let process = ctx(home.root(), None);
        assert_eq!(run(&process, app, &[("0.00", 0, 600)]), [0.0]);
        assert_eq!(
            progress_for(&process).saved_total(app),
            Some(600.0),
            "the new download's size replaces the old one"
        );
    }

    #[test]
    fn a_finished_download_removes_its_saved_total() {
        let home = FakeHome::new("gog-observer-finished-");
        let app = "observer-gog-finished";
        interrupted_at_40_percent(home.root(), app);

        let process = ctx(home.root(), None);
        assert_eq!(resumed_run(&process, app, &[("0.00", 0, 600)]), [40.0]);
        clear_baseline(&process, app);
        assert_eq!(progress_for(&process).saved_total(app), None);
        drop(process);

        let process = ctx(home.root(), None);
        assert_eq!(resumed_run(&process, app, &[("0.00", 0, 600)]), [0.0]);
    }

    #[test]
    fn a_retry_after_a_failed_run_reports_against_the_whole_game() {
        let home = FakeHome::new("gog-observer-retry-");
        let app = "observer-gog-retry";
        interrupted_at_40_percent(home.root(), app);

        // The resume after the relaunch fails before gogdl reports anything.
        let process = ctx(home.root(), None);
        assert!(resumed_run(&process, app, &[]).is_empty());
        end_failed_run(&process, app);
        assert_eq!(progress_for(&process).baseline(app), None);
        assert_eq!(resumed_run(&process, app, &[("0.00", 0, 600)]), [40.0]);
    }

    #[test]
    fn a_saved_total_never_lowers_the_size_gogdl_reports() {
        for (saved, percent) in [(999, 25.0), (1000, 25.0), (1001, 25.07)] {
            let home = FakeHome::new("gog-observer-neighbour-");
            let app = "observer-gog-neighbour";
            let dir = ctx(home.root(), None)
                .paths
                .gogdl_config_path
                .join(SAVED_TOTALS_DIR);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(app), saved.to_string()).unwrap();

            let process = ctx(home.root(), None);
            assert_eq!(
                resumed_run(&process, app, &[("25.00", 250, 1000)]),
                [percent],
                "saved {saved}"
            );
        }
    }

    #[test]
    fn a_saved_total_that_is_not_a_size_is_not_read() {
        for text in ["", "  ", "x", "0", "-5", "NaN", "inf"] {
            let home = FakeHome::new("gog-observer-not-a-size-");
            let app = "observer-gog-not-a-size";
            let process = ctx(home.root(), None);
            let dir = process.paths.gogdl_config_path.join(SAVED_TOTALS_DIR);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(app), text).unwrap();

            assert_eq!(progress_for(&process).saved_total(app), None, "{text:?}");
            assert_eq!(
                resumed_run(&process, app, &[("25.00", 150, 600)]),
                [25.0],
                "{text:?}"
            );
        }
    }

    #[test]
    fn an_app_name_that_is_not_a_file_name_saves_nothing() {
        let home = FakeHome::new("gog-observer-name-");
        let saved = SavedTotals {
            dir: home.root().join("totals"),
        };
        for app in ["../escape", "a/b", "a\\b", "..", ""] {
            saved.write(app, 1000.0).unwrap();
            assert_eq!(saved.read(app), None, "{app:?}");
            saved.remove(app).unwrap();
        }
        assert!(!home.root().join("totals").exists());
        assert!(!home.root().join("escape").exists());
    }

    /// gogdl's line can be cut by a pipe read, and can arrive in one read with the first report.
    #[test]
    fn the_continuing_line_is_read_however_the_pipe_cuts_it() {
        let recorder = recorder();
        let first_report = report("0.00", 0, 600, "1.25");
        let (head, tail) = CONTINUING.split_at(30);
        let deliveries = [
            vec![format!("{CONTINUING}{first_report}")],
            vec![head.to_string(), format!("{tail}{first_report}")],
            vec![head.to_string(), tail.to_string(), first_report.clone()],
        ];
        for pieces in deliveries {
            let home = FakeHome::new("gog-observer-cut-");
            let app = "observer-gog-cut";
            interrupted_at_40_percent(home.root(), app);

            let process = ctx(home.root(), None);
            let before = recorder.progress_of(app).len();
            let sink = ProgressSink::new(&process, app, Action::Installing);
            for piece in &pieces {
                sink.chunk(Pipe::Stderr, piece);
            }
            sink.finish();
            assert_eq!(
                percents_of(&recorder.progress_of(app)[before..]),
                [40.0],
                "{pieces:?}"
            );
        }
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
        progress.clear_baseline("1").unwrap();
        assert_eq!(progress.baseline("1"), None);
    }
}
