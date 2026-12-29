//! The Rust replay of `golden/runner` (88.2-01 recorded 93 `callRunner` cases from the TypeScript):
//! spawn (program, argv, the whole env, cwd, the timeout opt-out, the hidden-window flag, the tracked key),
//! the log entries at the writer boundary with their rotate flags, the general log lines, the stream the
//! caller saw, the abort and error-handler calls in order, and the result.
//!
//! A run goes through a scripted spawn seam (`CaseRunner`) that delivers the recorded chunks in order, so a
//! difference here is the runner's, not the pipe's. Read boundaries are an OS artefact (the
//! `chunk-boundaries` delta) and `runner_real.rs` covers them with real children.
//!
//! The one case whose recorded options carry a log sanitizer hands `callRunner` a function local to the TS
//! test (`mask-secret`), which neither named sanitizer reproduces: it replays with no sanitizer and is
//! compared on everything except the text of the raw entries written to the log writers (the
//! `test-local-sanitizer` delta). The named sanitizers replay in `golden_redaction.rs`. A count floor lives
//! here next to the replay (equal to the cases it compares), so editing the JSON alone cannot lower the bar.
//!
//! The 24 cases recorded under the `runner.call.launch` site belong to the game class and replay through the
//! game path (88.2-11): the call asks a scripted `GameSpawner` for the game, which writes the recorded chunks
//! to the capture file the runner handed it and starts a real stub process (`gamelib-launch-stub-game`: it
//! exits with the recorded code, ends itself with SIGTERM, or idles until the replay stops it through the
//! tracked registry or the abort id, as the recorded `killedByUs` and `abortWhileHeld` say). A game's two
//! streams share one capture file, so those cases are compared under the `game-merged-streams` delta.
//!
//! The general log lines (`Running command:`, `Abort command`, `Error running command`) are compared under the
//! `general-log-paths-and-env-reduced` delta (quick 261127-u6h): `gamelib.log` is uploadable, so Rust writes the
//! runner and every deep absolute argument by file name and the env as names only. The recorded `events.json`
//! lines stay as the TS wrote them; `reduced_want_parts` derives the expected line through
//! `tests/log_oracle/mod.rs`, which does not call the production reduction, and every general line is checked to
//! carry no rig placeholder and no deep absolute path.
//!
//! The Windows PowerShell form is compared under the `powershell-verbatim-literals` delta (quick 261129-21p): the
//! TS wrote the runner path and each argument as a PowerShell double-quoted (expandable) string, so `$` and a
//! backtick in a value were expanded and `$(...)` ran; Rust writes each as a single-quoted (verbatim) string. The
//! recorded files stay as the TS wrote them and the replay rewrites the WANT side (the spawn argv, `fullCommand`,
//! the writers' header and the general lines) through `tests/ps_oracle/mod.rs`, which calls no `gamelib_launch`
//! function. `VERBATIM_RUNNER_STRINGS` pins how many recorded strings that is.
//!
//! The result's stdout and stderr and the error handler's text are compared under the `result-trimmed-once` delta
//! (quick 261129-adr): the TS trimmed each chunk as it was pushed to the window, so a token a pipe cut at a space
//! lost the space (and a stderr cut gained a newline), and stdout read in more than one chunk lost the line
//! breaks between the reads; Rust keeps the chunks raw and trims each stream's joined text once. The recorded
//! files stay as the TS wrote them and the replay derives the expected strings from each case's recorded chunks
//! through `tests/chunk_oracle/mod.rs`, which calls no `gamelib_launch` function. A game-class case stays under
//! `game-merged-streams`. `TRIM_ONCE_RESULT_STRINGS` and `TRIM_ONCE_ERROR_TEXTS` pin how many recorded strings
//! that moves.
//!
//! Under the `result-window-bytes` delta (quick 261129-adt) a result holds the last 512 KiB of each stream as the
//! child wrote it, whatever the reads, so the same oracle answers the whole printed stream per pipe (the TS kept
//! the last 50 chunks). Every recorded stream is checked to be under the cap, so no cut is derived here, and
//! `BYTE_WINDOW_RESULT_STRINGS` pins how many recorded strings the window changes beyond the trim-once delta.
//!
//! Under the `app-name-from-filtered-parts` delta (quick 261204-9n9) the runner reads a call's app name from its
//! non-empty command parts, so a nile call with a trailing empty part names its app (the TS named the empty string
//! and fell back to the random id). The TS recorders were deleted in 88.2-24 and the change moves one call in one
//! case, so `runner-appname-nile-trailing-empty` was re-recorded by hand: its `calls.json`, `spawns.json` and
//! `logFrames.json` take the values `runner-appname-nile-install` recorded for the same runner and app.
//! `the_filtered_app_name_delta_moves_one_recorded_call` re-derives the moved call through a test-local finder
//! that calls no `gamelib_launch` function, pins the count and checks the hand edit against it.
//!
//! Under the `nile-app-name-ends-at-the-separator` delta (WR-29) a nile call's app name ends at the first `--` after
//! the command word, so the known-fix and caller arguments past it no longer name the app. No recorded nile call
//! holds a `--`, so no recording moves; `the_nile_separator_delta_moves_no_recorded_call` pins that.
//!
//! Under the `helper-runs-hide-the-console` delta (quick 261225-wfx) a helper run asks for no console window; the
//! recorded `windowsHide` is false in every case. Under `game-runs-hide-the-console` (quick 261227-czv) a game run asks
//! for none on Windows either (no recorded game is a console program).

mod chunk_oracle;
mod log_oracle;
mod ps_oracle;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::{
    BoxFuture, ChunkSink, LineSink, Pipe, ProcSpec, SpecOutput, SpecRunner,
};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::game::spawn::{GameSpawn, GameSpawner};
use gamelib_launch::runner::call_runner::{
    abort_run, call_runner, join_path, run_abort, EnvList, RunnerCallArgs, RunnerHost, RunnerProps,
    SpawnClassArg,
};
use gamelib_launch::runner::redact::get_runner_call_without_credentials;
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, LogHandOff, OutputSink};
use gamelib_launch::runner::{RunnerErrors, RunnerEvent, RunnerName, RunnerTables};
use gamelib_launch::CancellationToken;
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde::Deserialize;
use serde_json::{json, Value};

/// The cases this file compares: all 93 of `golden/runner`. A later edit may raise this, never lower it.
const RUNNER_FLOOR: usize = 93;

/// The stub game the scripted spawner starts (feature `harness`).
const STUB: &str = env!("CARGO_BIN_EXE_gamelib-launch-stub-game");

/// What the raw text written to a log writer is blanked to, on both sides, in a case that carries a
/// test-local sanitizer.
const SANITIZED_TEXT: &str = "<sanitized>";

/// What `Math.random()` pinned to in the TS cases, so the abort id of a call with no app name is this.
const TS_RANDOM_ID: &str = "0.4242";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap_or_else(|e| panic!("{path:?}: {e}")))
        .unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn check_floor(what: &str, count: usize, floor: usize) -> Result<(), String> {
    if count < floor {
        return Err(format!(
            "{what}: scanned {count}, below the floor of {floor}"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The recorded cases
// ---------------------------------------------------------------------------------------------

/// `Option<Option<T>>` so an explicit `null` is told from an absent key.
fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
struct ScriptChunk {
    stream: String,
    text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    program: Option<String>,
    #[serde(default)]
    chunks: Vec<ScriptChunk>,
    #[serde(default, deserialize_with = "present")]
    code: Option<Option<i32>>,
    signal: Option<String>,
    #[serde(default)]
    killed_by_us: bool,
    #[serde(default)]
    hold: bool,
    #[serde(default)]
    abort_while_held: bool,
    #[serde(default)]
    abort_after_exit: bool,
    throws: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CaseRunnerSpec {
    name: RunnerName,
    bin: String,
    dir: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaseOptions {
    #[serde(default)]
    env: EnvList,
    cwd: Option<String>,
    abort_id: Option<String>,
    track_key: Option<String>,
    #[serde(default)]
    observe: bool,
    #[serde(default)]
    skip_error_handler: bool,
    log_message_prefix: Option<String>,
    sanitizer: Option<String>,
    #[serde(default)]
    extra_writers: usize,
}

#[derive(Debug, Deserialize)]
struct CaseCall {
    runner: CaseRunnerSpec,
    #[serde(rename = "commandParts")]
    command_parts: Vec<String>,
    #[serde(default)]
    options: CaseOptions,
    instance: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct Direct {
    command: Value,
    #[serde(default)]
    env: EnvList,
    #[serde(rename = "runnerPath")]
    runner_path: String,
    #[serde(default)]
    converts: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    id: String,
    call_site: String,
    platform: String,
    #[serde(default)]
    on_path: Vec<String>,
    #[serde(default)]
    process_env: BTreeMap<String, String>,
    #[serde(default)]
    concurrent: bool,
    instances: Option<usize>,
    direct: Option<Direct>,
    calls: Vec<CaseCall>,
    script: Vec<Step>,
}

fn load_cases() -> Vec<Case> {
    let path = fixtures().join("golden/runner/cases.json");
    serde_json::from_slice(&std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")))
        .unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn class_of(site: &str) -> String {
    read_json(&fixtures().join("golden/classes.json"))[site]
        .as_str()
        .unwrap_or_else(|| panic!("{site} has no class in classes.json"))
        .to_string()
}

// ---------------------------------------------------------------------------------------------
// The scripted spawn seam
// ---------------------------------------------------------------------------------------------

struct CaseRunner {
    steps: Mutex<Vec<(Step, bool)>>,
    specs: Mutex<Vec<ProcSpec>>,
    /// How many of `specs` came through the game spawner rather than the spec runner.
    via_game: AtomicUsize,
    held: Arc<AtomicUsize>,
    release: tokio::sync::watch::Sender<bool>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl CaseRunner {
    fn new(script: &[Step]) -> CaseRunner {
        CaseRunner {
            steps: Mutex::new(script.iter().cloned().map(|s| (s, false)).collect()),
            specs: Mutex::new(Vec::new()),
            via_game: AtomicUsize::new(0),
            held: Arc::new(AtomicUsize::new(0)),
            release: tokio::sync::watch::channel(false).0,
        }
    }

    fn take(&self, program: &str) -> Option<Step> {
        let mut steps = lock(&self.steps);
        for (step, used) in steps.iter_mut() {
            if *used {
                continue;
            }
            if step.program.as_deref().is_some_and(|p| p != program) {
                continue;
            }
            *used = true;
            return Some(step.clone());
        }
        None
    }

    fn unused(&self) -> usize {
        lock(&self.steps).iter().filter(|(_, used)| !used).count()
    }
}

fn exit_of(step: &Step) -> SpecOutput {
    let signal = step.signal.as_deref().map(|name| match name {
        "SIGTERM" => 15,
        other => panic!("the replay knows no signal {other}"),
    });
    SpecOutput {
        code: match step.code {
            None => Some(0),
            Some(code) => code,
        },
        signal,
        ..SpecOutput::default()
    }
}

impl SpecRunner for CaseRunner {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        self.run_streamed(spec, Box::new(|_, _| {}))
    }

    fn run_streamed(&self, spec: ProcSpec, mut on_chunk: ChunkSink) -> BoxFuture<SpecOutput> {
        lock(&self.specs).push(spec.clone());
        let Some(step) = self.take(&spec.program) else {
            return Box::pin(async move {
                SpecOutput {
                    stderr: format!("unscripted process call: {}", spec.program),
                    ..SpecOutput::default()
                }
            });
        };
        let held = Arc::clone(&self.held);
        let mut release = self.release.subscribe();
        Box::pin(async move {
            if let Some(reason) = &step.throws {
                return SpecOutput {
                    stderr: format!("spawn {}: {reason} (the OS error text)", spec.program),
                    ..SpecOutput::default()
                };
            }
            for chunk in &step.chunks {
                let pipe = if chunk.stream == "stdout" {
                    Pipe::Stdout
                } else {
                    Pipe::Stderr
                };
                on_chunk(pipe, &chunk.text);
            }
            let cancelled = SpecOutput {
                cancelled: true,
                ..SpecOutput::default()
            };
            if step.hold {
                let cancel = spec
                    .cancel
                    .clone()
                    .expect("a runner run carries a cancel token");
                if cancel.is_cancelled() {
                    return cancelled;
                }
                held.fetch_add(1, Ordering::SeqCst);
                if step.abort_while_held {
                    tokio::task::yield_now().await;
                    cancel.cancel();
                    return cancelled;
                }
                tokio::select! {
                    _ = cancel.cancelled() => return cancelled,
                    _ = release.wait_for(|released| *released) => {}
                }
            } else {
                tokio::task::yield_now().await;
            }
            if step.abort_after_exit {
                if let Some(cancel) = &spec.cancel {
                    cancel.cancel();
                }
            }
            if step.killed_by_us {
                return cancelled;
            }
            exit_of(&step)
        })
    }
}

/// The game class's scripted spawn seam: it records what the runner asked for (as a `ProcSpec`, so the same
/// comparison reads it), then plays the next step of the case's script as a real stub process.
struct CaseGameSpawner {
    cases: Arc<CaseRunner>,
}

impl GameSpawner for CaseGameSpawner {
    fn spawn(&self, spec: &GameSpawn<'_>) -> std::io::Result<gamelib_proc::GameHandle> {
        let mut recorded = ProcSpec::new("runner-call", spec.program);
        recorded.argv = spec.argv.to_vec();
        recorded.env = spec.env.to_vec();
        recorded.replace_env = true;
        recorded.cwd = spec.cwd.map(PathBuf::from);
        recorded.hide_window = spec.hide_console;
        // A game has no timeout and can be cancelled through the registry: what the helper spec's two
        // golden-visible fields (no timeout, a signal) meant.
        recorded.cancel = Some(CancellationToken::new());
        lock(&self.cases.specs).push(recorded);
        self.cases.via_game.fetch_add(1, Ordering::SeqCst);
        let Some(step) = self.cases.take(spec.program) else {
            return Err(std::io::Error::other("unscripted process call"));
        };
        if let Some(reason) = &step.throws {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                reason.clone(),
            ));
        }
        // The recorded chunks, in order, into the capture file (both pipes share it).
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(spec.capture)?;
        for chunk in &step.chunks {
            file.write_all(chunk.text.as_bytes())?;
        }
        drop(file);
        let mut cmd = std::process::Command::new(STUB);
        if step.hold || step.killed_by_us {
            cmd.arg("idle");
        } else if step.signal.is_some() {
            cmd.arg("term");
        } else {
            let code = step.code.flatten().unwrap_or(0);
            cmd.arg("exit").arg("--code").arg(code.to_string());
        }
        gamelib_proc::spawn_game_tracked(cmd, None)
    }
}

/// A step the replay has to end itself: the recorded run was ended by a kill or by the abort id.
fn needs_stop(step: &Step) -> bool {
    step.hold || step.killed_by_us
}

/// Ends the game the replay's run is waiting on, the way the recorded call was ended: through the abort id
/// when the recording held the run and aborted it, through the tracked registry otherwise.
async fn stop_the_game(ctx: &LaunchCtx, step: &Step) {
    let mut waited = 0;
    let game = loop {
        if let Some(game) = ctx.registry.games().into_iter().next() {
            break game;
        }
        waited += 1;
        assert!(waited < 750, "the scripted game never registered");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    if step.abort_while_held {
        assert!(
            abort_run(ctx, &game.abort_id).await,
            "the abort id found no run"
        );
    } else {
        let ended = ctx
            .registry
            .kill_tracked(&ctx.engine.shutdown, Some(&game.runner), Some(&game.key))
            .await;
        assert_eq!(ended, 1, "the tracked kill ended {ended} runs");
    }
}

// ---------------------------------------------------------------------------------------------
// The recording seams
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct RecordingLogSink {
    frames: Mutex<Vec<Value>>,
    general: Mutex<Vec<(Level, Prefix, String)>>,
}

fn target_json(target: &gamelib_core::paths::LogTarget) -> Value {
    use gamelib_core::paths::LogTarget;
    match target {
        LogTarget::General => json!({ "kind": "general" }),
        LogTarget::GogRedist => json!({ "kind": "gogRedist" }),
        LogTarget::Runner(runner) => json!({ "kind": "runner", "runner": runner.as_str() }),
        LogTarget::Game {
            app_name,
            runner,
            kind,
        } => {
            json!({ "kind": "game", "appName": app_name, "runner": runner.as_str(), "type": kind.as_str() })
        }
    }
}

impl LaunchLogSink for RecordingLogSink {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        let mut frames = lock(&self.frames);
        for batch in batches {
            for (index, entry) in batch.entries.iter().enumerate() {
                let rotate = batch.rotate && index == 0;
                frames.push(match entry {
                    Entry::Raw(text) => json!({
                        "target": target_json(&batch.target),
                        "rotate": rotate,
                        "raw": text,
                    }),
                    Entry::Line {
                        level, prefix, msg, ..
                    } => json!({
                        "target": target_json(&batch.target),
                        "rotate": rotate,
                        "line": { "level": level.as_str(), "prefix": prefix.as_str(), "message": msg },
                    }),
                });
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        lock(&self.general).push((level, prefix, msg.to_string()));
    }
}

struct RecordingErrors {
    tables: Arc<RunnerTables>,
}

impl RunnerErrors for RecordingErrors {
    fn handle(&self, error: &str, app_name: &str, runner: RunnerName) {
        self.tables.note(RunnerEvent::ErrorHandler {
            error: error.to_string(),
            app_name: app_name.to_string(),
            runner: runner.as_str().to_string(),
        });
    }
}

#[derive(Default)]
struct StreamRecorder {
    chunks: Mutex<Vec<String>>,
}

impl OutputSink for StreamRecorder {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        lock(&self.chunks).push(text.to_string());
    }
}

// ---------------------------------------------------------------------------------------------
// The profile a case runs in
// ---------------------------------------------------------------------------------------------

struct Rig {
    home: FakeHome,
}

impl Rig {
    fn new() -> Rig {
        Rig {
            home: FakeHome::new("launch-runner-"),
        }
    }

    fn root(&self) -> &Path {
        self.home.root()
    }

    fn tools(&self) -> PathBuf {
        self.root().join(".config").join("GameLib").join("tools")
    }

    /// The environment the TS ran in: the profile's eight variables and the three pinned ones.
    fn base_env(&self) -> BTreeMap<String, String> {
        let root = self.root().to_string_lossy().into_owned();
        [
            ("HOME", root.clone()),
            ("USERPROFILE", root.clone()),
            ("APPDATA", format!("{root}/AppData/Roaming")),
            ("LOCALAPPDATA", format!("{root}/AppData/Local")),
            ("XDG_CONFIG_HOME", format!("{root}/.config")),
            ("XDG_STATE_HOME", format!("{root}/.local/state")),
            ("XDG_DATA_HOME", format!("{root}/.local/share")),
            ("XDG_CACHE_HOME", format!("{root}/.cache")),
            ("PATH", "/usr/bin:/bin".to_string()),
            ("LANG", "C.UTF-8".to_string()),
            ("USER", "gamelib-oracle".to_string()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    fn expand(&self, text: &str) -> String {
        text.replace("<TOOLS>", &self.tools().to_string_lossy())
            .replace("<HOME>", &self.root().to_string_lossy())
    }

    /// Every profile root in `text` replaced by its placeholder (macOS `/var` is `/private/var`).
    fn normalise_text(&self, text: &str) -> String {
        let mut roots = vec![self.root().to_path_buf()];
        if let Ok(real) = std::fs::canonicalize(self.root()) {
            if real != self.root() {
                roots.insert(0, real);
            }
        }
        let mut out = text.to_string();
        for root in roots {
            let tools = root.join(".config").join("GameLib").join("tools");
            out = out
                .replace(tools.to_string_lossy().as_ref(), "<TOOLS>")
                .replace(root.to_string_lossy().as_ref(), "<HOME>");
        }
        out
    }

    fn launch_ctx(&self, platform: Platform, runner: Arc<dyn SpecRunner>) -> LaunchCtx {
        let root = self.root().to_path_buf();
        let app_folder = root.join(".config").join("GameLib");
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                platform,
                EnginePaths {
                    tools_path: app_folder.join("tools"),
                    user_data: root
                        .join("Library")
                        .join("Application Support")
                        .join("GameLib"),
                    app_folder: app_folder.clone(),
                    user_home: root.clone(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            )
            .with_proc(runner),
        );
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            Some(root.join("public").join("fixes")),
            "https://relay.test",
            "0.0.0",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: app_folder.clone(),
                user_data: app_folder,
                temp: root.join("tmp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        LaunchCtx::new(engine, knownfix, wine, info)
    }
}

fn platform_of(name: &str) -> Platform {
    match name {
        "linux" => Platform::Linux,
        "darwin" => Platform::Mac,
        "win32" => Platform::Windows,
        other => panic!("unknown platform {other}"),
    }
}

fn log_prefix_of(runner: RunnerName) -> &'static str {
    match runner {
        RunnerName::Legendary => "Legendary",
        RunnerName::Gog => "Gog",
        RunnerName::Nile => "Nile",
        RunnerName::Sideload => "Sideload",
        RunnerName::Steam => "Steam",
    }
}

// ---------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

fn is_spawn_failure(text: &str) -> bool {
    text.starts_with("spawn ")
}

/// A random abort id of the TS golden and the one Rust took are the same thing under the delta.
fn id_class(id: &str) -> String {
    if id == TS_RANDOM_ID || id.starts_with("runner-") {
        "<random>".to_string()
    } else {
        id.to_string()
    }
}

/// The TS case options name a sanitizer by string. The two named ones are the product's; any other is a
/// function local to the TS test, which the Rust runner has no way to take (the `test-local-sanitizer` delta).
fn named_sanitizer(name: Option<&str>) -> Option<LogSanitizer> {
    match name {
        Some("gogAuth") => Some(LogSanitizer::GogAuth),
        Some("nileAuth") => Some(LogSanitizer::NileAuth),
        _ => None,
    }
}

/// Whether a call of the case carries a sanitizer that no named one reproduces.
fn test_local_sanitizer(case: &Case) -> bool {
    case.calls.iter().any(|c| {
        c.options.sanitizer.is_some() && named_sanitizer(c.options.sanitizer.as_deref()).is_none()
    })
}

/// Blanks the `raw` text of every raw entry (the writers' chunk text), keeping everything else.
fn blank_raw(frames: &mut [Value]) {
    for frame in frames {
        if let Some(raw) = frame.get_mut("raw") {
            *raw = Value::String(SANITIZED_TEXT.to_string());
        }
    }
}

fn replay_direct(case: &Case, direct: &Direct, rig: &Rig, expected: &Path) -> Result<(), String> {
    let command: Vec<String> = match &direct.command {
        Value::Array(items) => items
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect(),
        // The legendary command object: the adapter converts it to argv before the call.
        _ => direct.converts.clone(),
    };
    let mut own_env = rig.base_env();
    own_env.extend(case.process_env.clone());
    let line =
        get_runner_call_without_credentials(&command, &direct.env.0, &own_env, &direct.runner_path);
    let want = read_json(&expected.join("result.json"));
    let want_line = want["results"][0]["line"].as_str().unwrap_or_default();
    if rig.normalise_text(&line) != want_line {
        return Err(format!(
            "{}: redacted line {line:?}, want {want_line:?}",
            case.id
        ));
    }
    Ok(())
}

struct Outcome {
    results: Vec<Value>,
    streams: Vec<Option<Vec<String>>>,
}

/// What `replay` answers for a case this host cannot reproduce: a game that ends itself with a signal has no
/// Windows form (a Windows process has no SIGTERM to die of), so those cases are counted apart there.
const NOT_REPLAYABLE_HERE: &str = "not replayable on this host";

/// One step's chunks as the oracle takes them: `(is_stdout, text)` in the order read.
fn oracle_chunks(step: &Step) -> Vec<(bool, &str)> {
    step.chunks
        .iter()
        .map(|c| (c.stream == "stdout", c.text.as_str()))
        .collect()
}

/// Every step of a helper case as its `(recorded, trimmed-once)` window forms (`result-trimmed-once` alone: the
/// last 50 chunks per pipe, trimmed once).
fn trim_once_steps(case: &Case) -> Vec<(chunk_oracle::Forms, chunk_oracle::Forms)> {
    case.script
        .iter()
        .map(|step| {
            let chunks = oracle_chunks(step);
            (
                chunk_oracle::recorded_forms(&chunks),
                chunk_oracle::chunk_window_forms(&chunks),
            )
        })
        .collect()
}

/// Every step of a helper case as its `(recorded, byte-window)` forms (`result-window-bytes`: the whole printed
/// stream per pipe, trimmed once, the error handler's text the raw stdout then the raw stderr).
fn byte_window_steps(case: &Case) -> Vec<(chunk_oracle::Forms, chunk_oracle::Forms)> {
    case.script
        .iter()
        .map(|step| {
            let chunks = oracle_chunks(step);
            (
                chunk_oracle::recorded_forms(&chunks),
                chunk_oracle::new_forms(&chunks),
            )
        })
        .collect()
}

/// A test-local copy of the cap (512 KiB), not the production constant: the oracle takes the whole stream, so a
/// recorded stream at or over it needs the oracle to take the tail first.
const ORACLE_CAP: usize = 512 * 1024;

/// One step's printed text on one pipe: the chunk texts concatenated in order. Calls no `gamelib_launch` function.
fn printed_stream(step: &Step, pipe: &str) -> String {
    step.chunks
        .iter()
        .filter(|c| c.stream == pipe)
        .map(|c| c.text.as_str())
        .collect()
}

/// The case's streams must be under [`ORACLE_CAP`], or the whole-stream oracle is wrong for it.
fn check_under_the_oracle_cap(case: &Case) -> Result<(), String> {
    for (index, step) in case.script.iter().enumerate() {
        for pipe in ["stdout", "stderr"] {
            let len = printed_stream(step, pipe).len();
            if len >= ORACLE_CAP {
                return Err(format!(
                    "{}: step {index} prints {len} bytes on {pipe}, which reaches the {ORACLE_CAP}-byte cap;                      the oracle must take the tail of the stream (a character-boundary cut) once a case crosses it",
                    case.id
                ));
            }
        }
    }
    Ok(())
}

fn replay(case: &Case, rig: &Rig) -> Result<(), String> {
    check_under_the_oracle_cap(case)?;
    let expected = fixtures().join("golden/runner/expected").join(&case.id);
    if let Some(direct) = &case.direct {
        return replay_direct(case, direct, rig, &expected);
    }

    let runner = Arc::new(CaseRunner::new(&case.script));
    let sink = Arc::new(RecordingLogSink::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let instance_count = case.instances.unwrap_or(1);
    let platform = platform_of(&case.platform);
    let is_game = class_of(&case.call_site) == "game";
    if is_game
        && !cfg!(unix)
        && case
            .script
            .iter()
            .any(|s| s.signal.is_some() && !s.killed_by_us && !s.hold)
    {
        return Err(NOT_REPLAYABLE_HERE.to_string());
    }

    // PowerShell is found on the host PATH when the case says it is.
    let bin_dir = rig.root().join("path-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    for name in &case.on_path {
        std::fs::write(bin_dir.join(format!("{name}.exe")), b"").unwrap();
    }
    let mut host_env = rig.base_env();
    host_env.extend(case.process_env.clone());
    let host = RunnerHost {
        env: host_env,
        path: bin_dir.to_string_lossy().into_owned(),
    };

    let ctxs: Vec<LaunchCtx> = (0..instance_count)
        .map(|_| {
            let tables = Arc::new(RunnerTables::recording_into(events.clone()));
            rig.launch_ctx(platform, runner.clone())
                .with_game_spawner(Arc::new(CaseGameSpawner {
                    cases: runner.clone(),
                }))
                .with_log_sink(sink.clone())
                .with_runner_tables(tables.clone())
                .with_errors(Arc::new(RecordingErrors { tables }))
        })
        .collect();

    let holds = case
        .script
        .iter()
        .filter(|s| s.hold && !s.abort_while_held)
        .count();
    let mut seen_runner_writers: BTreeSet<&'static str> = BTreeSet::new();

    let mut built: Vec<(usize, RunnerCallArgs, Option<Arc<StreamRecorder>>)> = Vec::new();
    for call in &case.calls {
        let o = &call.options;
        let name = call.runner.name;
        let mut log_targets: Vec<LogHandOff> = (0..o.extra_writers)
            .map(|_| LogHandOff {
                target: FrameTarget {
                    kind: "game".into(),
                    app_name: Some("game-writer".into()),
                    runner: Some(name.as_str().into()),
                    log_type: Some("launch".into()),
                },
                disabled: false,
                rotate: true,
            })
            .collect();
        // The runner's own writer is cached per runner for the case: it rotates on its first use only.
        let first_use = seen_runner_writers.insert(name.as_str());
        log_targets.push(LogHandOff {
            target: FrameTarget {
                kind: "runner".into(),
                app_name: None,
                runner: Some(name.as_str().into()),
                log_type: None,
            },
            disabled: false,
            rotate: first_use,
        });
        let args = RunnerCallArgs {
            stream_id: String::new(),
            command_parts: call.command_parts.clone(),
            runner: RunnerProps {
                name,
                bin: rig.expand(&call.runner.bin),
                dir: call.runner.dir.as_deref().map(|d| rig.expand(d)),
                log_prefix: log_prefix_of(name).to_string(),
            },
            env: o.env.clone(),
            wrappers: Vec::new(),
            log_message_prefix: o.log_message_prefix.clone(),
            log_targets,
            log_sanitizer: named_sanitizer(o.sanitizer.as_deref()),
            abort_id: o.abort_id.clone(),
            track_key: o.track_key.clone(),
            cwd: o.cwd.as_deref().map(|c| rig.expand(c)),
            skip_error_handler: o.skip_error_handler,
            observe: o.observe,
            spawn_class: if is_game {
                SpawnClassArg::Game
            } else {
                SpawnClassArg::Helper
            },
            game_program: None,
        };
        let recorder = o.observe.then(|| Arc::new(StreamRecorder::default()));
        built.push((call.instance.unwrap_or(0), args, recorder));
    }

    let rt = runtime();
    let outcome: Outcome = rt.block_on(async {
        let mut results = Vec::new();
        if case.concurrent {
            let mut handles = Vec::new();
            for (instance, args, recorder) in &built {
                let ctx = ctxs[*instance].clone();
                let args = args.clone();
                let host = host.clone();
                let sink: Arc<dyn OutputSink> = match recorder {
                    Some(r) => r.clone(),
                    None => Arc::new(gamelib_launch::runner::stream::NullSink),
                };
                handles.push(tokio::spawn(async move {
                    call_runner(&ctx, args, &host, sink).await
                }));
            }
            // Release the held runs once every one that is going to hold has.
            for _ in 0..1000 {
                if runner.held.load(Ordering::SeqCst) >= holds {
                    break;
                }
                tokio::task::yield_now().await;
            }
            let _ = runner.release.send(true);
            for handle in handles {
                results.push(serde_json::to_value(handle.await.expect("task")).unwrap());
            }
        } else {
            for (instance, args, recorder) in &built {
                let sink: Arc<dyn OutputSink> = match recorder {
                    Some(r) => r.clone(),
                    None => Arc::new(gamelib_launch::runner::stream::NullSink),
                };
                let ctx = &ctxs[*instance];
                let call = call_runner(ctx, args.clone(), &host, sink);
                let stop = case
                    .script
                    .get(results.len())
                    .filter(|s| is_game && needs_stop(s));
                let result = match stop {
                    Some(step) => tokio::join!(call, stop_the_game(ctx, step)).0,
                    None => call.await,
                };
                results.push(serde_json::to_value(result).unwrap());
                if holds > 0 {
                    let _ = runner.release.send(true);
                }
            }
        }
        Outcome {
            results,
            streams: built
                .iter()
                .map(|(_, _, r)| r.as_ref().map(|r| lock(&r.chunks).clone()))
                .collect(),
        }
    });
    drop(rt);

    if runner.unused() > 0 {
        return Err(format!("{}: a scripted spawn never happened", case.id));
    }
    let id = &case.id;
    // `windows-path-separator`: the joined runner path of a win32 case, slash-joined as the golden has it.
    let joins: Vec<(String, String)> = if platform == Platform::Windows {
        built
            .iter()
            .filter_map(|(_, args, _)| {
                let dir = args.runner.dir.as_deref().filter(|d| !d.is_empty())?;
                Some((
                    join_path(true, dir, &args.runner.bin),
                    join_path(false, dir, &args.runner.bin),
                ))
            })
            .collect()
    } else {
        Vec::new()
    };
    let fold_text = |text: &str| {
        let mut out = text.to_string();
        for (windows, posix) in &joins {
            out = out.replace(windows, posix);
        }
        rig.normalise_text(&out)
    };
    fn walk(value: &Value, f: &dyn Fn(&str) -> String) -> Value {
        match value {
            Value::String(s) => Value::String(f(s)),
            Value::Array(items) => Value::Array(items.iter().map(|v| walk(v, f)).collect()),
            Value::Object(map) => {
                Value::Object(map.iter().map(|(k, v)| (k.clone(), walk(v, f))).collect())
            }
            other => other.clone(),
        }
    }
    let norm = |v: &Value| walk(v, &fold_text);
    // `game-merged-streams`: the error handler is given the window's text, which for a game is one stream
    // read from one file, so it holds the whitespace the TS helper's per-chunk trim (what the golden recorded)
    // took off between chunks; a game's text is compared without whitespace.
    let merged = |text: &str| {
        if is_game {
            text.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        } else {
            text.to_string()
        }
    };

    // result.json
    let want_result = verbatim_results(read_json(&expected.join("result.json")));
    let want_results = want_result["results"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if want_results.len() != outcome.results.len() {
        return Err(format!(
            "{id}: {} results, want {}",
            outcome.results.len(),
            want_results.len()
        ));
    }
    let spawn_errors: Vec<bool> = want_results
        .iter()
        .map(|w| w["error"].as_str().is_some_and(is_spawn_failure))
        .collect();
    for (index, (got, want)) in outcome.results.iter().zip(&want_results).enumerate() {
        let got = norm(got);
        if spawn_errors[index] {
            // `spawn-error-text`: the OS error Rust reports is not Node's `spawn <bin> ENOENT`.
            let error = got["error"].as_str().unwrap_or_default();
            let ok = is_spawn_failure(error)
                && got["stderr"] == got["error"]
                && got["stdout"] == want["stdout"]
                && got["fullCommand"] == want["fullCommand"];
            if !ok {
                return Err(format!(
                    "{id}: result {index} is {got}, want a spawn failure like {want}"
                ));
            }
        } else {
            let mut want = want.clone();
            let ended_on_its_own = want.get("error").is_none() && want.get("abort").is_none();
            // `game-merged-streams`: a game's output is one capture file, so a run that ended on its own
            // answers everything it printed as stdout (trimmed once, as every result is) and no stderr.
            if is_game && ended_on_its_own {
                let printed: String = case
                    .script
                    .get(index)
                    .map(|step| step.chunks.iter().map(|c| c.text.as_str()).collect())
                    .unwrap_or_default();
                want["stdout"] = Value::String(fold_text(chunk_oracle::js_trim(&printed)));
                want["stderr"] = Value::String(String::new());
            } else if ended_on_its_own {
                // `result-trimmed-once`, `result-window-bytes`: the recorded text is the TS's per-chunk-trimmed
                // last 50 chunks; Rust answers the whole stream trimmed once.
                for (key, kind) in [
                    ("stdout", chunk_oracle::Kind::Stdout),
                    ("stderr", chunk_oracle::Kind::Stderr),
                ] {
                    let recorded = want[key].as_str().unwrap_or_default().to_string();
                    let now = chunk_oracle::rewrite(&byte_window_steps(case), kind, &recorded)
                        .map_err(|why| format!("{id}: {why}"))?;
                    want[key] = Value::String(now);
                }
            }
            if got != want {
                return Err(format!("{id}: result {index} is {got}, want {want}"));
            }
        }
    }
    if let Some(identical) = want_result.get("identical").and_then(Value::as_array) {
        let groups: BTreeSet<u64> = identical.iter().filter_map(Value::as_u64).collect();
        let spawned = lock(&runner.specs).len();
        if groups.len() != spawned {
            return Err(format!(
                "{id}: calls make {} distinct results, but {spawned} children ran",
                groups.len()
            ));
        }
        for (index, group) in identical.iter().enumerate() {
            let first = group.as_u64().unwrap_or(0) as usize;
            if outcome.results[index] != outcome.results[first] {
                return Err(format!(
                    "{id}: call {index} should share call {first}'s result"
                ));
            }
        }
    }

    // spawns.json
    let want_spawns = verbatim_spawns(read_json(&expected.join("spawns.json")));
    let want_spawns = want_spawns.as_array().cloned().unwrap_or_default();
    let specs = lock(&runner.specs).clone();
    if specs.len() != want_spawns.len() {
        return Err(format!(
            "{id}: {} spawns, want {}",
            specs.len(),
            want_spawns.len()
        ));
    }
    let class = class_of(&case.call_site);
    // The class is observed, not assumed: a game case's spawns came through the game spawner and a helper
    // case's through the spec runner.
    let through_game = runner.via_game.load(Ordering::SeqCst);
    if through_game != if is_game { specs.len() } else { 0 } {
        return Err(format!(
            "{id}: {through_game} of {} spawns went through the game spawner, class {class}",
            specs.len()
        ));
    }
    if class != "helper" && class != "game" {
        return Err(format!(
            "{id}: call site {} has class {class}",
            case.call_site
        ));
    }
    let recorded_events = lock(&events).clone();
    let tracks: Vec<(String, String)> = recorded_events
        .iter()
        .filter_map(|e| match e {
            RunnerEvent::Track { runner, key } => Some((runner.clone(), id_class(key))),
            _ => None,
        })
        .collect();
    let absolute_programs = absolute_runner_programs(case);
    for (index, (spec, want)) in specs.iter().zip(&want_spawns).enumerate() {
        let env: BTreeMap<String, String> = spec.env.iter().cloned().collect();
        let got = json!({
            "program": spec.program,
            "argv": spec.argv,
            "env": env,
            "cwd": spec.cwd.as_ref().map(|c| c.to_string_lossy().into_owned()),
            "replaceEnv": spec.replace_env,
            "timeout": spec.timeout.is_none(),
            "windowsHide": spec.hide_window,
            "hasSignal": spec.cancel.is_some(),
            "label": spec.label,
            "class": if is_game { "game" } else { "helper" },
        });
        let got = norm(&got);
        let want_track = &want["track"];
        // `windows-no-powershell-spawns-the-absolute-runner-path`: the recorded bare name becomes the path.
        let want_program = match absolute_programs.get(index) {
            Some(Some(path)) => json!(path),
            _ => want["program"].clone(),
        };
        // `powershell-helper-passes-the-exit-code`: the TS form ended with 0 whatever the helper's exit code was, and
        // waited for every program the helper started.
        let want_argv = if want["program"] == json!("powershell") && !is_game {
            passing_the_exit_code(&want["argv"])
        } else {
            want["argv"].clone()
        };
        let wanted = json!({
            "program": want_program,
            "argv": want_argv,
            "env": want["env"],
            "cwd": want["cwd"],
            "replaceEnv": want["replaceEnv"],
            "timeout": want["timeout"]["none"] == json!(true),
            // `helper-runs-hide-the-console`: the TS never asked for it, so each store CLI run opened a console.
            // `game-runs-hide-the-console`: the same for a game run, on Windows.
            "windowsHide": !is_game || platform == Platform::Windows,
            "hasSignal": want["hasSignal"],
            "label": "runner-call",
            "class": want["class"],
        });
        if got != wanted {
            return Err(format!("{id}: spawn {index} is {got}, want {wanted}"));
        }
        if want["timeoutMs"] != Value::Null {
            return Err(format!(
                "{id}: spawn {index} has a finite timeout in the golden"
            ));
        }
        let want_pair = (
            want_track["runner"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            id_class(want_track["key"].as_str().unwrap_or_default()),
        );
        if tracks.get(index) != Some(&want_pair) {
            return Err(format!(
                "{id}: spawn {index} tracked as {:?}, want {want_pair:?}",
                tracks.get(index)
            ));
        }
    }

    // calls.json: the abort registry and the error handler, in order
    let want_calls = read_json(&expected.join("calls.json"));
    let want_seq: Vec<Value> = want_calls
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["seam"] != "searchForExecutableOnPath" && c["seam"] != "commandToArgsArray")
        .map(|c| -> Result<Value, String> {
            Ok(match c["seam"].as_str() {
                Some("abort.create") => {
                    json!(["create", id_class(c["id"].as_str().unwrap_or_default())])
                }
                Some("abort.remove") => json!([
                    "remove",
                    id_class(c["id"].as_str().unwrap_or_default()),
                    c["aborted"]
                ]),
                _ => {
                    let error = c["error"].as_str().unwrap_or_default();
                    json!([
                        "error",
                        if is_spawn_failure(error) {
                            "<spawn failure>".to_string()
                        } else if is_game {
                            merged(error)
                        } else {
                            // `result-trimmed-once`, `result-window-bytes`: the handler is given the raw text.
                            chunk_oracle::rewrite(
                                &byte_window_steps(case),
                                chunk_oracle::Kind::Error,
                                error,
                            )
                            .map_err(|why| format!("{id}: {why}"))?
                        },
                        c["appName"],
                        c["runner"]
                    ])
                }
            })
        })
        .collect::<Result<_, _>>()?;
    let got_seq: Vec<Value> = recorded_events
        .iter()
        .filter_map(|e| match e {
            RunnerEvent::AbortCreate(i) => Some(json!(["create", id_class(i)])),
            RunnerEvent::AbortRemove { id, aborted } => {
                Some(json!(["remove", id_class(id), aborted]))
            }
            RunnerEvent::ErrorHandler {
                error,
                app_name,
                runner,
            } => Some(json!([
                "error",
                if is_spawn_failure(error) {
                    "<spawn failure>".to_string()
                } else {
                    merged(error)
                },
                app_name,
                runner
            ])),
            RunnerEvent::Track { .. } => None,
        })
        .map(|v| norm(&v))
        .collect();
    // Calls made together settle in an order that is an artefact of the TS microtask queue (an error
    // handler call of each, then each remove), so for those cases the creates are compared in order and
    // the errors and removes as sets; one call after another is compared exactly.
    let kind_of = |v: &Value| v[0].as_str().unwrap_or_default().to_string();
    let same_calls = if case.concurrent {
        let by = |seq: &[Value], kind: &str, sort: bool| {
            let mut list: Vec<String> = seq
                .iter()
                .filter(|v| kind_of(v) == kind)
                .map(Value::to_string)
                .collect();
            if sort {
                list.sort();
            }
            list
        };
        by(&got_seq, "create", false) == by(&want_seq, "create", false)
            && by(&got_seq, "error", true) == by(&want_seq, "error", true)
            && by(&got_seq, "remove", true) == by(&want_seq, "remove", true)
    } else {
        got_seq == want_seq
    };
    if !same_calls {
        return Err(format!(
            "{id}: abort and error calls are {got_seq:?}, want {want_seq:?}"
        ));
    }

    // stream.json
    let want_streams = read_json(&expected.join("stream.json"));
    let want_streams = want_streams.as_array().cloned().unwrap_or_default();
    let got_streams: Vec<Value> = outcome
        .streams
        .iter()
        .map(|s| match s {
            Some(chunks) => json!(chunks),
            None => Value::Null,
        })
        .collect();
    // `game-merged-streams` and `chunk-boundaries`: a game's stream is read from the capture file in reads of
    // its own, so the chunks of a game case are compared as the one text they make.
    let one_text = |streams: Vec<Value>| -> Vec<Value> {
        if !is_game {
            return streams;
        }
        streams
            .into_iter()
            .map(|s| match s.as_array() {
                Some(chunks) if !chunks.is_empty() => {
                    json!([chunks.iter().filter_map(Value::as_str).collect::<String>()])
                }
                _ => s,
            })
            .collect()
    };
    let got_streams = one_text(got_streams);
    let want_streams = one_text(want_streams);
    if norm(&Value::Array(got_streams.clone())) != Value::Array(want_streams.clone()) {
        return Err(format!(
            "{id}: stream is {got_streams:?}, want {want_streams:?}"
        ));
    }

    // logFrames.json
    let want_frames = verbatim_frames(read_json(&expected.join("logFrames.json")));
    let want_frames = want_frames.as_array().cloned().unwrap_or_default();
    let got_frames = lock(&sink.frames).clone();
    let mut got_frames: Vec<Value> = got_frames.iter().map(norm).collect();
    let mut want_frames = want_frames;
    if is_game {
        // `game-merged-streams`: what a game's runner writer is given is whatever a read of the capture file
        // returned, so consecutive raw entries to one writer are compared as the one text they make.
        let join_raw = |frames: Vec<Value>| -> Vec<Value> {
            let mut out: Vec<Value> = Vec::new();
            for frame in frames {
                if let (Some(last), Some(raw)) = (out.last_mut(), frame.get("raw")) {
                    if last.get("raw").is_some()
                        && last["target"] == frame["target"]
                        && last["rotate"] == frame["rotate"]
                    {
                        let joined = format!(
                            "{}{}",
                            last["raw"].as_str().unwrap_or_default(),
                            raw.as_str().unwrap_or_default()
                        );
                        last["raw"] = Value::String(joined);
                        continue;
                    }
                }
                out.push(frame);
            }
            out
        };
        got_frames = join_raw(got_frames);
        want_frames = join_raw(want_frames);
    }
    if test_local_sanitizer(case) {
        // `test-local-sanitizer`: the golden holds the text the TS test's own function made of each chunk, and
        // Rust (which has no such function) wrote the chunk as it came; only that text is not compared.
        for frame in &want_frames {
            if let Some(raw) = frame.get("raw").and_then(Value::as_str) {
                if raw.contains("SECRET") {
                    return Err(format!("{id}: the golden writer text still holds SECRET"));
                }
            }
        }
        blank_raw(&mut got_frames);
        blank_raw(&mut want_frames);
    }
    if got_frames != want_frames {
        return Err(format!(
            "{id}: log frames are {got_frames:?}, want {want_frames:?}"
        ));
    }

    // events.json: the general log, one line per `{ level, prefix, parts }`
    let want_events = verbatim_events(read_json(&expected.join("events.json")));
    let want_events = want_events.as_array().cloned().unwrap_or_default();
    let got_general = lock(&sink.general).clone();
    if got_general.len() != want_events.len() {
        return Err(format!(
            "{id}: {} general log lines, want {}",
            got_general.len(),
            want_events.len()
        ));
    }
    for (index, ((level, prefix, msg), want)) in got_general.iter().zip(&want_events).enumerate() {
        let msg = fold_text(msg);
        if log_oracle::carries_a_path(&msg) {
            return Err(format!(
                "{id}: general line {index} carries a path or a rig placeholder: {msg:?}"
            ));
        }
        let parts = want["parts"].as_array().cloned().unwrap_or_default();
        let level_text = want["level"].as_str().unwrap_or_default();
        let parts = if is_game {
            // `general-log-launch-form`: a game-class line is the launch form, derived from the case input.
            launch_want_parts(level_text, &parts, launch_shape(case)?)
        } else {
            reduced_want_parts(level_text, &parts)
        };
        let level_ok = level.as_str().to_lowercase() == want["level"].as_str().unwrap_or_default();
        let prefix_ok = prefix.as_str() == want["prefix"].as_str().unwrap_or_default();
        let text_ok = if want["level"] == "error" {
            // The last part is the Error object the TS stringified; Rust writes its message instead.
            let head = parts[..3]
                .iter()
                .map(|p| p.as_str().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" ");
            msg.starts_with(&format!("{head} "))
        } else {
            msg == parts
                .iter()
                .map(|p| p.as_str().unwrap_or_default())
                .collect::<Vec<_>>()
                .join(" ")
        };
        if !(level_ok && prefix_ok && text_ok) {
            return Err(format!(
                "{id}: general line {index} is {level:?} {prefix:?} {msg:?}, want {want}"
            ));
        }
    }
    Ok(())
}

/// The `windows-no-powershell-spawns-the-absolute-runner-path` delta on the WANT side (D-47): a Windows call with
/// no PowerShell on the host PATH and a runner folder spawns the runner by the joined path (slash-joined here, as
/// the cases were recorded on POSIX), where the TS spawned the bare name from the folder. One entry per call;
/// `None` where the call keeps the recorded program (PowerShell found, not Windows, or no folder: the name the
/// caller gave is the whole path).
fn absolute_runner_programs(case: &Case) -> Vec<Option<String>> {
    let no_powershell = platform_of(&case.platform) == Platform::Windows
        && !case.on_path.iter().any(|name| name == "powershell");
    case.calls
        .iter()
        .map(|call| {
            let dir = call.runner.dir.as_deref().filter(|d| !d.is_empty())?;
            no_powershell.then(|| join_path(false, dir, &call.runner.bin))
        })
        .collect()
}

/// The `powershell-verbatim-literals` delta on the WANT side (quick 261129-21p): the recorded wrapped words
/// rewritten to the verbatim form by `tests/ps_oracle/mod.rs`. One function per recorded file, each touching only
/// the strings that hold the shape.
fn rewrite_strings(value: &mut Value, in_line: bool) {
    match value {
        Value::String(text) => *text = ps_oracle::verbatim_recorded(text, in_line),
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| rewrite_strings(item, in_line)),
        _ => {}
    }
}

/// The `powershell-helper-passes-the-exit-code` delta on the WANT side (quick 261229): the argv of a helper's PowerShell
/// form, restated here from the recorded words. No recorded helper is a `legendary uninstall`, which keeps `-Wait`.
fn passing_the_exit_code(argv: &Value) -> Value {
    let words = argv.as_array().expect("a recorded argv");
    assert_eq!(words[..2], [json!("-NoProfile"), json!("Start-Process")]);
    let mut out = vec!["-NoProfile", "$p", "=", "Start-Process"];
    out.extend(
        words[2..]
            .iter()
            .map(|word| word.as_str().expect("a recorded word"))
            .filter(|word| *word != "-Wait"),
    );
    out.extend(["-PassThru", "-ErrorAction", "Stop"]);
    let wait = "; if ($p) { $null = $p.Handle ; $p.WaitForExit() } ; if ($null -eq $p.ExitCode) { exit 1 } ; exit $p.ExitCode";
    out.extend(wait.split(' '));
    json!(out)
}

/// `spawns.json`: each spawn's argv elements.
fn verbatim_spawns(mut spawns: Value) -> Value {
    for spawn in spawns.as_array_mut().into_iter().flatten() {
        rewrite_strings(&mut spawn["argv"], false);
    }
    spawns
}

/// `result.json`: each result's `fullCommand`.
fn verbatim_results(mut result: Value) -> Value {
    for item in result["results"].as_array_mut().into_iter().flatten() {
        rewrite_strings(&mut item["fullCommand"], true);
    }
    result
}

/// `logFrames.json`: the message of each line frame (the writers' header).
fn verbatim_frames(mut frames: Value) -> Value {
    for frame in frames.as_array_mut().into_iter().flatten() {
        if let Some(line) = frame.get_mut("line") {
            rewrite_strings(&mut line["message"], true);
        }
    }
    frames
}

/// `events.json`: each string part of each general line (the objects, the stringified Error, stay).
fn verbatim_events(mut events: Value) -> Value {
    for event in events.as_array_mut().into_iter().flatten() {
        rewrite_strings(&mut event["parts"], true);
    }
    events
}

/// The recorded parts of one general line with its command rewritten by `reduce`. A line that holds no command is
/// returned as recorded.
fn map_command_parts(level: &str, parts: &[Value], reduce: impl Fn(&str) -> String) -> Vec<Value> {
    let text = |index: usize| parts.get(index).and_then(Value::as_str);
    let mut out = parts.to_vec();
    if text(0) == Some("Abort command") && parts.len() == 2 {
        if let Some(cmd) = text(1).and_then(|t| t.strip_prefix('"')?.strip_suffix('"')) {
            out[1] = Value::String(format!("\"{}\"", reduce(cmd)));
        }
    } else if level == "error" {
        if parts.len() >= 3 {
            if let Some(cmd) = text(2).and_then(|t| t.strip_prefix('"')?.strip_suffix("\":")) {
                out[2] = Value::String(format!("\"{}\":", reduce(cmd)));
            }
        }
    } else if parts.len() == 2 {
        if let Some(cmd) = text(1) {
            out[1] = Value::String(reduce(cmd));
        }
    }
    out
}

/// The recorded parts of one general line under the `general-log-paths-and-env-reduced` delta: the command
/// the TS logged, reduced by the test-side oracle. A line that holds no command is returned as recorded.
fn reduced_want_parts(level: &str, parts: &[Value]) -> Vec<Value> {
    map_command_parts(level, parts, log_oracle::reduce_recorded_command)
}

/// What a game-class case's launch form is built from: the runner's bin and the non-empty caller parts, both read
/// from the case input (never from the recorded line, which holds the argument line the form drops).
#[derive(Clone, Copy)]
struct LaunchShape<'a> {
    runner_bin: &'a str,
    part_count: usize,
}

/// The launch shape of a game-class case. Every call of the case must agree, or the case cannot be compared
/// line by line and says so.
fn launch_shape(case: &Case) -> Result<LaunchShape<'_>, String> {
    fn shape_of(call: &CaseCall) -> LaunchShape<'_> {
        LaunchShape {
            runner_bin: call.runner.bin.as_str(),
            part_count: call.command_parts.iter().filter(|p| !p.is_empty()).count(),
        }
    }
    let first = case
        .calls
        .first()
        .map(shape_of)
        .ok_or_else(|| format!("{}: a game case with no call", case.id))?;
    for call in &case.calls {
        let other = shape_of(call);
        if other.runner_bin != first.runner_bin || other.part_count != first.part_count {
            return Err(format!(
                "{}: the calls of a game case differ in runner or part count",
                case.id
            ));
        }
    }
    Ok(first)
}

/// The recorded parts of one general line under the `general-log-launch-form` delta (quick 261129-21r): the
/// command is the launch form, with the env names taken from the recorded line's leading `NAME=value` words.
fn launch_want_parts(level: &str, parts: &[Value], shape: LaunchShape<'_>) -> Vec<Value> {
    map_command_parts(level, parts, |cmd| {
        log_oracle::launch_form(
            shape.runner_bin,
            shape.part_count,
            &log_oracle::recorded_env_names(cmd),
        )
    })
}

/// The number of recorded runner lines the delta changes (pinned: a different count means the oracle's rules or
/// the recordings moved).
const REDUCED_RUNNER_LINES: usize = 54;

#[test]
fn the_general_log_delta_reduces_the_recorded_runner_lines() {
    let mut changed = 0usize;
    let mut cases = 0usize;
    for entry in std::fs::read_dir(fixtures().join("golden/runner/expected")).expect("expected dir")
    {
        let path = entry.expect("entry").path().join("events.json");
        if !path.is_file() {
            continue;
        }
        let events = read_json(&path);
        let mut in_case = 0usize;
        for event in events.as_array().cloned().unwrap_or_default() {
            let parts = event["parts"].as_array().cloned().unwrap_or_default();
            let level = event["level"].as_str().unwrap_or_default();
            if reduced_want_parts(level, &parts) != parts {
                in_case += 1;
            }
        }
        changed += in_case;
        cases += usize::from(in_case > 0);
    }
    assert_eq!(
        changed, REDUCED_RUNNER_LINES,
        "recorded runner lines changed ({cases} cases)"
    );
    assert_eq!(cases, 32, "cases holding a changed line");
    assert_eq!(
        log_oracle::reduce_recorded_command(
            "LANG=en_NZ.UTF-8 <TOOLS>/legendary/legendary launch app-legendary"
        ),
        "legendary launch app-legendary (env: LANG)"
    );
    assert_eq!(
        log_oracle::reduce_recorded_command("gog download app-gog --path /games"),
        "gog download app-gog --path /games"
    );
}

/// The number of recorded command-bearing general lines in game-class cases that the `general-log-launch-form`
/// delta rewrites: 40 lines in the 24 `runner.call.launch` cases, every one of which logs a command (the
/// `<prefix>:` line, `Abort command` and `Error running command`). A different count means the form's rules or the
/// recordings moved.
const LAUNCH_FORM_RUNNER_LINES: usize = 40;

#[test]
fn the_launch_form_delta_rewrites_the_recorded_game_lines() {
    let mut changed = 0usize;
    let mut cases = 0usize;
    for case in load_cases() {
        if case.direct.is_some() || class_of(&case.call_site) != "game" {
            continue;
        }
        let shape = launch_shape(&case).expect("a game case has one launch shape");
        let path = fixtures()
            .join("golden/runner/expected")
            .join(&case.id)
            .join("events.json");
        let events = read_json(&path);
        let mut in_case = 0usize;
        for event in events.as_array().cloned().unwrap_or_default() {
            let parts = event["parts"].as_array().cloned().unwrap_or_default();
            let level = event["level"].as_str().unwrap_or_default();
            if launch_want_parts(level, &parts, shape) != parts {
                in_case += 1;
            }
        }
        changed += in_case;
        cases += usize::from(in_case > 0);
    }
    assert_eq!(
        changed, LAUNCH_FORM_RUNNER_LINES,
        "recorded game-class runner lines changed ({cases} cases)"
    );
    assert_eq!(cases, 24, "game-class cases holding a changed line");
}

#[test]
fn golden_runner_replays_every_case() {
    let cases = load_cases();
    // A call site with no class fails by name, before anything runs.
    for case in &cases {
        class_of(&case.call_site);
    }
    let mut compared = 0usize;
    let mut test_local = 0usize;
    let mut not_replayable = 0usize;
    let mut failures = Vec::new();
    for case in &cases {
        if test_local_sanitizer(case) {
            test_local += 1;
        }
        let rig = Rig::new();
        match replay(case, &rig) {
            Ok(()) => compared += 1,
            Err(why) if why == NOT_REPLAYABLE_HERE => not_replayable += 1,
            Err(why) => failures.push(why),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the TS golden:\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    // A delta no case uses is itself an error.
    assert!(
        test_local >= 1,
        "no case carries a test-local sanitizer, so the test-local-sanitizer delta is unused"
    );
    // Every case is compared; a host that cannot reproduce a signalled game says so by name and still has to
    // account for the whole list (on unix `not_replayable` is always 0).
    assert_eq!(
        compared + not_replayable,
        cases.len(),
        "every case is compared or named as not replayable here"
    );
    if cfg!(unix) {
        assert_eq!(not_replayable, 0);
    }
    check_floor("golden/runner", compared + not_replayable, RUNNER_FLOOR).unwrap();
    println!("compared {compared} (not replayable here: {not_replayable}) floor {RUNNER_FLOOR}");
}

#[test]
fn an_empty_or_shrunken_case_list_fails_the_floor() {
    assert!(check_floor("x", 0, RUNNER_FLOOR).is_err());
    assert!(check_floor("x", RUNNER_FLOOR - 1, RUNNER_FLOOR).is_err());
    assert!(check_floor("x", RUNNER_FLOOR, RUNNER_FLOOR).is_ok());
}

#[test]
fn the_manifest_count_is_at_least_the_floor() {
    let manifest = read_json(&fixtures().join("golden/runner/MANIFEST.json"));
    assert!(manifest["count"].as_u64().unwrap_or(0) as usize >= RUNNER_FLOOR);
}

#[test]
fn deltas_json_names_each_delta_with_a_reason() {
    let deltas = read_json(&fixtures().join("golden/runner/deltas.json"));
    for name in [
        "random-abort-id",
        "chunk-boundaries",
        "spawn-error-text",
        "windows-path-separator",
        "test-local-sanitizer",
        "game-merged-streams",
        "general-log-paths-and-env-reduced",
        "powershell-verbatim-literals",
        "powershell-windows-quoted-arguments",
        "powershell-helper-passes-the-exit-code",
        "general-log-launch-form",
        "result-trimmed-once",
        "result-window-bytes",
        "app-name-from-filtered-parts",
        "nile-app-name-ends-at-the-separator",
        "windows-no-powershell-spawns-the-absolute-runner-path",
        "helper-runs-hide-the-console",
        "game-runs-hide-the-console",
    ] {
        let reason = deltas[name].as_str().unwrap_or_default();
        assert!(reason.len() > 20, "delta {name} has no reason");
    }
}

/// The cases the `windows-no-powershell-spawns-the-absolute-runner-path` delta rewrites (pinned: a different
/// count means the recordings or the rule moved).
const ABSOLUTE_PROGRAM_CASES: usize = 4;

#[test]
fn the_absolute_runner_path_delta_moves_the_recorded_programs() {
    let mut cases = 0usize;
    for case in load_cases() {
        let programs = absolute_runner_programs(&case);
        let rewritten: Vec<&String> = programs.iter().flatten().collect();
        if rewritten.is_empty() {
            continue;
        }
        cases += 1;
        let spawns =
            read_json(&fixtures().join(format!("golden/runner/expected/{}/spawns.json", case.id)));
        let spawns = spawns.as_array().cloned().unwrap_or_default();
        for (index, path) in programs.iter().enumerate() {
            let Some(path) = path else { continue };
            let recorded = spawns[index]["program"].as_str().unwrap_or_default();
            // The TS spawned the bare name; the Rust runner spawns a path that ends in it and holds a folder.
            assert!(
                path.contains('/')
                    && path.ends_with(recorded.rsplit('/').next().unwrap_or(recorded)),
                "{}: {path} is not the absolute form of {recorded}",
                case.id
            );
            assert_ne!(path, recorded, "{}: the delta rewrote nothing", case.id);
        }
    }
    assert_eq!(cases, ABSOLUTE_PROGRAM_CASES);
}

#[test]
fn run_abort_on_an_unknown_id_answers_false() {
    let rig = Rig::new();
    let ctx = rig.launch_ctx(Platform::Linux, Arc::new(CaseRunner::new(&[])));
    assert!(!run_abort(&ctx, "nothing-here"));
}

/// The recorded strings the `powershell-verbatim-literals` delta rewrites (pinned: a different count means the
/// oracle's rules or the recordings moved; editing a recorded file to the new shape lowers it).
const VERBATIM_RUNNER_STRINGS: usize = 55;

/// The strings that differ between two values of one shape.
fn changed_strings(before: &Value, after: &Value) -> usize {
    match (before, after) {
        (Value::String(a), Value::String(b)) => usize::from(a != b),
        (Value::Array(a), Value::Array(b)) => {
            a.iter().zip(b).map(|(x, y)| changed_strings(x, y)).sum()
        }
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .map(|(key, x)| b.get(key).map_or(0, |y| changed_strings(x, y)))
            .sum(),
        _ => 0,
    }
}

/// Every string anywhere in a value.
fn all_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| all_strings(item, out)),
        Value::Object(map) => map.values().for_each(|item| all_strings(item, out)),
        _ => {}
    }
}

#[test]
fn the_powershell_delta_rewrites_the_recorded_wrapper() {
    type Rewrite = fn(Value) -> Value;
    let files: [(&str, Rewrite); 4] = [
        ("spawns.json", verbatim_spawns),
        ("result.json", verbatim_results),
        ("logFrames.json", verbatim_frames),
        ("events.json", verbatim_events),
    ];
    let mut changed = 0usize;
    let mut cases = 0usize;
    for entry in std::fs::read_dir(fixtures().join("golden/runner/expected")).expect("expected dir")
    {
        let dir = entry.expect("entry").path();
        let mut in_case = 0usize;
        for (name, rewrite) in files {
            let path = dir.join(name);
            if !path.is_file() {
                continue;
            }
            let recorded = read_json(&path);
            let rewritten = rewrite(recorded.clone());
            in_case += changed_strings(&recorded, &rewritten);
            let mut strings = Vec::new();
            all_strings(&rewritten, &mut strings);
            // The rewritten spawn argv and `fullCommand`/header/general strings hold no recorded wrapper.
            for text in strings {
                assert!(
                    !text.contains("\"`\""),
                    "{path:?} still holds the recorded wrapper: {text}"
                );
            }
        }
        changed += in_case;
        cases += usize::from(in_case > 0);
    }
    assert_eq!(
        changed, VERBATIM_RUNNER_STRINGS,
        "recorded runner strings changed ({cases} cases)"
    );
    assert_eq!(cases, 9, "cases holding a rewritten string");
}

/// The recorded PowerShell words in the runner goldens (pinned: a different count means the recordings moved).
/// The oracle in `tests/ps_oracle/mod.rs` keeps a recorded value byte for byte, which is right only while no
/// recorded word holds a backslash or a double quote; a recording that does needs the oracle to learn the Windows
/// quoting rule (the delta `powershell-windows-quoted-arguments`) first.
const RECORDED_POWERSHELL_WORDS: usize = 236;

#[test]
fn no_recorded_powershell_word_holds_a_backslash_or_a_double_quote() {
    let mut words = 0usize;
    for entry in std::fs::read_dir(fixtures().join("golden/runner/expected")).expect("expected dir")
    {
        let dir = entry.expect("entry").path();
        for name in [
            "spawns.json",
            "result.json",
            "logFrames.json",
            "events.json",
        ] {
            let path = dir.join(name);
            if !path.is_file() {
                continue;
            }
            let mut strings = Vec::new();
            all_strings(&read_json(&path), &mut strings);
            for text in strings {
                for value in ps_oracle::recorded_inner_values(&text) {
                    assert!(
                        !value.contains('\\') && !value.contains('"'),
                        "{path:?} holds a recorded PowerShell word with a backslash or a double quote: {value}"
                    );
                    words += 1;
                }
            }
        }
    }
    assert_eq!(
        words, RECORDED_POWERSHELL_WORDS,
        "recorded PowerShell words"
    );
}

/// The recorded result strings (a stdout or a stderr) and error-handler texts the `result-trimmed-once` delta
/// moves in the helper cases (pinned: a different count means the oracle's rules or the recordings moved).
/// Measured when the delta landed: 5 result strings in 4 cases and 11 error-handler texts in 10 cases.
const TRIM_ONCE_RESULT_STRINGS: usize = 5;
const TRIM_ONCE_ERROR_TEXTS: usize = 11;

#[test]
fn the_trim_once_delta_moves_the_recorded_results() {
    let (mut results, mut result_cases) = (0usize, 0usize);
    let (mut errors, mut error_cases) = (0usize, 0usize);
    let mut nile = None;
    for case in load_cases() {
        if case.direct.is_some() || class_of(&case.call_site) == "game" {
            continue;
        }
        let steps = trim_once_steps(&case);
        let dir = fixtures().join("golden/runner/expected").join(&case.id);

        let mut in_results = 0usize;
        let recorded = read_json(&dir.join("result.json"));
        for item in recorded["results"].as_array().cloned().unwrap_or_default() {
            if item.get("error").is_some() || item.get("abort").is_some() {
                continue;
            }
            for (key, kind) in [
                ("stdout", chunk_oracle::Kind::Stdout),
                ("stderr", chunk_oracle::Kind::Stderr),
            ] {
                let was = item[key].as_str().unwrap_or_default();
                let now = chunk_oracle::rewrite(&steps, kind, was).expect("one new form");
                in_results += usize::from(now != was);
                if case.id == "runner-transcript-nile-json-split" && key == "stdout" {
                    nile = Some(now);
                }
            }
        }
        results += in_results;
        result_cases += usize::from(in_results > 0);

        let mut in_errors = 0usize;
        let calls = read_json(&dir.join("calls.json"));
        for call in calls.as_array().cloned().unwrap_or_default() {
            if call["seam"] != "errorHandler" {
                continue;
            }
            let was = call["error"].as_str().unwrap_or_default();
            if is_spawn_failure(was) {
                continue;
            }
            let now = chunk_oracle::rewrite(&steps, chunk_oracle::Kind::Error, was)
                .expect("one new form");
            in_errors += usize::from(now != was);
        }
        errors += in_errors;
        error_cases += usize::from(in_errors > 0);
    }
    assert_eq!(
        results, TRIM_ONCE_RESULT_STRINGS,
        "recorded result strings changed ({result_cases} cases)"
    );
    assert_eq!(result_cases, 4, "cases holding a changed result string");
    assert_eq!(
        errors, TRIM_ONCE_ERROR_TEXTS,
        "recorded error-handler texts changed ({error_cases} cases)"
    );
    assert_eq!(error_cases, 10, "cases holding a changed error text");
    let nile = nile.expect("the nile json split case is recorded");
    assert!(
        nile.contains("Alpha Game") && nile.contains("Beta Quest"),
        "{nile}"
    );
}

/// The recorded result strings (a stdout or a stderr) and error-handler texts the `result-window-bytes` delta
/// moves in the helper cases, beyond what `result-trimmed-once` already moved (pinned: a different count means the
/// oracle's rules or the recordings moved). The chunk-window form is the last 50 chunks per pipe, trimmed once;
/// the byte-window form is the whole stream, trimmed once. Measured when the delta landed: 1 result string and
/// 1 error-handler text, both in `runner-transcript-legendary-install-progress` (60 stdout reads, 4,878 bytes).
const BYTE_WINDOW_RESULT_STRINGS: usize = 1;
const BYTE_WINDOW_ERROR_TEXTS: usize = 1;

#[test]
fn the_byte_window_delta_changes_the_recorded_results() {
    let mut results: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for case in load_cases() {
        if case.direct.is_some() || class_of(&case.call_site) == "game" {
            continue;
        }
        let chunk_steps = trim_once_steps(&case);
        let byte_steps = byte_window_steps(&case);
        let dir = fixtures().join("golden/runner/expected").join(&case.id);

        let recorded = read_json(&dir.join("result.json"));
        for item in recorded["results"].as_array().cloned().unwrap_or_default() {
            if item.get("error").is_some() || item.get("abort").is_some() {
                continue;
            }
            for (key, kind) in [
                ("stdout", chunk_oracle::Kind::Stdout),
                ("stderr", chunk_oracle::Kind::Stderr),
            ] {
                let was = item[key].as_str().unwrap_or_default();
                let by_chunks = chunk_oracle::rewrite(&chunk_steps, kind, was).expect("one form");
                let by_bytes = chunk_oracle::rewrite(&byte_steps, kind, was).expect("one form");
                if by_chunks != by_bytes {
                    results.push(format!("{} {key}", case.id));
                }
            }
        }
        let calls = read_json(&dir.join("calls.json"));
        for call in calls.as_array().cloned().unwrap_or_default() {
            if call["seam"] != "errorHandler" {
                continue;
            }
            let was = call["error"].as_str().unwrap_or_default();
            if is_spawn_failure(was) {
                continue;
            }
            let kind = chunk_oracle::Kind::Error;
            let by_chunks = chunk_oracle::rewrite(&chunk_steps, kind, was).expect("one form");
            let by_bytes = chunk_oracle::rewrite(&byte_steps, kind, was).expect("one form");
            if by_chunks != by_bytes {
                errors.push(case.id.clone());
            }
        }
    }
    assert_eq!(
        results.len(),
        BYTE_WINDOW_RESULT_STRINGS,
        "recorded result strings changed: {results:?}"
    );
    assert_eq!(
        errors.len(),
        BYTE_WINDOW_ERROR_TEXTS,
        "recorded error-handler texts changed in: {errors:?}"
    );
    assert!(
        results
            .iter()
            .chain(&errors)
            .all(|id| id.starts_with("runner-transcript-legendary-install-progress")),
        "{results:?} {errors:?}"
    );
}

/// The TS finder's rules, written out here so the pin below calls no `gamelib_launch` function: gog takes
/// `launch` +2, else the first of `download|repair|update` +1; legendary the first of `launch|install|repair|update`
/// +1; nile, when any of `launch|install|update|verify` is present, the last part; sideload and steam none. An index
/// past the end, or no index, answers the empty string.
fn oracle_app_name(parts: &[&str], runner: RunnerName) -> String {
    let find = |words: &[&str]| parts.iter().position(|p| words.contains(p));
    let index = match runner {
        RunnerName::Gog => find(&["launch"])
            .map(|i| i + 2)
            .or_else(|| find(&["download", "repair", "update"]).map(|i| i + 1)),
        RunnerName::Legendary => find(&["launch", "install", "repair", "update"]).map(|i| i + 1),
        RunnerName::Nile => {
            find(&["launch", "install", "update", "verify"]).map(|_| parts.len().saturating_sub(1))
        }
        RunnerName::Sideload | RunnerName::Steam => None,
    };
    index
        .and_then(|i| parts.get(i))
        .map(|p| (*p).to_owned())
        .unwrap_or_default()
}

/// The `nile-app-name-ends-at-the-separator` delta moves no recording: no recorded nile call holds nile's `--`
/// separator. A recording that gains one must be looked at against the delta. The scan calls no `gamelib_launch`
/// function, and checks that it saw nile calls at all.
#[test]
fn the_nile_separator_delta_moves_no_recorded_call() {
    let mut nile_calls = 0usize;
    let mut with_separator: Vec<String> = Vec::new();
    for case in load_cases() {
        for call in &case.calls {
            if !matches!(call.runner.name, RunnerName::Nile) {
                continue;
            }
            nile_calls += 1;
            if call.command_parts.iter().any(|part| part == "--") {
                with_separator.push(case.id.clone());
            }
        }
    }
    assert!(nile_calls > 0, "no recorded nile call was scanned");
    assert!(
        with_separator.is_empty(),
        "recorded nile calls with a `--` separator: {with_separator:?}"
    );
}

/// The recorded calls the `app-name-from-filtered-parts` delta moves (pinned: a different count means the oracle's
/// rules or the recordings moved). Measured when the delta landed: 1 call in 1 case, the trailing empty part of
/// `runner-appname-nile-trailing-empty`, whose name moves from the empty string to `app-nile`. The hand re-record
/// of that case's three files is then checked against the filtered name.
#[test]
fn the_filtered_app_name_delta_moves_one_recorded_call() {
    let mut moved: Vec<(String, String, String)> = Vec::new();
    for case in load_cases() {
        for call in &case.calls {
            let recorded: Vec<&str> = call.command_parts.iter().map(String::as_str).collect();
            let filtered: Vec<&str> = recorded.iter().copied().filter(|p| !p.is_empty()).collect();
            let was = oracle_app_name(&recorded, call.runner.name);
            let now = oracle_app_name(&filtered, call.runner.name);
            if was != now {
                moved.push((case.id.clone(), was, now));
            }
        }
    }
    assert_eq!(
        moved,
        vec![(
            "runner-appname-nile-trailing-empty".to_owned(),
            String::new(),
            "app-nile".to_owned()
        )],
        "the recorded calls the delta moves"
    );

    let (id, _, name) = &moved[0];
    let dir = fixtures().join("golden/runner/expected").join(id);
    let calls = read_json(&dir.join("calls.json"));
    let calls = calls.as_array().expect("calls.json is an array");
    let mut seen = 0;
    for call in calls {
        match call["seam"].as_str() {
            Some("abort.create" | "abort.remove") => {
                assert_eq!(call["id"].as_str(), Some(name.as_str()), "{call}");
                seen += 1;
            }
            Some("errorHandler") => {
                assert_eq!(call["appName"].as_str(), Some(name.as_str()), "{call}");
                seen += 1;
            }
            _ => {}
        }
    }
    assert_eq!(seen, 3, "both abort ids and the error handler's appName");
    let spawns = read_json(&dir.join("spawns.json"));
    assert_eq!(spawns[0]["track"]["key"].as_str(), Some(name.as_str()));
    let frames = read_json(&dir.join("logFrames.json"));
    assert!(
        frames
            .as_array()
            .expect("logFrames.json is an array")
            .iter()
            .any(|f| f["line"]["message"] == "Game Output:"),
        "{frames}"
    );
}
