//! The Rust replay of the `setup--` and `redist--` cases of `golden/install` (92-11 recorded them from the TypeScript
//! `setup`, `createRedistDMQueueElement` and `checkForRedistUpdates`, D-13, D-15), and of `golden/runner`'s `redist--`
//! cases through `update_redist`.
//!
//! **Partition.** This plan replays the `setup--` cases and three of the four `redist--` cases. `redist--darwin--offline`
//! is `checkForRedistUpdates`' own gate: 92-16 left it to 92-20, which wrote `boot::redist_check` and replays the case here
//! (a one-case addition to this file: the family's rig is this file's); a file with any other prefix fails naming it, so a
//! case cannot fall between the plans.
//!
//! **What a `setup--` case compares.** Per case, against the recording: the answer (`failedElevatedSteps`, or the
//! rejection of a spawn that could not start), the elevated spawns (argv with the encoded script as `<ENCODED>`, the
//! decoded script line by line, the options), the dialogs (title, message, buttons, the answer given), the OS
//! notifications, the renderer's `gameStatusUpdate` frames, the log lines in order (level, prefix, text), the engine
//! step's calls (`rust`), the Wine calls (`wine`), and the timeline: every one of those events in order, with `gap:3000`
//! where the notice's lead elapsed (the replay runs on a paused clock, so the gap is virtual time, not a sleep).
//!
//! **How the recording's text is read.** The oracle's i18next answered a translation call with its key, so the
//! recorded dialogs and notifications hold keys. The replay reads each key in the shipped English catalogue
//! (`public/locales/en/gamelib.json`, `{{title}}` filled in) and compares the text the Rust said, which is its English
//! default: a wrong default, a missing parameter or an unescaped title fails here. That the keys the Rust says are the
//! recorded ones is its own test ([`golden_setup_keys_are_the_recorded_keys_and_all_ship`]).
//!
//! **Deltas** (`golden/install/deltas.json`): `gog-setup-bus-events-are-observer-calls` (the awaiting-user wait is a
//! sidecar frame, not an event on the app's bus, and the frames are compared here, true then false on every path),
//! `gog-setup-wine-step-not-run-is-a-failed-step` (a Wine step that did not run or finish fails the setup), and
//! the replay-side facts that are not behaviour: `EngineUi::notify` cannot throw, so the case whose notification threw
//! runs with no notification surface, which the TS reads as the same warning; the recording's `type` and `cancelId` of
//! a dialog are the native box's, which the question seam does not carry.
//!
//! The floor ([`SETUP_FLOOR`]) is the measured count of what this file compares. A tempdir copy of a case with one
//! field edited fails naming the case and the field.
#![cfg(feature = "harness")]

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::launch::step::{Purpose, SelectArgs, SelectKind, SelectReply};
use gamelib_engine::sinks::EngineUi;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::elevation::{
    start_process_statement, ElevatedFuture, ElevatedSpawn, ElevatedStep, ElevationError,
    StartProcessOpts,
};
use gamelib_gog::redist::{
    read_redist_manifest, required_redist_list, update_redist, RedistManifestRead, RedistStatus,
};
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::setup::{
    setup, setup_in_launch, wine_step_answer, withdraw_install_after_setup_failure, SetupError,
    SetupGameInfo, SetupInstall, SetupRequest, SetupSteps, StepFailed, WineCommand, TEXT_KEYS,
};
use gamelib_gog::testing::{
    assert_floor, elevated_line_without_path, golden_cases_in, golden_dir, host_form,
    host_form_value, HOST_WINDOWS, PATH_PLACEHOLDERS,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::spawn_async::SpawnAsyncResult;
use gamelib_launch::runner::stream::{LaunchLogSink, NullSink, OutputSink};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::WineCommandResult;
use serde_json::{json, Map, Value};

/// What this file compares, measured: the nine `setup--win32--` cases, the two `setup--darwin--engine-` cases, the three
/// replayed `redist--` cases and the three `golden/runner` `redist--` cases through `update_redist`.
const SETUP_FLOOR: usize = 18;

/// The app the oracle's profile installed, and the title its library entry carried.
const APP: &str = "1313144493";
const TITLE: &str = "Capture Title";

// ---------------------------------------------------------------------------------------------------------
// Roots
// ---------------------------------------------------------------------------------------------------------

/// The profile the replay runs in. `<HOME>` is the root, `<CONFIG>` the gogdl config folder and `<TOOLS>` the tools
/// folder, as the recording wrote them.
struct Roots {
    root: PathBuf,
    config: PathBuf,
    tools: PathBuf,
}

impl Roots {
    fn new(root: &Path) -> Roots {
        Roots {
            root: root.to_path_buf(),
            config: root.join("app").join("gogdlConfig"),
            tools: root.join("tools"),
        }
    }

    fn app_folder(&self) -> PathBuf {
        self.root.join("app")
    }

    fn user_data(&self) -> PathBuf {
        self.root.join("userData")
    }

    fn paths(&self) -> GogPaths {
        GogPaths::derive(&self.app_folder(), &self.user_data(), &self.tools)
    }

    /// Real roots to placeholders (longest first), and the slashes that follow a placeholder spelled `/`.
    fn normalise(&self, text: &str) -> String {
        let mut pairs = [
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.tools.to_string_lossy().into_owned(), "<TOOLS>"),
            (self.root.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        out
    }

    /// Placeholders to real roots (a recorded input).
    fn denormalise(&self, text: &str) -> String {
        text.replace("<CONFIG>", &self.config.to_string_lossy())
            .replace("<TOOLS>", &self.tools.to_string_lossy())
            .replace("<HOME>", &self.root.to_string_lossy())
    }

    fn normalise_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.normalise(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.normalise_value(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.normalise_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn denormalise_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.denormalise(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.denormalise_value(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.denormalise_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The recorder: log, emitter, notification surface and the timeline
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(String, String, String)>>,
    frames: Mutex<Vec<(String, Vec<Value>)>>,
    notices: Mutex<Vec<(String, String)>>,
    awaiting: Mutex<Vec<bool>>,
    timeline: Mutex<Vec<String>>,
    last: Mutex<Option<tokio::time::Instant>>,
}

impl Recorder {
    /// Adds an event to the timeline, with the virtual time that passed since the last one as `gap:<ms>`.
    fn event(&self, text: String) {
        let now = tokio::time::Instant::now();
        let mut last = self.last.lock().unwrap();
        if let Some(before) = *last {
            let gap = now.duration_since(before).as_millis();
            if gap > 0 {
                self.timeline.lock().unwrap().push(format!("gap:{gap}"));
            }
        }
        *last = Some(now);
        self.timeline.lock().unwrap().push(text);
    }
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines.lock().unwrap().push((
            level.as_str().to_lowercase(),
            prefix.as_str().to_string(),
            msg.to_string(),
        ));
    }
}

impl FrontendEmitter for Recorder {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        let status = args
            .first()
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str)
            .map(|s| format!(" {s}"))
            .unwrap_or_default();
        self.event(format!("frontend {channel}{status}"));
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

impl EngineUi for Recorder {
    fn notify(&self, title: &str, body: &str) {
        self.event(format!("notification {title}"));
        self.notices
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        true
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, _args: Vec<Value>) {
        panic!("the setup sends the sidecar no frame: {channel}");
    }
}

/// The install stall watchdog's pause.
impl gamelib_engine::install_observer::InstallObserver for Recorder {
    fn progress(&self, _app_name: &str, _payload: &Value) {}

    fn awaiting_user(&self, app_name: &str, awaiting: bool) {
        assert_eq!(app_name, APP);
        self.awaiting.lock().unwrap().push(awaiting);
    }
}

/// One question the setup asked: title, message, buttons, and the answer it got.
type Asked = (String, String, Vec<String>, Option<usize>);

/// Answers the setup's question from a script, in order (then the safe decline), and records it on the timeline.
struct Dialogs {
    recorder: Arc<Recorder>,
    answers: Mutex<VecDeque<usize>>,
    asked: Mutex<Vec<Asked>>,
}

impl LaunchDialogs for Dialogs {
    fn ask(&self, title: &str, message: &str, buttons: &[String]) -> BoxFuture<Option<usize>> {
        self.recorder.event(format!("dialog {title}"));
        let answer = Some(self.answers.lock().unwrap().pop_front().unwrap_or(1));
        self.asked.lock().unwrap().push((
            title.to_string(),
            message.to_string(),
            buttons.to_vec(),
            answer,
        ));
        Box::pin(async move { answer })
    }
}

/// The shipped English catalogue, read as JSON (this crate has no catalogue type of its own).
fn shipped() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../public/locales/en/gamelib.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `i18next.t(key)` of the shipped English, with `{{title}}` filled in and nothing escaped.
fn english(key: &str) -> String {
    let mut node = shipped();
    for part in key.strip_prefix("gamelib:").unwrap_or(key).split('.') {
        node = node[part].clone();
    }
    node.as_str()
        .unwrap_or_else(|| panic!("{key}: not in the shipped catalogue"))
        .replace("{{title}}", TITLE)
}

/// A recorded dialog or notification text (a key) as the Rust says it.
fn said(recorded: &Value) -> Value {
    json!(english(recorded.as_str().unwrap_or_default()))
}

// ---------------------------------------------------------------------------------------------------------
// The context
// ---------------------------------------------------------------------------------------------------------

struct Fixture {
    ctx: GogCtx,
    recorder: Arc<Recorder>,
    dialogs: Arc<Dialogs>,
    roots: Roots,
    _tmp: tempfile::TempDir,
}

fn engine_platform(platform: Platform) -> EnginePlatform {
    match platform {
        Platform::Mac => EnginePlatform::Mac,
        Platform::Windows => EnginePlatform::Windows,
        Platform::Linux => EnginePlatform::Linux,
    }
}

fn info_platform(platform: Platform) -> InfoPlatform {
    match platform {
        Platform::Mac => InfoPlatform::Mac,
        Platform::Windows => InfoPlatform::Windows,
        Platform::Linux => InfoPlatform::Linux,
    }
}

fn fixture(
    platform: Platform,
    with_ui: bool,
    answers: Vec<usize>,
    clock: Arc<dyn Clock>,
) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let roots = Roots::new(tmp.path());
    let recorder = Arc::new(Recorder::default());
    gamelib_engine::testing::observe_installs_on_this_thread(recorder.clone());
    let shutdown = Shutdown::new();
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        clock,
        engine_platform(platform),
        EnginePaths {
            app_folder: roots.app_folder(),
            user_data: roots.user_data(),
            tools_path: roots.tools.clone(),
            user_home: roots.root.join("home"),
            temp: roots.root.join("temp"),
        },
        shutdown.clone(),
    )
    .with_emitter(recorder.clone())
    .with_online(true);
    if with_ui {
        engine = engine.with_ui(recorder.clone());
    }
    let engine = Arc::new(engine);
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), roots.root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: roots.app_folder(),
            user_data: roots.user_data(),
            temp: roots.root.join("temp"),
            public_dir: None,
        },
        "0.0.0-test".to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    let dialogs = Arc::new(Dialogs {
        recorder: recorder.clone(),
        answers: Mutex::new(answers.into()),
        asked: Mutex::new(Vec::new()),
    });
    let launch = Arc::new(
        LaunchCtx::new(engine, knownfix, wine, info)
            .with_log_sink(recorder.clone())
            .with_dialogs(dialogs.clone()),
    );
    let ctx = GogCtx::new(launch, roots.paths(), platform);
    Fixture {
        ctx,
        recorder,
        dialogs,
        roots,
        _tmp: tmp,
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What the oracle's `seedSetup` wrote: a v2 gogdl manifest with a script interpreter and two redistributables, the
/// interpreter in the redist folder and the redist manifest naming both.
fn seed_setup(fixture: &Fixture) {
    let paths = fixture.ctx.paths.clone();
    write(
        &paths.manifests_dir.join(APP),
        &json!({
            "version": 2,
            "scriptInterpreter": true,
            "dependencies": ["MSVC2017", "MSVC2017_x64"],
            "products": [{ "productId": APP }],
        })
        .to_string(),
    );
    write(
        &paths
            .gog_redist_path
            .join("__redist/ISI/scriptinterpreter.exe"),
        "x",
    );
    let depots: Vec<Value> = ["MSVC2017", "MSVC2017_x64"]
        .iter()
        .map(|id| {
            json!({
                "dependencyId": id,
                "readableName": id,
                "executable": { "path": format!("{id}\\setup.exe"), "arguments": "/q" },
            })
        })
        .collect();
    write(
        &paths.gog_redist_path.join(".gogdl-redist-manifest"),
        &json!({ "depots": depots }).to_string(),
    );
}

// ---------------------------------------------------------------------------------------------------------
// The scripted seams
// ---------------------------------------------------------------------------------------------------------

/// The elevated launch: answers the recorded codes in order, and records what it was handed.
struct ScriptedSpawn {
    recorder: Arc<Recorder>,
    codes: Mutex<VecDeque<Value>>,
    calls: Mutex<Vec<(Vec<String>, Option<String>)>>,
}

impl ElevatedSpawn for ScriptedSpawn {
    fn spawn<'a>(&'a self, args: Vec<String>, cwd: Option<String>) -> ElevatedFuture<'a> {
        Box::pin(async move {
            self.recorder.event("spawnAsync powershell".to_string());
            self.calls.lock().unwrap().push((args, cwd));
            let next = self.codes.lock().unwrap().pop_front();
            match next {
                Some(Value::String(word)) if word == "reject" => Err(ElevationError::Spawn),
                Some(Value::Number(code)) => Ok(SpawnAsyncResult {
                    code: code.as_i64().map(|c| c as i32),
                    stdout: String::new(),
                    // The oracle's declined launch printed one character.
                    stderr: if code.as_i64() == Some(0) {
                        String::new()
                    } else {
                        "x".to_string()
                    },
                    timed_out: false,
                    aborted: false,
                }),
                _ => Err(ElevationError::Spawn),
            }
        })
    }
}

/// The Wine and engine side: answers the engine step from the case, and records every call as the oracle did.
struct ScriptedSteps {
    recorder: Arc<Recorder>,
    roots: Roots,
    engine: Option<&'static str>,
    rust: Mutex<Vec<Value>>,
    wine: Mutex<Vec<Value>>,
    wine_ok: bool,
    /// `getWinePath` answers `""`, as `wine_path` does when winepath fails, for a path holding this text.
    empty_wine_path: Option<&'static str>,
    ctx: GogCtx,
    /// What the next `runWineCommand` calls came to, read by production's `wine_step_answer`. Empty: every call ran.
    wine_results: Mutex<VecDeque<WineCommandResult>>,
}

impl SetupSteps for ScriptedSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        json!({})
    }

    fn engine_step<'a>(&'a self, args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        Box::pin(async move {
            let purpose = match args.purpose {
                Purpose::Setup => "setup",
                Purpose::Launch => "launch",
            };
            self.rust.lock().unwrap().push(json!([
                "engine_launch_select",
                [{
                    "runner": args.runner,
                    "appName": args.app_name,
                    "title": args.title,
                    "installPath": args.install_path,
                    "platform": args.platform,
                    "isNative": args.is_native,
                    "settings": args.settings,
                    "offline": args.offline,
                    "purpose": purpose,
                }]
            ]));
            match self.engine {
                Some("refused") => SelectReply {
                    kind: SelectKind::Refused,
                    key: Some("engine-1".to_string()),
                    selection: None,
                    prefix: None,
                    log_lines: vec!["no usable engine".to_string()],
                    launch_settings: None,
                },
                Some("use") => SelectReply {
                    kind: SelectKind::Use,
                    key: Some("engine-1".to_string()),
                    selection: None,
                    prefix: None,
                    log_lines: vec!["using the engine".to_string()],
                    launch_settings: Some(json!({})),
                },
                Some("legacy") => SelectReply {
                    kind: SelectKind::Legacy,
                    key: Some("engine-1".to_string()),
                    selection: None,
                    prefix: None,
                    log_lines: Vec::new(),
                    launch_settings: None,
                },
                _ => SelectReply {
                    kind: SelectKind::Skip,
                    key: None,
                    selection: None,
                    prefix: None,
                    log_lines: Vec::new(),
                    launch_settings: None,
                },
            }
        })
    }

    fn launch_settings(&self, key: &str, stored: &Value) -> Value {
        self.rust
            .lock()
            .unwrap()
            .push(json!(["engine_launch_settings_get", [{ "key": key, "stored": stored }]]));
        stored.clone()
    }

    fn end_engine_launch(&self, key: &str) {
        self.rust
            .lock()
            .unwrap()
            .push(json!(["engine_launch_end", [{ "key": key }]]));
    }

    fn check_wine<'a>(&'a self, _app_name: &'a str, _settings: &'a Value) -> SeamFuture<'a, bool> {
        Box::pin(async move { self.wine_ok })
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move {
            self.recorder.event("launcher.verifyWinePrefix".to_string());
            self.wine
                .lock()
                .unwrap()
                .push(json!({ "call": "verifyWinePrefix" }));
            Ok(())
        })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>> {
        Box::pin(async move {
            if self.empty_wine_path.is_some_and(|part| path.contains(part)) {
                return Ok(String::new());
            }
            self.recorder.event("wine getWinePath".to_string());
            // The path as wine names it, the profile's own paths already written as placeholders.
            let normalised = self.roots.normalise(path);
            let answer = format!("Z:{}", normalised.replace('/', "\\"));
            self.wine.lock().unwrap().push(json!({
                "call": "getWinePath",
                "path": normalised,
                "answer": answer,
            }));
            Ok(answer)
        })
    }

    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move {
            self.recorder.event("wine runWineCommand".to_string());
            self.wine
                .lock()
                .unwrap()
                .push(self.roots.normalise_value(&json!({
                    "call": "runWineCommand",
                    "commandParts": command.command_parts,
                    "wait": command.wait,
                    "protonVerb": command.proton_verb,
                    "gameInstallPath": command.game_install_path,
                    "skipPrefixCheckIKnowWhatImDoing": command.skip_prefix_check,
                    "startFolder": command.start_folder,
                })));
            let scripted = self.wine_results.lock().unwrap().pop_front();
            match scripted {
                Some(result) => wine_step_answer(&self.ctx, &result),
                None => Ok(()),
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------------------------------------

/// A JSON value with its `null` object members dropped (the recording omits what a target does not name).
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// Both sides through `host_form_value` with the one placeholder list (D-15, windows-latest run 49049417490): the recordings are
/// darwin runs replayed on every host, and on a Windows host the crate joins with `\\` where the recording has `/` after a
/// placeholder. On macOS and Linux this is the identity, so those legs stay byte-exact. Failure text keeps the raw values.
fn same(case: &str, facet: &str, got: Value, want: Value) -> Result<(), String> {
    if host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(&want, PATH_PLACEHOLDERS, HOST_WINDOWS)
    {
        Ok(())
    } else {
        Err(format!("{case}: {facet}: got {got}, recorded {want}"))
    }
}

/// `base` joined with `parts` the way the host joins a path: a temp root is a real host path, so the folder the setup is told to
/// install into is spelled with the host's separator (`\\` on Windows), never a hard-coded `/`.
fn host_join(base: &str, parts: &[&str]) -> String {
    let mut path = PathBuf::from(base);
    for part in parts {
        path.push(part);
    }
    path.to_string_lossy().into_owned()
}

/// The encoded script of an elevated launch's argv: the `-EncodedCommand` word of the statement.
fn encoded_of(statement: &str) -> Option<&str> {
    let (_, rest) = statement.split_once("'-EncodedCommand','")?;
    rest.split_once('\'').map(|(encoded, _)| encoded)
}

fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            _ => 63,
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

fn decoded_script(encoded: &str) -> Vec<String> {
    let raw = base64_decode(encoded);
    let units: Vec<u16> = raw
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units)
        .unwrap()
        .split('\n')
        .map(str::to_string)
        .collect()
}

fn denormalised_install(roots: &Roots, case: &Value) -> Result<SetupInstall, String> {
    let record = roots.denormalise_value(&case["installed"]["before"][0]);
    serde_json::from_value(record).map_err(|e| format!("the install record: {e}"))
}

/// One `setup--` case.
async fn replay_setup(name: &str, case: &Value) -> Result<(), String> {
    let platform = match case["platform"].as_str() {
        Some("win32") => Platform::Windows,
        Some("darwin") => Platform::Mac,
        other => return Err(format!("{name}: a platform of {other:?}")),
    };
    // The one case whose notification threw has no notification surface (see the module doc).
    let notice_throws = case["notifications"]
        .as_array()
        .is_some_and(|n| n.iter().any(|n| n["throws"] == json!(true)));
    let answers: Vec<usize> = case["input"]["dialogAnswers"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default();
    let fx = fixture(
        platform,
        !notice_throws,
        answers,
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    // What the oracle's rig seeded: the gogdl manifest and the redist folder, unless the case had none.
    if case["disk"]["gogdlConfig"]
        .as_array()
        .is_some_and(|f| !f.is_empty())
    {
        seed_setup(&fx);
    }
    let install = denormalised_install(&fx.roots, case)?;
    let codes: VecDeque<Value> = case["spawns"]
        .as_array()
        .map(|spawns| spawns.iter().map(|s| s["code"].clone()).collect())
        .unwrap_or_default();
    let spawn = ScriptedSpawn {
        recorder: fx.recorder.clone(),
        codes: Mutex::new(codes),
        calls: Mutex::new(Vec::new()),
    };
    let steps = ScriptedSteps {
        recorder: fx.recorder.clone(),
        roots: Roots::new(fx.roots.root.as_path()),
        engine: match case["input"]["engine"].as_str() {
            Some("refused") => Some("refused"),
            Some("use") => Some("use"),
            _ => None,
        },
        rust: Mutex::new(Vec::new()),
        wine: Mutex::new(Vec::new()),
        wine_ok: true,
        empty_wine_path: None,
        ctx: fx.ctx.clone(),
        wine_results: Mutex::new(VecDeque::new()),
    };
    let request = SetupRequest {
        app_name: APP.to_string(),
        game_info: Some(SetupGameInfo {
            title: TITLE.to_string(),
            install,
        }),
        install_info: None,
        // `hostPath: 'posix'`: the oracle ran a Windows platform with POSIX paths.
        install_redist: case["input"]["installRedist"] != json!(false),
        windows_paths: false,
    };
    let outcome = setup(&fx.ctx, &steps, &spawn, request).await;
    let roots = &fx.roots;

    // The answer.
    let got_result = match &outcome {
        Ok(outcome) => {
            json!({ "returned": { "failedElevatedSteps": outcome.failed_elevated_steps }, "threw": null })
        }
        Err(SetupError::Elevation(ElevationError::Spawn)) => {
            json!({ "returned": null, "threw": "Error: spawn failed" })
        }
        Err(other) => return Err(format!("{name}: result: an unexpected error {other}")),
    };
    same(
        name,
        "result",
        got_result,
        json!({ "returned": case["result"]["returned"], "threw": case["threw"] }),
    )?;

    // The elevated spawns: argv with the encoded script as a placeholder, the decoded script, the options.
    let mut got_spawns = Vec::new();
    for (args, cwd) in spawn.calls.lock().unwrap().iter() {
        let statement = args.get(3).cloned().unwrap_or_default();
        let encoded = encoded_of(&statement).unwrap_or_default().to_string();
        let shown: Vec<String> = args
            .iter()
            .map(|word| {
                if encoded.is_empty() {
                    word.clone()
                } else {
                    word.replace(&encoded, "<ENCODED>")
                }
            })
            .collect();
        let mut options = Map::new();
        options.insert("windowsHide".to_string(), json!(true));
        if let Some(cwd) = cwd {
            options.insert("cwd".to_string(), json!(cwd));
        }
        got_spawns.push(roots.normalise_value(&json!({
            "command": "powershell",
            "args": shown,
            "options": options,
            // A single step is not batched: its argv carries no encoded script (the recording has `null`).
            "script": if encoded.is_empty() { Value::Null } else { json!(decoded_script(&encoded)) },
        })));
    }
    let want_spawns: Vec<Value> = case["spawns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| json!({ "command": s["command"], "args": s["args"], "options": s["options"], "script": s["script"] }))
        .collect();
    same(
        name,
        "spawns",
        Value::Array(got_spawns),
        Value::Array(want_spawns),
    )?;

    // The dialogs: what was asked and what was answered.
    let got_dialogs: Vec<Value> = fx
        .dialogs
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(title, message, buttons, answer)| {
            json!({ "title": title, "message": message, "buttons": buttons, "answered": answer })
        })
        .collect();
    let want_dialogs: Vec<Value> = case["dialogs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            json!({
                "title": said(&d["title"]),
                "message": said(&d["message"]),
                "buttons": d["buttons"].as_array().into_iter().flatten().map(said).collect::<Vec<_>>(),
                "answered": d["answered"],
            })
        })
        .collect();
    same(
        name,
        "dialogs",
        Value::Array(got_dialogs),
        Value::Array(want_dialogs),
    )?;

    // The OS notifications.
    let got_notices: Vec<Value> = fx
        .recorder
        .notices
        .lock()
        .unwrap()
        .iter()
        .map(|(title, body)| json!({ "title": title, "body": body }))
        .collect();
    let want_notices: Vec<Value> = case["notifications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["throws"] != json!(true))
        .map(|n| json!({ "title": said(&n["title"]), "body": said(&n["body"]) }))
        .collect();
    same(
        name,
        "notifications",
        Value::Array(got_notices),
        Value::Array(want_notices),
    )?;

    // The renderer's frames.
    let got_frames: Vec<Value> = fx
        .recorder
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|(channel, args)| {
            let mut frame = args[0].as_object().cloned().unwrap_or_default();
            frame.insert("channel".to_string(), json!(channel));
            Value::Object(frame)
        })
        .collect();
    same(
        name,
        "statusUpdates",
        Value::Array(got_frames),
        case["statusUpdates"].clone(),
    )?;

    // The log lines, in order.
    let got_logs: Vec<Value> = fx
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, prefix, text)| json!([level, prefix, roots.normalise(text)]))
        .collect();
    let want_logs: Vec<Value> = case["logs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            // `gog-elevated-log-names-no-path`: the `Running elevated` line says `<path>` where the TS named the folders.
            let text = l["text"].as_str().map_or_else(
                || l["text"].clone(),
                |text| json!(elevated_line_without_path(text)),
            );
            json!([l["level"], l["prefix"], text])
        })
        .collect();
    same(
        name,
        "logs",
        Value::Array(got_logs),
        Value::Array(want_logs),
    )?;

    // The engine step and the Wine calls.
    same(
        name,
        "rust",
        roots.normalise_value(&Value::Array(steps.rust.lock().unwrap().clone())),
        case["rust"].clone(),
    )?;
    let want_wine: Vec<Value> = case["wine"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|call| {
            let mut call = call.clone();
            // The oracle also noted the settings' wine, which the settings seam does not carry.
            call.as_object_mut().map(|c| c.remove("gameSettingsWine"));
            call
        })
        .collect();
    same(
        name,
        "wine",
        Value::Array(steps.wine.lock().unwrap().clone()),
        Value::Array(want_wine),
    )?;

    // The timeline: the recorded keys stand for their own text (the catalogue says each key with itself).
    let want_timeline: Vec<Value> = case["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|event| {
            !(notice_throws
                && event
                    .as_str()
                    .is_some_and(|e| e.starts_with("notification ")))
        })
        .map(|event| match event.as_str() {
            Some(text) if text.starts_with("notification ") || text.starts_with("dialog ") => {
                let (kind, key) = text.split_once(' ').unwrap();
                json!(format!("{kind} {}", english(key)))
            }
            _ => event.clone(),
        })
        .collect();
    let got_timeline: Vec<Value> = fx
        .recorder
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|event| json!(event))
        .collect();
    same(
        name,
        "timeline",
        Value::Array(got_timeline),
        Value::Array(want_timeline),
    )?;

    // The awaiting-user calls (delta `gog-setup-bus-events-are-observer-calls`): true then false whenever the
    // elevated steps were flushed, on every path. The case with no notification surface has no surface for them.
    if !notice_throws {
        let flushed = case["spawns"].as_array().is_some_and(|s| !s.is_empty());
        let want: Vec<bool> = if flushed {
            vec![true, false]
        } else {
            Vec::new()
        };
        same(
            name,
            "awaiting",
            json!(fx.recorder.awaiting.lock().unwrap().clone()),
            json!(want),
        )?;
    }
    Ok(())
}

/// One `redist--` case.
async fn replay_redist(name: &str, case: &Value) -> Result<(), String> {
    let fx = fixture(
        Platform::Mac,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    let want = case["result"]["returned"].clone();
    // `checkForRedistUpdates`' gate (92-20's `boot::redist_check`): offline it returns at once, with no request and no queue
    // element. The fixture's HTTP is the real one, so a request would not go unnoticed: it would be a refusal in the log.
    if name == "redist--darwin--offline" {
        fx.ctx.launch.engine.set_online(false);
        let got = gamelib_gog::boot::redist_check(&fx.ctx)
            .await
            .unwrap_or(Value::Null);
        same(name, "result", got, want)?;
        return same(
            name,
            "log",
            json!(fx.recorder.lines.lock().unwrap().len()),
            json!(case["log"].as_array().map_or(0, Vec::len)),
        );
    }
    let (game_info, queued): (Value, Vec<String>) = match name {
        "redist--darwin--queue-element" => (want["params"]["gameInfo"].clone(), Vec::new()),
        "redist--darwin--push-adds" => {
            let element = case["queue"][1]["element"].clone();
            (element["params"]["gameInfo"].clone(), Vec::new())
        }
        "redist--darwin--push-skips-existing" => (
            json!({}),
            case["input"]["queued"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect(),
        ),
        other => return Err(format!("{other}: no replay for this redist case")),
    };
    let got = gamelib_gog::dispatch(
        "gog_redist_queue_element",
        &[json!({ "gameInfo": game_info, "queuedAppNames": queued })],
        &fx.ctx,
    )
    .await
    .map_err(|e| format!("{name}: {e}"))?;
    let want = match name {
        "redist--darwin--push-adds" => case["queue"][1]["element"].clone(),
        "redist--darwin--push-skips-existing" => Value::Null,
        _ => want,
    };
    same(name, "result", fx.roots.normalise_value(&got), want)
}

// ---------------------------------------------------------------------------------------------------------
// `update_redist` against golden/runner
// ---------------------------------------------------------------------------------------------------------

/// What a gogdl run was handed, and how it ends.
struct StubRunner {
    seen: Mutex<Vec<RunnerCallArgs>>,
    error: Option<&'static str>,
    /// What the run's `abort` answers (`Some(true)`: the user ended it).
    abort: Option<bool>,
}

impl GogRunner for StubRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(args);
            ExecResult {
                stdout: String::new(),
                stderr: self.error.unwrap_or_default().to_string(),
                full_command: "<REDACTED_BY_RUST>".to_string(),
                error: self.error.map(str::to_string),
                abort: self.abort,
            }
        })
    }
}

async fn replay_update_redist(
    name: &str,
    case: &Value,
    runner_error: Option<&'static str>,
) -> Result<RedistStatus, String> {
    let fx = fixture(
        Platform::Mac,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    // `seed.settings`: the global settings the call read, and the user's own gogdl (so the binary resolves; the stub
    // runner never starts it).
    let alt = fx.roots.root.join("gogdl-bin");
    write(&alt, "");
    let mut settings = case["input"]["seed"]["settings"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    settings.insert("altGogdlBin".to_string(), json!(alt.to_string_lossy()));
    write(
        &fx.roots.app_folder().join("config.json"),
        &json!({ "version": "v0", "defaultSettings": settings }).to_string(),
    );
    let runner = Arc::new(StubRunner {
        seen: Mutex::new(Vec::new()),
        error: runner_error,
        abort: None,
    });
    let ctx = fx.ctx.clone().with_runner(runner.clone());
    let ids: Vec<String> = case["input"]["args"]["redistToSync"]
        .as_array()
        .ok_or("redistToSync")?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let status = update_redist(&ctx, &ids, &RunnerHost::default(), Arc::new(NullSink)).await;

    let seen = runner.seen.lock().unwrap();
    let call = seen
        .first()
        .ok_or_else(|| format!("{name}: the runner was not called"))?;
    let recorded = &case["runnerCalls"][0];
    // The words after `--auth-config-path <auth.json>` (the crate's own prefix).
    let got_tail: Vec<String> = call.command_parts[2..]
        .iter()
        .map(|w| fx.roots.normalise(w))
        .collect();
    let want_tail: Vec<String> = recorded["commandParts"].as_array().ok_or("commandParts")?[2..]
        .iter()
        .filter_map(|w| w.as_str().map(str::to_string))
        .collect();
    same(name, "commandParts", json!(got_tail), json!(want_tail))?;
    same(
        name,
        "abortId",
        json!(call.abort_id),
        recorded["abortId"].clone(),
    )?;
    same(
        name,
        "logMessagePrefix",
        json!(call.log_message_prefix),
        recorded["logMessagePrefix"].clone(),
    )?;
    same(
        name,
        "observe",
        json!(call.observe),
        recorded["observe"].clone(),
    )?;
    same(
        name,
        "logTargets",
        without_nulls(serde_json::to_value(&call.log_targets).map_err(|e| e.to_string())?),
        recorded["logTargets"].clone(),
    )?;
    Ok(status)
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

/// The keys the setup says are the keys the recording recorded, and every one of them ships in English with the
/// default the Rust carries (the catalogue says what a player reads; the default is the fallback).
#[test]
fn golden_setup_keys_are_the_recorded_keys_and_all_ship() {
    let mut recorded: Vec<String> = Vec::new();
    for (name, case) in golden_cases_in(&golden_dir("install")) {
        if !name.starts_with("setup--") {
            continue;
        }
        for notice in case["notifications"].as_array().into_iter().flatten() {
            for field in ["title", "body"] {
                recorded.extend(notice[field].as_str().map(str::to_string));
            }
        }
        for dialog in case["dialogs"].as_array().into_iter().flatten() {
            recorded.extend(dialog["title"].as_str().map(str::to_string));
            recorded.extend(dialog["message"].as_str().map(str::to_string));
            recorded.extend(
                dialog["buttons"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| b.as_str().map(str::to_string)),
            );
        }
    }
    recorded.sort();
    recorded.dedup();
    assert_eq!(recorded.len(), 6, "{recorded:?}");
    for key in &recorded {
        assert!(
            TEXT_KEYS.contains(&key.as_str()),
            "{key}: the Rust does not say it"
        );
    }
    // The uninstall and DLC notices are 92-23's; their keys ship too.
    for key in TEXT_KEYS {
        english(key);
    }
}

/// Replays every case of `dir` this plan owns; the count compared.
async fn replay_install(dir: &Path) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in golden_cases_in(dir) {
        if name.starts_with("setup--") {
            replay_setup(&name, &case).await?;
        } else if name.starts_with("redist--") {
            replay_redist(&name, &case).await?;
        } else {
            continue;
        }
        compared += 1;
    }
    Ok(compared)
}

#[tokio::test(start_paused = true)]
async fn golden_setup_install_cases_replay() {
    let compared = replay_install(&golden_dir("install"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    println!("golden/install setup-- and redist-- compared {compared}");
    assert_eq!(compared, 15, "nine win32, two darwin engine, four redist");
}

#[tokio::test]
async fn golden_setup_update_redist_replays_golden_runner_redist_cases() {
    let mut compared = 0;
    for (name, case) in golden_cases_in(&golden_dir("runner")) {
        if !name.starts_with("redist--") {
            continue;
        }
        // The recorded run exited 1: the answer is `error`.
        let failed = replay_update_redist(&name, &case, Some("Process exited with code 1"))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(failed, RedistStatus::Error, "{name}");
        assert_eq!(
            case["result"]["returned"]["status"],
            json!("error"),
            "{name}"
        );
        compared += 1;
    }
    assert_eq!(compared, 3);
    // And the same call with a clean exit answers `done`.
    let (name, case) = golden_cases_in(&golden_dir("runner"))
        .into_iter()
        .find(|(name, _)| name == "redist--darwin")
        .unwrap();
    let done = replay_update_redist(&name, &case, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(done, RedistStatus::Done);
}

/// WR-01 (`gog-redist-update-abort-answers-abort`): a redist run the user ended is `Abort`, whether the runner also set an error text or
/// not, and writes no `Failed to update redist` line; a failed run is still `Error`.
#[tokio::test]
async fn setup_update_redist_answers_abort_for_an_aborted_run() {
    for (error, abort, want) in [
        (None, Some(true), RedistStatus::Abort),
        (
            Some("Process exited with code 143"),
            Some(true),
            RedistStatus::Abort,
        ),
        (
            Some("Process exited with code 1"),
            Some(false),
            RedistStatus::Error,
        ),
        (None, Some(false), RedistStatus::Done),
        (None, None, RedistStatus::Done),
    ] {
        let fx = windows_fixture();
        let alt = fx.roots.root.join("gogdl-bin");
        write(&alt, "");
        write(
            &fx.roots.app_folder().join("config.json"),
            &json!({ "version": "v0", "defaultSettings": { "altGogdlBin": alt.to_string_lossy() } })
                .to_string(),
        );
        let runner = Arc::new(StubRunner {
            seen: Mutex::new(Vec::new()),
            error,
            abort,
        });
        let ctx = fx.ctx.clone().with_runner(runner);
        let status = update_redist(
            &ctx,
            &words(&["ISI"]),
            &RunnerHost::default(),
            Arc::new(NullSink),
        )
        .await;
        assert_eq!(status, want, "error {error:?} abort {abort:?}");
        assert_eq!(status.as_str(), want.as_str());
        let failed = log_lines(&fx)
            .iter()
            .any(|line| line.contains("Failed to update redist"));
        assert_eq!(
            failed,
            want == RedistStatus::Error,
            "error {error:?} abort {abort:?}"
        );
    }
    assert_eq!(RedistStatus::Abort.as_str(), "abort");
}

/// `golden/install/deltas.json` names the redist abort delta with its reason, and keeps the key of the game update's.
#[test]
fn golden_setup_deltas_json_names_the_redist_abort_delta() {
    let text = std::fs::read_to_string(golden_dir("install").join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let reason = deltas["gog-redist-update-abort-answers-abort"]
        .as_str()
        .expect("the redist abort delta is named");
    assert!(reason.len() > 80, "the reason says why: {reason:?}");
    assert!(
        deltas["gog-update-abort-answers-abort"].is_string(),
        "the game update's delta stays"
    );
}

/// `golden/install/deltas.json` names the failed Wine step delta with its reason.
#[test]
fn golden_setup_deltas_json_names_the_failed_wine_step_delta() {
    let text = std::fs::read_to_string(golden_dir("install").join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let reason = deltas["gog-setup-wine-step-not-run-is-a-failed-step"]
        .as_str()
        .expect("the failed Wine step delta is named");
    assert!(reason.len() > 80, "the reason says why: {reason:?}");
}

/// Every golden case this file compares, in one count against the floor.
#[tokio::test(start_paused = true)]
async fn golden_setup_replays_every_owned_case_to_the_floor() {
    let mut compared = replay_install(&golden_dir("install"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    for (name, case) in golden_cases_in(&golden_dir("runner")) {
        if name.starts_with("redist--") {
            replay_update_redist(&name, &case, Some("Process exited with code 1"))
                .await
                .unwrap_or_else(|e| panic!("{e}"));
            compared += 1;
        }
    }
    assert_floor("golden/install setup-/redist-", compared, SETUP_FLOOR);
    assert_eq!(compared, SETUP_FLOOR, "the floor is the measured count");
}

/// A file with a prefix this plan does not own fails naming it: the partition has no gap.
#[test]
fn golden_setup_partition_names_every_setup_and_redist_file() {
    let dir = golden_dir("install");
    for (name, _) in golden_cases_in(&dir) {
        if name.starts_with("setup--") {
            assert!(
                name.starts_with("setup--win32--") || name.starts_with("setup--darwin--engine-"),
                "{name}: a setup case this replay does not know"
            );
        }
        if name.starts_with("redist--") {
            assert!(
                matches!(
                    name.as_str(),
                    "redist--darwin--offline"
                        | "redist--darwin--queue-element"
                        | "redist--darwin--push-adds"
                        | "redist--darwin--push-skips-existing"
                ),
                "{name}: a redist case no plan owns"
            );
        }
    }
}

/// A case file, the edit to make to it, and the facet the failure must name.
type EditCase<'a> = (&'a str, Box<dyn Fn(&mut Value)>, &'a str);

/// A tempdir copy of a case with one recorded field edited fails naming the case and the field.
#[tokio::test(start_paused = true)]
async fn golden_setup_replay_of_an_edited_copy_fails_naming_the_case_and_the_field() {
    let source = golden_dir("install");
    let mut edits: Vec<EditCase> = vec![
        (
            "setup--win32--try-again",
            Box::new(|case| case["dialogs"][0]["answered"] = json!(1)),
            "dialogs",
        ),
        (
            "setup--win32--one-spawn-interpreter-and-redists",
            Box::new(|case| case["timeline"][5] = json!("gap:2999")),
            "timeline",
        ),
        (
            "setup--darwin--engine-use",
            Box::new(|case| case["wine"][3]["commandParts"][1] = json!("/QUIET")),
            "wine",
        ),
        (
            "setup--win32--declined-no-retry",
            Box::new(|case| case["result"]["returned"]["failedElevatedSteps"] = json!(2)),
            "result",
        ),
    ];
    for (name, edit, facet) in edits.drain(..) {
        let dir = tempfile::tempdir().unwrap();
        let mut case: Value = serde_json::from_str(
            &std::fs::read_to_string(source.join(format!("{name}.json"))).unwrap(),
        )
        .unwrap();
        edit(&mut case);
        std::fs::write(dir.path().join(format!("{name}.json")), case.to_string()).unwrap();
        let err = replay_install(dir.path())
            .await
            .expect_err("an edited recording must fail");
        assert!(err.contains(name) && err.contains(facet), "{err}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// The branches no recording reaches
// ---------------------------------------------------------------------------------------------------------
//
// The oracle recorded the version 2 script interpreter and the redist loop of one game. The other two installer
// branches (version 1 support commands, temp executables), the redist loop's corners and the error paths have no
// recording; each is pinned here against the argv the TypeScript builds (setup.ts line numbers in each test).

fn windows_install(roots: &Roots) -> SetupInstall {
    SetupInstall {
        platform: Some("windows".to_string()),
        language: Some("en-US".to_string()),
        install_path: Some(
            roots
                .root
                .join("Games")
                .join("Some Game")
                .to_string_lossy()
                .into_owned(),
        ),
        version: Some("1.0".to_string()),
        build_id: Some("42".to_string()),
        installed_dlcs: Some(Vec::new()),
    }
}

fn request(install: SetupInstall) -> SetupRequest {
    SetupRequest {
        app_name: APP.to_string(),
        game_info: Some(SetupGameInfo {
            title: TITLE.to_string(),
            install,
        }),
        install_info: None,
        install_redist: true,
        windows_paths: false,
    }
}

fn spawn_with(fx: &Fixture, codes: Vec<Value>) -> ScriptedSpawn {
    ScriptedSpawn {
        recorder: fx.recorder.clone(),
        codes: Mutex::new(codes.into()),
        calls: Mutex::new(Vec::new()),
    }
}

fn linux_steps(fx: &Fixture, wine_ok: bool) -> ScriptedSteps {
    ScriptedSteps {
        recorder: fx.recorder.clone(),
        roots: Roots::new(fx.roots.root.as_path()),
        engine: None,
        rust: Mutex::new(Vec::new()),
        wine: Mutex::new(Vec::new()),
        wine_ok,
        empty_wine_path: None,
        ctx: fx.ctx.clone(),
        wine_results: Mutex::new(VecDeque::new()),
    }
}

/// The statements every elevated launch carried, in order: a batch's decoded lines, or the one statement.
fn statements(spawn: &ScriptedSpawn) -> Vec<String> {
    let mut out = Vec::new();
    for (args, _) in spawn.calls.lock().unwrap().iter() {
        let statement = &args[3];
        match encoded_of(statement) {
            Some(encoded) => out.extend(decoded_script(encoded)),
            None => out.push(statement.clone()),
        }
    }
    out
}

fn step(file: &str, args: &[String], cwd: &str) -> ElevatedStep {
    ElevatedStep {
        file_path: file.to_string(),
        args: args.to_vec(),
        working_directory: Some(cwd.to_string()),
    }
}

/// The statements `steps` become: one elevated statement for a single step, an unelevated line each for a batch.
fn expected(steps: &[ElevatedStep]) -> Vec<String> {
    steps
        .iter()
        .map(|s| {
            start_process_statement(
                s,
                StartProcessOpts {
                    elevate: steps.len() == 1,
                    hidden: false,
                },
            )
        })
        .collect()
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_string()).collect()
}

fn seed_manifest(fx: &Fixture, manifest: &Value) {
    write(&fx.ctx.paths.manifests_dir.join(APP), &manifest.to_string());
}

fn seed_redist(fx: &Fixture, depots: &Value) {
    write(
        &fx.ctx.paths.gog_redist_path.join(".gogdl-redist-manifest"),
        &json!({ "depots": depots }).to_string(),
    );
}

fn windows_fixture() -> Fixture {
    fixture(
        Platform::Windows,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    )
}

fn log_lines(fx: &Fixture) -> Vec<String> {
    fx.recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, prefix, text)| format!("{level} [{prefix}] {}", fx.roots.normalise(text)))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn setup_version_1_runs_the_support_commands_of_the_install_language_and_neutral() {
    let fx = windows_fixture();
    let install = windows_install(&fx.roots);
    let home = fx.roots.root.to_string_lossy().into_owned();
    seed_manifest(
        &fx,
        &json!({
            "version": 1,
            "product": {
                "timestamp": 1_700_000_000,
                "depots": [{ "redist": "MSVC2017" }, { "other": 1 }],
                "support_commands": [
                    { "languages": ["en-US"], "gameID": "111", "executable": "setup.exe" },
                    { "languages": ["Neutral"], "gameID": "222", "executable": "x.exe" },
                    { "languages": ["Deutsch"], "gameID": "333", "executable": "no.exe" },
                ],
            },
        }),
    );
    std::fs::create_dir_all(fx.ctx.paths.gog_support_path.join(APP)).unwrap();
    let spawn = spawn_with(&fx, vec![json!(0)]);
    let steps = linux_steps(&fx, true);
    let outcome = setup(&fx.ctx, &steps, &spawn, request(install.clone()))
        .await
        .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    let support = fx.ctx.paths.gog_support_path.to_string_lossy().into_owned();
    let args = |_: &str| {
        words(&[
            "/VERYSILENT",
            &format!("/DIR={}", host_join(&home, &["Games", "Some Game"])),
            // `/ProductId=` is the language here (setup.ts 538), and the language is lower-cased (531).
            "/Language=english",
            "/LANG=english",
            "/ProductId=english",
            "/galaxyclient",
            "/buildId=1700000000",
            "/versionName=1.0",
            "/nodesktopshorctut",
            "/nodesktopshortcut",
        ])
    };
    let cwd = install.install_path.clone().unwrap();
    let want = expected(&[
        step(
            &format!("{support}/{APP}/111/setup.exe"),
            &args("111"),
            &cwd,
        ),
        step(&format!("{support}/{APP}/222/x.exe"), &args("222"), &cwd),
    ]);
    assert_eq!(statements(&spawn), want);
}

#[tokio::test(start_paused = true)]
async fn setup_temp_executables_run_for_the_game_and_its_installed_dlc_only() {
    let fx = windows_fixture();
    let mut install = windows_install(&fx.roots);
    install.language = Some("pt-BR".to_string());
    install.installed_dlcs = Some(vec!["999".to_string()]);
    let home = fx.roots.root.to_string_lossy().into_owned();
    seed_manifest(
        &fx,
        &json!({
            "version": 2,
            "dependencies": [],
            "products": [
                { "productId": APP, "temp_executable": "tmp.exe" },
                { "productId": "999", "temp_executable": "dlc.exe" },
                { "productId": "777", "temp_executable": "other.exe" },
                { "productId": "888", "temp_executable": "" },
            ],
        }),
    );
    let spawn = spawn_with(&fx, vec![json!(0)]);
    let outcome = setup(
        &fx.ctx,
        &linux_steps(&fx, true),
        &spawn,
        request(install.clone()),
    )
    .await
    .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    let support = fx.ctx.paths.gog_support_path.to_string_lossy().into_owned();
    let args = |id: &str| {
        words(&[
            "/VERYSILENT",
            &format!("/DIR={}", host_join(&home, &["Games", "Some Game"])),
            "/Language=portuguese",
            "/LANG=portuguese",
            "/lang-code=pt-BR",
            &format!("/ProductId={id}"),
            "/galaxyclient",
            "/buildId=42",
            "/versionName=1.0",
            "/nodesktopshorctut",
            "/nodesktopshortcut",
        ])
    };
    let cwd = install.install_path.clone().unwrap();
    let want = expected(&[
        step(&format!("{support}/{APP}/{APP}/tmp.exe"), &args(APP), &cwd),
        step(&format!("{support}/{APP}/999/dlc.exe"), &args("999"), &cwd),
    ]);
    assert_eq!(statements(&spawn), want);
}

#[tokio::test(start_paused = true)]
async fn setup_redist_loop_skips_a_missing_depot_and_an_empty_path_and_forces_physx_hands_free() {
    let fx = windows_fixture();
    let install = windows_install(&fx.roots);
    seed_manifest(
        &fx,
        &json!({
            "version": 2,
            "dependencies": ["MISSING", "EMPTY", "PHYSXLEGACY", "QUOTED", "GOOD", "GOOD"],
            "products": [],
        }),
    );
    seed_redist(
        &fx,
        &json!([
            { "dependencyId": "EMPTY", "readableName": "EMPTY", "executable": { "path": "", "arguments": "" } },
            { "dependencyId": "PHYSXLEGACY", "readableName": "PHYSXLEGACY", "executable": { "path": "PhysX\\PhysX.msi", "arguments": "/qn /norestart" } },
            { "dependencyId": "QUOTED", "readableName": "QUOTED", "executable": { "path": "Q\\q.exe", "arguments": "\"a b\" c" } },
            { "dependencyId": "GOOD", "readableName": "GOOD", "executable": { "path": "G\\g.exe", "arguments": "" } },
        ]),
    );
    let spawn = spawn_with(&fx, vec![json!(0)]);
    let outcome = setup(&fx.ctx, &linux_steps(&fx, true), &spawn, request(install))
        .await
        .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    let redist = fx.ctx.paths.gog_redist_path.to_string_lossy().into_owned();
    let want = expected(&[
        step(
            "msiexec",
            &words(&[
                "/i",
                &format!("{redist}/PhysX\\PhysX.msi"),
                "/qn",
                "/norestart",
                "/qb",
            ]),
            &redist,
        ),
        step(
            &format!("{redist}/Q\\q.exe"),
            &words(&["a b", "c"]),
            &redist,
        ),
        step(&format!("{redist}/G\\g.exe"), &[], &redist),
    ]);
    assert_eq!(statements(&spawn), want);
    let logs = log_lines(&fx);
    for line in [
        "warning [Gog] SETUP: Was not able to find redist data for MISSING",
        "info [Gog] SETUP: skipping redist EMPTY",
        "info [Gog] SETUP: Installing redist PHYSXLEGACY",
    ] {
        assert!(logs.contains(&line.to_string()), "{line}: {logs:?}");
    }
    let contexts: Vec<String> = fx
        .recorder
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|(_, args)| args[0]["context"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(contexts, ["GOG", "PHYSXLEGACY", "QUOTED", "GOOD", "GOG"]);
}

#[tokio::test(start_paused = true)]
async fn setup_an_open_quote_in_a_redist_stops_the_setup_but_the_queued_steps_still_run() {
    let fx = windows_fixture();
    let install = windows_install(&fx.roots);
    seed_manifest(
        &fx,
        &json!({
            "version": 2,
            "dependencies": ["QUOTED"],
            "products": [{ "productId": APP, "temp_executable": "tmp.exe" }],
        }),
    );
    seed_redist(
        &fx,
        &json!([{ "dependencyId": "QUOTED", "readableName": "QUOTED", "executable": { "path": "Q\\q.exe", "arguments": "\"a b" } }]),
    );
    // The `finally` of the TS: the step queued before the throw is still flushed, and the throw is what the call
    // answers (T-92-78: the arguments never become a shell string).
    let spawn = spawn_with(&fx, vec![json!(0)]);
    let outcome = setup(
        &fx.ctx,
        &linux_steps(&fx, true),
        &spawn,
        request(install.clone()),
    )
    .await;
    assert_eq!(outcome, Err(SetupError::Redist));
    assert_eq!(spawn.calls.lock().unwrap().len(), 1);
    // A flush that fails to start wins over the throw, as a `throw` in a `finally` does.
    let spawn = spawn_with(&fx, vec![json!("reject")]);
    let outcome = setup(&fx.ctx, &linux_steps(&fx, true), &spawn, request(install)).await;
    assert_eq!(outcome, Err(SetupError::Elevation(ElevationError::Spawn)));
}

#[tokio::test(start_paused = true)]
async fn setup_without_a_usable_language_is_the_range_error_and_names_no_text() {
    let fx = windows_fixture();
    seed_setup(&fx);
    for (language, ok) in [
        (None, false),
        (Some("e"), false),
        (Some("en_US"), false),
        (Some("abcd"), false),
        (Some("xx-XX"), true),
        (Some("EN-us"), true),
    ] {
        let mut install = windows_install(&fx.roots);
        install.language = language.map(str::to_string);
        let spawn = spawn_with(&fx, vec![json!(0)]);
        let outcome = setup(&fx.ctx, &linux_steps(&fx, true), &spawn, request(install)).await;
        assert_eq!(outcome.is_ok(), ok, "{language:?}");
        if !ok {
            assert_eq!(outcome, Err(SetupError::Language));
            assert!(spawn.calls.lock().unwrap().is_empty(), "{language:?}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn setup_asks_nothing_for_an_unknown_game_or_a_native_build() {
    let fx = windows_fixture();
    seed_setup(&fx);
    let spawn = spawn_with(&fx, Vec::new());
    let mut no_game = request(windows_install(&fx.roots));
    no_game.game_info = None;
    let steps = linux_steps(&fx, true);
    assert_eq!(
        setup(&fx.ctx, &steps, &spawn, no_game)
            .await
            .unwrap()
            .failed_elevated_steps,
        0
    );
    // `installInfo` replaces the record: a Linux one is not a Windows build.
    let mut linux = request(windows_install(&fx.roots));
    linux.install_info = Some(SetupInstall {
        platform: Some("linux".to_string()),
        ..SetupInstall::default()
    });
    assert_eq!(
        setup(&fx.ctx, &steps, &spawn, linux)
            .await
            .unwrap()
            .failed_elevated_steps,
        0
    );
    assert!(spawn.calls.lock().unwrap().is_empty());
    assert!(steps.wine.lock().unwrap().is_empty() && steps.rust.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn setup_on_linux_checks_wine_first_and_runs_through_wine() {
    let fx = fixture(
        Platform::Linux,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    seed_setup(&fx);
    let install = windows_install(&fx.roots);
    // A Wine that cannot run: the setup is skipped with the logged reason, nothing else is called.
    let spawn = spawn_with(&fx, Vec::new());
    let blocked = linux_steps(&fx, false);
    let outcome = setup(&fx.ctx, &blocked, &spawn, request(install.clone()))
        .await
        .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    assert!(blocked.wine.lock().unwrap().is_empty());
    assert!(log_lines(&fx)
        .contains(&"error [Gog] Was not possible to run setup using undefined".to_string()));
    // A Wine that can: the prefix, the two `winepath` answers, then every command through `runWineCommand`.
    let steps = linux_steps(&fx, true);
    let outcome = setup(&fx.ctx, &steps, &spawn, request(install))
        .await
        .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    let calls: Vec<String> = steps
        .wine
        .lock()
        .unwrap()
        .iter()
        .map(|c| c["call"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        calls,
        [
            "verifyWinePrefix",
            "getWinePath",
            "getWinePath",
            "runWineCommand",
            "runWineCommand",
            "runWineCommand"
        ]
    );
    assert!(
        spawn.calls.lock().unwrap().is_empty(),
        "no elevated launch off Windows"
    );
}

/// A command that ran to its exit with `code`.
fn exited(code: i32) -> WineCommandResult {
    WineCommandResult {
        code: Some(code),
        ran: true,
        ..WineCommandResult::default()
    }
}

/// Runs the Linux setup of [`setup_on_linux_checks_wine_first_and_runs_through_wine`] with the Wine commands answering
/// `results`. Returns the fixture, the answer and how many `runWineCommand` calls were made.
async fn linux_setup_with_wine_results(
    results: Vec<WineCommandResult>,
) -> (Fixture, Result<usize, SetupError>, usize) {
    let fx = fixture(
        Platform::Linux,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    seed_setup(&fx);
    let install = windows_install(&fx.roots);
    let spawn = spawn_with(&fx, Vec::new());
    let steps = linux_steps(&fx, true);
    *steps.wine_results.lock().unwrap() = results.into();
    let answer = setup(&fx.ctx, &steps, &spawn, request(install))
        .await
        .map(|outcome| outcome.failed_elevated_steps);
    let runs = steps
        .wine
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c["call"] == "runWineCommand")
        .count();
    (fx, answer, runs)
}

/// The log lines the Wine step answers and the end of the walk wrote.
fn step_lines(fx: &Fixture) -> Vec<String> {
    log_lines(fx)
        .into_iter()
        .filter(|line| line.contains("] Setup: "))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn setup_fails_when_a_wine_step_did_not_run() {
    let refused = WineCommandResult {
        stderr: "refused".to_string(),
        ..WineCommandResult::default()
    };
    let (fx, answer, runs) = linux_setup_with_wine_results(vec![refused]).await;
    assert_eq!(answer, Err(SetupError::Step));
    assert_eq!(runs, 1, "the walk stops at the refused step");
    assert_eq!(
        step_lines(&fx),
        ["warning [Gog] Setup: a Wine step did not run"]
    );
}

#[tokio::test(start_paused = true)]
async fn setup_fails_when_a_wine_step_did_not_finish() {
    let cut_short = WineCommandResult {
        ran: true,
        cancelled: true,
        ..WineCommandResult::default()
    };
    let (fx, answer, runs) = linux_setup_with_wine_results(vec![cut_short]).await;
    assert_eq!(answer, Err(SetupError::Step));
    assert_eq!(runs, 1, "the walk stops at the unfinished step");
    assert_eq!(
        step_lines(&fx),
        ["warning [Gog] Setup: a Wine step did not finish"]
    );
}

#[tokio::test(start_paused = true)]
async fn setup_goes_on_after_a_wine_step_exits_with_a_non_zero_code() {
    let (fx, answer, runs) =
        linux_setup_with_wine_results(vec![exited(0), exited(3010), exited(0)]).await;
    assert_eq!(answer, Ok(0));
    assert_eq!(runs, 3);
    assert_eq!(
        step_lines(&fx),
        [
            "warning [Gog] Setup: a Wine step exited with code 3010",
            "info [Gog] Setup: Finished"
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn wine_step_answer_reads_the_result_and_logs_no_output_or_path() {
    let fx = fixture(
        Platform::Linux,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    let with_output = |result: WineCommandResult| WineCommandResult {
        stdout: "SENTINEL-OUT /tmp/x".to_string(),
        stderr: "SENTINEL-ERR /tmp/x".to_string(),
        ..result
    };
    let before = log_lines(&fx).len();
    assert_eq!(wine_step_answer(&fx.ctx, &with_output(exited(0))), Ok(()));
    assert_eq!(log_lines(&fx).len(), before, "a clean exit writes no line");
    let not_run = WineCommandResult::default();
    let timed_out = WineCommandResult {
        ran: true,
        timed_out: true,
        ..WineCommandResult::default()
    };
    // No exit code and neither flag: it could not be spawned, or a signal ended it.
    let no_code = WineCommandResult {
        ran: true,
        ..WineCommandResult::default()
    };
    for failed in [not_run, timed_out, no_code] {
        assert_eq!(
            wine_step_answer(&fx.ctx, &with_output(failed)),
            Err(StepFailed)
        );
    }
    assert_eq!(wine_step_answer(&fx.ctx, &with_output(exited(1))), Ok(()));
    let lines = log_lines(&fx);
    assert_eq!(lines.len(), before + 4);
    for line in lines {
        for text in ["SENTINEL-OUT", "SENTINEL-ERR", "/tmp/x"] {
            assert!(!line.contains(text), "{line}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn setup_scummvm_keeps_the_host_paths() {
    let fx = fixture(
        Platform::Linux,
        true,
        Vec::new(),
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    seed_manifest(
        &fx,
        &json!({ "version": 2, "dependencies": ["ScummVM"], "products": [{ "productId": APP, "temp_executable": "tmp.exe" }] }),
    );
    let steps = linux_steps(&fx, true);
    let spawn = spawn_with(&fx, Vec::new());
    setup(&fx.ctx, &steps, &spawn, request(windows_install(&fx.roots)))
        .await
        .unwrap();
    let calls = steps.wine.lock().unwrap();
    assert!(
        calls.iter().all(|c| c["call"] != json!("getWinePath")),
        "{calls:?}"
    );
    let run = calls
        .iter()
        .find(|c| c["call"] == json!("runWineCommand"))
        .unwrap();
    assert!(run["commandParts"][1]
        .as_str()
        .unwrap()
        .starts_with("/VERYSILENT"));
    assert!(
        host_form(
            run["commandParts"][2].as_str().unwrap(),
            PATH_PLACEHOLDERS,
            HOST_WINDOWS
        )
        .starts_with("/DIR=<HOME>/Games"),
        "{run:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn setup_a_shutdown_during_the_notice_lead_raises_no_prompt() {
    let fx = windows_fixture();
    seed_setup(&fx);
    let spawn = spawn_with(&fx, vec![json!(0)]);
    // The shutdown has begun when the lead starts: nothing is launched, the step counts as one failed launch (so the
    // install is not left looking finished), and the awaiting-user pause is still released.
    fx.ctx.shutdown().token().cancel();
    let outcome = setup(
        &fx.ctx,
        &linux_steps(&fx, true),
        &spawn,
        request(windows_install(&fx.roots)),
    )
    .await
    .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 1);
    assert!(spawn.calls.lock().unwrap().is_empty());
    assert_eq!(*fx.recorder.awaiting.lock().unwrap(), [true, false]);
}

#[tokio::test(start_paused = true)]
async fn setup_try_again_runs_the_steps_again_with_one_question_and_no_new_notice() {
    let fx = fixture(
        Platform::Windows,
        true,
        vec![0],
        Arc::new(FixedClock::new(1_796_990_400_000)),
    );
    seed_setup(&fx);
    // Declined once, then Try again, then it runs.
    let spawn = spawn_with(&fx, vec![json!(1), json!(0)]);
    let outcome = setup(
        &fx.ctx,
        &linux_steps(&fx, true),
        &spawn,
        request(windows_install(&fx.roots)),
    )
    .await
    .unwrap();
    assert_eq!(outcome.failed_elevated_steps, 0);
    assert_eq!(spawn.calls.lock().unwrap().len(), 2);
    assert_eq!(fx.dialogs.asked.lock().unwrap().len(), 1);
    assert_eq!(fx.recorder.notices.lock().unwrap().len(), 1);
}

#[test]
fn setup_required_redist_list_is_sorted_deduplicated_and_skips_what_does_not_parse() {
    let fx = windows_fixture();
    // No folder: only the interpreter.
    assert_eq!(required_redist_list(&fx.ctx).unwrap(), ["ISI"]);
    let dir = &fx.ctx.paths.manifests_dir;
    write(
        &dir.join("b"),
        &json!({ "version": 2, "dependencies": ["X", "Y", "X"] }).to_string(),
    );
    write(
        &dir.join("a"),
        &json!({ "version": 1, "product": { "depots": [{ "redist": "Y" }, { "redist": "Z" }, {}] } }).to_string(),
    );
    write(&dir.join("c"), "not json");
    write(&dir.join("d"), &json!({ "version": 1 }).to_string());
    write(
        &dir.join("e"),
        &json!({ "version": 3, "dependencies": ["W"] }).to_string(),
    );
    // Sorted by name (delta `gog-required-redist-sorted-scan`): a, then b.
    assert_eq!(
        required_redist_list(&fx.ctx).unwrap(),
        ["ISI", "Y", "Z", "X"]
    );
    let logs = log_lines(&fx);
    assert_eq!(
        logs.iter()
            .filter(|l| l.contains("REDIST: Unable to parse manifest"))
            .count(),
        2,
        "{logs:?}"
    );
    assert!(logs.contains(&"error [Gog] REDIST: Unable to parse manifest c".to_string()));
}

#[test]
fn setup_redist_manifest_reads_the_five_outcomes() {
    let fx = windows_fixture();
    let path = fx.ctx.paths.gog_redist_path.join(".gogdl-redist-manifest");
    assert_eq!(read_redist_manifest(&path), RedistManifestRead::Missing);
    write(&path, "{nope");
    assert_eq!(
        read_redist_manifest(&path),
        RedistManifestRead::Unparseable { utf16_len: 5 }
    );
    write(&path, r#"{"build_id": "1"}"#);
    assert_eq!(read_redist_manifest(&path), RedistManifestRead::Malformed);
    write(
        &path,
        r#"{"build_id": "7", "HGLInstalled": ["ISI", 3, "X"], "depots": [{"dependencyId": "ISI", "executable": {"path": "p", "arguments": "a"}}, {"dependencyId": "Y"}]}"#,
    );
    let RedistManifestRead::Parsed(parsed) = read_redist_manifest(&path) else {
        panic!("not parsed");
    };
    assert_eq!(parsed.hgl_installed, Some(words(&["ISI", "X"])));
    assert_eq!(parsed.depots.len(), 2);
    assert!(parsed.depots[1].executable.is_none());
    // A directory is not a readable file.
    let dir = fx.ctx.paths.gog_redist_path.join("dir");
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_redist_manifest(&dir), RedistManifestRead::Unreadable);
}

#[tokio::test]
async fn setup_update_redist_passes_max_workers_only_when_truthy_and_honours_disable_logs() {
    for (settings, want_workers, want_disabled) in [
        (json!({}), false, false),
        (json!({ "maxWorkers": 0 }), false, false),
        (json!({ "maxWorkers": 4, "disableLogs": true }), true, true),
    ] {
        let fx = windows_fixture();
        let alt = fx.roots.root.join("gogdl-bin");
        write(&alt, "");
        let mut settings = settings.as_object().cloned().unwrap();
        settings.insert("altGogdlBin".to_string(), json!(alt.to_string_lossy()));
        write(
            &fx.roots.app_folder().join("config.json"),
            &json!({ "version": "v0", "defaultSettings": settings }).to_string(),
        );
        let runner = Arc::new(StubRunner {
            seen: Mutex::new(Vec::new()),
            error: None,
            abort: None,
        });
        let ctx = fx.ctx.clone().with_runner(runner.clone());
        let status = update_redist(
            &ctx,
            &words(&["ISI", "MSVC2017"]),
            &RunnerHost::default(),
            Arc::new(NullSink),
        )
        .await;
        assert_eq!(status, RedistStatus::Done);
        let seen = runner.seen.lock().unwrap();
        let tail: Vec<String> = seen[0].command_parts[2..]
            .iter()
            .map(|w| fx.roots.normalise(w))
            .collect();
        let mut want = words(&[
            "redist",
            "--ids",
            "ISI,MSVC2017",
            "--path",
            "<TOOLS>/redist/gog",
        ]);
        if want_workers {
            want.extend(words(&["--max-workers", "4"]));
        }
        let on_host = |words: &[String]| -> Vec<String> {
            words
                .iter()
                .map(|w| host_form(w, PATH_PLACEHOLDERS, HOST_WINDOWS))
                .collect()
        };
        assert_eq!(on_host(&tail), on_host(&want));
        assert_eq!(seen[0].log_targets[1].disabled, want_disabled);
        assert!(!seen[0].log_targets[0].disabled);
    }
}

#[tokio::test]
async fn setup_ops_decode_strictly_and_answer_fixed_text() {
    let fx = windows_fixture();
    for (op, args) in [
        (
            "gog_redist_queue_element",
            vec![json!({ "gameInfo": {}, "extra": 1 })],
        ),
        ("gog_redist_queue_element", vec![json!({})]),
        ("gog_redist_queue_element", vec![]),
        ("gog_setup", vec![json!({ "appName": APP })]),
        (
            "gog_setup",
            vec![json!({ "appName": APP, "gameInfo": 1 }), json!({})],
        ),
    ] {
        assert_eq!(
            gamelib_gog::dispatch(op, &args, &fx.ctx).await,
            Err(format!("{op}:bad-args")),
            "{op} {args:?}"
        );
    }
    // A game the library does not know, and a build that is not Windows, are `{failedElevatedSteps: 0}` and start nothing.
    let answer = gamelib_gog::dispatch(
        "gog_setup",
        &[json!({ "appName": APP, "gameInfo": null }), json!({})],
        &fx.ctx,
    )
    .await;
    assert_eq!(answer, Ok(json!({ "failedElevatedSteps": 0 })));
    let answer = gamelib_gog::dispatch(
        "gog_setup",
        &[
            json!({ "appName": APP, "gameInfo": { "title": TITLE, "install": { "platform": "osx" } }, "installRedist": false }),
            json!({}),
        ],
        &fx.ctx,
    )
    .await;
    assert_eq!(answer, Ok(json!({ "failedElevatedSteps": 0 })));
}

#[test]
fn setup_withdrawal_drops_the_record_pushes_the_game_uninstalled_and_answers_the_ts_error() {
    let fx = windows_fixture();
    let installed =
        gamelib_gog::stores::store(&fx.ctx, gamelib_gog::stores::GogStore::Installed).unwrap();
    installed
        .set(
            "installed",
            gamelib_store::json::Json::from(json!([{ "appName": APP }, { "appName": "other" }])),
        )
        .unwrap();
    let mut info = json!({
        "runner": "gog", "app_name": APP, "title": TITLE, "is_installed": true,
        "install": { "platform": "windows", "install_path": "x" },
    });
    let answer = withdraw_install_after_setup_failure(&fx.ctx, APP, &mut info, 1);
    assert_eq!(
        answer,
        json!({ "status": "error", "error": "GOG setup did not run (the elevated launch failed or its Windows permission prompt was declined)" })
    );
    assert_eq!(
        installed.get("installed").unwrap().to_value(),
        json!([{ "appName": "other" }])
    );
    assert_eq!(info["is_installed"], json!(false));
    assert_eq!(info["install"], json!({ "is_dlc": false }));
    let frames = fx.recorder.frames.lock().unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].0, "pushGameToLibrary");
    assert_eq!(frames[0].1, vec![info.clone()]);
    drop(frames);
    assert!(log_lines(&fx).contains(&format!(
        "warning [Gog] GOG setup did not run for {TITLE} failedLaunches=1 so it is not marked installed; its downloaded files were left in place"
    )));
}

#[test]
fn setup_notices_say_the_shipped_english_and_a_headless_run_logs_the_reason() {
    for (announce, what, key) in [
        (
            gamelib_gog::setup::announce_setup_elevation as fn(&GogCtx, &str) -> bool,
            "Setup",
            "gamelib:notify.gog.setupElevation",
        ),
        (
            gamelib_gog::setup::announce_uninstall_elevation,
            "Uninstall",
            "gamelib:notify.gog.uninstallElevation",
        ),
        (
            gamelib_gog::setup::announce_dlc_removal_elevation,
            "DLC removal",
            "gamelib:notify.gog.dlcRemovalElevation",
        ),
    ] {
        let fx = windows_fixture();
        assert!(announce(&fx.ctx, "A <b>Game</b> & Co"));
        let notices = fx.recorder.notices.lock().unwrap().clone();
        // The title is placed as it is, never HTML-escaped: it is shown in an OS notification.
        assert_eq!(
            notices,
            vec![(
                english(&format!("{key}.title")),
                english(&format!("{key}.body")).replace(TITLE, "A <b>Game</b> & Co"),
            )]
        );
        let headless = fixture(
            Platform::Windows,
            false,
            Vec::new(),
            Arc::new(FixedClock::new(1)),
        );
        assert!(!announce(&headless.ctx, "A"));
        assert_eq!(
            log_lines(&headless),
            [format!(
                "warning [Gog] {what} permission notice was not shown: notification failed"
            )]
        );
    }
}

/// G-92.2-2: an empty Windows path is winepath having failed, for the support folder and for the game folder alike. The
/// setup stops there; it does not run a step with the empty path and count it done.
#[tokio::test]
async fn an_empty_wine_path_fails_the_setup_before_any_wine_command() {
    for part in [APP, "Some Game"] {
        let fx = fixture(
            Platform::Mac,
            false,
            Vec::new(),
            Arc::new(FixedClock::new(1_796_990_400_000)),
        );
        seed_setup(&fx);
        let spawn = spawn_with(&fx, Vec::new());
        let mut steps = linux_steps(&fx, true);
        steps.empty_wine_path = Some(part);

        let outcome = setup_in_launch(
            &fx.ctx,
            &steps,
            &spawn,
            request(windows_install(&fx.roots)),
            &json!({}),
        )
        .await;

        assert_eq!(outcome, Err(SetupError::Step), "{part}");
        let calls = steps.wine.lock().unwrap();
        assert!(
            calls.iter().all(|call| call["call"] != "runWineCommand"),
            "{part}: {calls:?}"
        );
    }
}
