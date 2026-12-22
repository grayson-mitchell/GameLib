//! The rig the nile `launch` and `hooks` golden replays share (92.2-19): a disposable profile under a canonical temp root with
//! the game seeded the way the TS rig seeded it (nile's `library.json` and `installed.json`), the engine, known-fix, wine and
//! information contexts around it, recorders for everything the crate sends out (the log, the renderer, the UI), a scripted
//! `NileRunner` that spawns nothing and scripted launcher steps that answer what the TS rig's launcher answered. Nothing is
//! spawned and nothing leaves the process.
//!
//! The golden's `<HOME>`, `<CONFIG>`, `<BIN>/<ARCH>` and `<TOOLS>` are real directories of the profile while a case runs and the
//! placeholders again in what is compared.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    app_name_from_command_parts, note_handler_verdict, ExecResult, RunnerCallArgs, RunnerHost,
    SpawnClassArg,
};
use gamelib_launch::runner::error_handler::HandlerVerdict;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::launch::steps::{
    CommandOutput, GameLogWriter, GamelibLaunchSteps, LaunchError, LaunchHosts, LaunchSteps,
    PrepareResult, SeamFuture, WineHelperRun, WinePrepareResult,
};
use gamelib_nile::launch::{LaunchSource, WineScope};
use gamelib_nile::runner::NileRunner;
use gamelib_nile::testing::{
    golden_dir, host_form_value, list_transcript_ids, load_transcript_named, HOST_WINDOWS,
};
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

pub const APP: &str = "amzn1.adg.product.oracle0001";

/// The path tokens the `launch` and `hooks` goldens write where a real root stood in the recording.
pub const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<ARCH>", "<TOOLS>"];

// ---------------------------------------------------------------------------------------------------------
// Roots and placeholders
// ---------------------------------------------------------------------------------------------------------

/// `process.arch` of this build, the segment under `bin/`.
fn node_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "ia32"
    } else {
        "other"
    }
}

/// The profile a case runs in and the placeholders the recording writes for its folders.
#[derive(Clone)]
pub struct Roots {
    pub root: PathBuf,
    pub home: PathBuf,
    pub config: PathBuf,
    pub bin: PathBuf,
    pub tools: PathBuf,
}

impl Roots {
    fn pairs(&self) -> Vec<(String, &'static str)> {
        let mut pairs = vec![
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.bin.to_string_lossy().into_owned(), "<BIN>"),
            (self.tools.to_string_lossy().into_owned(), "<TOOLS>"),
            (self.home.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| std::cmp::Reverse(real.len()));
        pairs
    }

    /// What the replay recorded, in the golden's words.
    pub fn normalise(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (real, placeholder) in self.pairs() {
            out = out.replace(real.as_str(), placeholder);
            out = out.replace(&real.replace('/', "\\"), placeholder);
        }
        // A Windows host joins `<BIN>\x64\...` (path.join on the host, as the TS did); `same_on_host` slashes the tail.
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
            .replace(&format!("<BIN>\\{}", node_arch()), "<BIN>\\<ARCH>")
    }

    /// A golden's text with its placeholders made real.
    pub fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home.to_string_lossy())
            .replace("<TOOLS>", &self.tools.to_string_lossy())
            .replace("<CONFIG>", &self.config.to_string_lossy())
    }

    pub fn normalise_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.normalise(text))
    }

    pub fn expand_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.expand(text))
    }
}

/// `value` with every string run through `map`.
pub fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(map(text)),
        Value::Array(items) => Value::Array(items.iter().map(|v| map_strings(v, map)).collect()),
        Value::Object(members) => Value::Object(
            members
                .iter()
                .map(|(k, v)| (k.clone(), map_strings(v, map)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether the Rust side and the recording agree once both are in the host's path form (D-15): the recordings are posix
/// runs replayed on every host, and on a Windows host the crate joins with `\` where the recording has `/` after a placeholder.
/// On macOS and Linux this is the identity, so those legs stay byte-exact.
pub fn same_on_host(got: &Value, want: &Value) -> bool {
    host_form_value(got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(want, PATH_PLACEHOLDERS, HOST_WINDOWS)
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn platform_of(golden: &Value) -> Result<Platform, String> {
    match golden["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("win32") => Ok(Platform::Windows),
        Some("linux") => Ok(Platform::Linux),
        other => Err(format!("a platform of {other:?}")),
    }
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

/// Writes the bundled nile the resolver looks for, for `platform` under `public/bin/<arch>`.
fn write_bundled_nile(public: &Path, platform: Platform) {
    let mut dir = public.join("bin").join(node_arch());
    let file = match platform {
        Platform::Mac => {
            dir = dir.join("darwin").join("nile");
            "nile"
        }
        Platform::Linux => {
            dir = dir.join("linux");
            "nile"
        }
        Platform::Windows => {
            dir = dir.join("win32");
            "nile.exe"
        }
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), b"").unwrap();
}

// ---------------------------------------------------------------------------------------------------------
// The recorders
// ---------------------------------------------------------------------------------------------------------

/// Everything the replay records, in the shape the TypeScript recorded it (paths still real).
#[derive(Default)]
pub struct Recorded {
    pub timeline: Mutex<Vec<String>>,
    /// The general log: `{ step, level, prefix, text }`, `step` the timeline length at the write.
    pub logs: Mutex<Vec<Value>>,
    pub writer_lines: Mutex<Vec<Value>>,
    pub status_updates: Mutex<Vec<Value>>,
    pub dialogs: Mutex<Vec<Value>>,
    /// Every frame sent to the renderer that is not a status update: `{ channel, args }` (the TS `bus`).
    pub bus: Mutex<Vec<Value>>,
}

impl Recorded {
    pub fn event(&self, text: impl Into<String>) {
        self.timeline.lock().unwrap().push(text.into());
    }

    pub fn clear(&self) {
        self.timeline.lock().unwrap().clear();
        self.logs.lock().unwrap().clear();
        self.writer_lines.lock().unwrap().clear();
        self.status_updates.lock().unwrap().clear();
        self.dialogs.lock().unwrap().clear();
        self.bus.lock().unwrap().clear();
    }
}

pub fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

pub fn level_label(level: Level) -> &'static str {
    match level {
        Level::Debug => "DEBUG",
        Level::Info => "INFO",
        Level::Warning => "WARNING",
        Level::Error => "ERROR",
    }
}

fn game_target_value(target: &gamelib_core::paths::LogTarget) -> Value {
    match target {
        gamelib_core::paths::LogTarget::Game {
            app_name,
            runner,
            kind,
        } => json!({
            "kind": "game",
            "appName": app_name,
            "runner": runner.as_str(),
            "type": kind.as_str(),
        }),
        other => json!({ "kind": format!("{other:?}") }),
    }
}

impl LaunchLogSink for Recorded {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            if !matches!(batch.target, gamelib_core::paths::LogTarget::Game { .. }) {
                continue;
            }
            let target = game_target_value(&batch.target);
            for entry in batch.entries {
                match entry {
                    Entry::Line {
                        level, prefix, msg, ..
                    } => {
                        self.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "level": level_label(level),
                            "prefix": prefix.as_str(),
                            "text": msg,
                        }));
                        self.event(format!(
                            "writer {} {}",
                            level_label(level),
                            msg.split('\n').next().unwrap_or_default()
                        ));
                    }
                    Entry::Raw(raw) => {
                        self.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "raw": raw,
                        }));
                        self.event("writer raw");
                    }
                }
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        let step = self.timeline.lock().unwrap().len();
        self.logs.lock().unwrap().push(json!({
            "step": step,
            "level": level_name(level),
            "prefix": prefix.as_str(),
            "text": msg,
        }));
    }
}

impl FrontendEmitter for Recorded {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        if channel == "gameStatusUpdate" {
            let update = args.first().cloned().unwrap_or(Value::Null);
            self.event(format!(
                "frontend gameStatusUpdate {}",
                update["status"].as_str().unwrap_or_default()
            ));
            self.status_updates.lock().unwrap().push(update);
        } else {
            self.bus
                .lock()
                .unwrap()
                .push(json!({ "channel": channel, "args": args }));
        }
    }
}

impl EngineUi for Recorded {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, title: &str, body: &str, kind: &str, _ack_id: &str) -> bool {
        let mut dialog = json!({ "title": title, "type": kind });
        if !body.is_empty() {
            dialog["message"] = json!(body);
        }
        self.dialogs.lock().unwrap().push(dialog);
        self.event(format!("frontend showDialog {title}"));
        true
    }

    fn raise_main_window(&self) {
        self.event("appState.raiseMainWindowForInAppDialog");
    }

    fn send_shell_frame(&self, _channel: &str, _args: Vec<Value>) {}
}

// ---------------------------------------------------------------------------------------------------------
// The step records and the scripted runner
// ---------------------------------------------------------------------------------------------------------

/// Everything the scripted steps and runner recorded, in the shape the TypeScript recorded it (paths still real).
#[derive(Default)]
pub struct StepRecords {
    pub launcher_calls: Mutex<Vec<Value>>,
    pub rust: Mutex<Vec<Value>>,
    pub wine_commands: Mutex<Vec<Value>>,
    pub spawn_async: Mutex<Vec<Value>>,
    pub runner_calls: Mutex<Vec<Value>>,
    pub delivered: Mutex<Vec<Value>>,
    pub setting_writes: Mutex<Vec<Value>>,
    /// The spawn class of each runner call, as the crate asked for it.
    pub spawn_classes: Mutex<Vec<SpawnClassArg>>,
}

/// `value` without its null members (`logTargets` in the golden carry none).
pub fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// The golden's shape of one runner call (what the caller added: the runner's own log target is the call's, not compared).
pub fn call_value(args: &RunnerCallArgs) -> Value {
    let own: Vec<Value> = args
        .log_targets
        .iter()
        .filter_map(|t| serde_json::to_value(t).ok())
        .filter(|t| t["target"]["kind"] != json!("runner"))
        .map(without_nulls)
        .collect();
    let mut call = json!({
        "commandParts": args.command_parts,
        "runner": {
            "name": args.runner.name.as_str(),
            "bin": args.runner.bin,
            "dir": args.runner.dir,
            "logPrefix": args.runner.log_prefix,
        },
        "logTargets": own,
        "env": args.env.0,
        "wrappers": args.wrappers,
    });
    if let Some(prefix) = &args.log_message_prefix {
        call["logMessagePrefix"] = json!(prefix);
    }
    if let Some(id) = &args.abort_id {
        call["abortId"] = json!(id);
    }
    if args.spawn_class == SpawnClassArg::Game {
        call["spawnClass"] = json!("game");
    }
    call
}

/// A [`NileRunner`] that records the call it is handed and answers the case's scripted reply: a `result` reply is the
/// `ExecResult` the recording holds, a `transcript` reply is the committed capture it names, ended the way the TS scripted
/// transport ended it (a code or a signal is the run's `error`, `Process exited with code N` or `Process terminated with signal
/// S`).
pub struct ScriptedRunner {
    case: Value,
    recorded: Arc<Recorded>,
    records: Arc<StepRecords>,
    /// The launch context `call_runner` would note a run's handler verdict on.
    launch: Arc<LaunchCtx>,
    /// What the error handler "did" with the game's run: noted before the run answers, under the abort id the call
    /// names, as `call_runner` notes it. `None` notes nothing.
    pub verdict: Mutex<Option<HandlerVerdict>>,
}

/// The `ExecResult` the case's scripted reply stands for.
pub fn reply_of(case: &Value) -> Result<ExecResult, String> {
    let reply = case["reply"]
        .as_array()
        .and_then(|list| list.first())
        .cloned()
        .unwrap_or(Value::Null);
    if reply["result"].is_object() {
        let result = &reply["result"];
        return Ok(ExecResult {
            stdout: result["stdout"].as_str().unwrap_or_default().to_string(),
            stderr: result["stderr"].as_str().unwrap_or_default().to_string(),
            full_command: String::new(),
            error: result["error"].as_str().map(str::to_string),
            abort: result["abort"].as_bool(),
        });
    }
    // A committed capture is named by its case id; one built in the oracle carries its id and meta.
    let id = reply["transcript"]
        .as_str()
        .or_else(|| reply["transcript"]["caseId"].as_str())
        .ok_or("the reply has neither a result nor a transcript")?;
    if !list_transcript_ids().iter().any(|known| known == id) {
        // A transcript built in the oracle (labelled synthetic) is not a committed capture: only its exit is the reply.
        return exit_result(&reply["transcript"]["meta"]["exit"], "", "");
    }
    let transcript = load_transcript_named(id);
    let text = |pipe| {
        transcript
            .pipe_text(pipe)
            .trim_matches(gamelib_log::format::is_js_space)
            .to_string()
    };
    exit_result(
        &transcript.meta["exit"],
        &text(gamelib_core::process::Pipe::Stdout),
        &text(gamelib_core::process::Pipe::Stderr),
    )
}

/// The run's `ExecResult` from a transcript's `exit` (`{ code, signal }`). A missing or malformed `exit` is an error, never a
/// success: a truncated transcript must not replay as an exit 0 (92.2 review WR-12). A failed run carries no stdout, as the
/// shell's runner answers it (`classify_failure`; the TS scripted runner's twin, WR-08).
fn exit_result(exit: &Value, stdout: &str, stderr: &str) -> Result<ExecResult, String> {
    let fields = exit
        .as_object()
        .ok_or("the transcript's meta has no `exit` object")?;
    let (Some(code), Some(signal)) = (fields.get("code"), fields.get("signal")) else {
        return Err("the transcript's `exit` lacks `code` or `signal`".to_string());
    };
    if !(code.is_null() || code.is_i64()) || !(signal.is_null() || signal.is_string()) {
        return Err(format!("the transcript's `exit` is malformed: {exit}"));
    }
    if code.is_null() && signal.is_null() {
        return Err("the transcript's `exit` names neither a code nor a signal".to_string());
    }
    let outcome = if let Some(signal) = signal.as_str() {
        Some(format!("Process terminated with signal {signal}"))
    } else {
        code.as_i64()
            .filter(|code| *code != 0)
            .map(|code| format!("Process exited with code {code}"))
    };
    Ok(match outcome {
        Some(message) => ExecResult {
            stdout: String::new(),
            stderr: message.clone(),
            full_command: String::new(),
            error: Some(message),
            abort: None,
        },
        None => ExecResult {
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
            full_command: String::new(),
            error: None,
            abort: None,
        },
    })
}

impl NileRunner for ScriptedRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            self.recorded.event(format!(
                "runner {}",
                args.command_parts
                    .first()
                    .map_or("undefined".to_string(), Clone::clone)
            ));
            self.records
                .runner_calls
                .lock()
                .unwrap()
                .push(call_value(&args));
            self.records
                .spawn_classes
                .lock()
                .unwrap()
                .push(args.spawn_class);
            if let Some(verdict) = *self.verdict.lock().unwrap() {
                let key = args
                    .abort_id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| {
                        app_name_from_command_parts(&args.command_parts, RunnerName::Nile)
                    });
                note_handler_verdict(&self.launch, &key, verdict);
            }
            // The launch does not observe, so nothing is delivered to its stream.
            self.records.delivered.lock().unwrap().push(json!([]));
            // A reply that cannot be read (no result, a transcript with no usable `exit`) stops the replay: it is never turned
            // into a run's answer that a case could match (WR-12).
            reply_of(&self.case)
                .unwrap_or_else(|text| panic!("the case's reply cannot be replayed: {text}"))
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------------------

pub struct World {
    pub ctx: NileCtx,
    pub recorded: Arc<Recorded>,
    pub records: Arc<StepRecords>,
    pub roots: Roots,
    pub platform: Platform,
    pub shutdown: Shutdown,
    pub input: Value,
    pub host: RunnerHost,
    pub steps: Arc<ScriptedSteps>,
    pub runner: Arc<ScriptedRunner>,
    _tmp: tempfile::TempDir,
}

/// nile's `library.json` entry and `installed.json` record of the seeded game, as the TS rig wrote them.
fn seed_game(ctx: &NileCtx, roots: &Roots, game: &Value) -> Result<(), String> {
    let app = game["appName"].as_str().unwrap_or(APP);
    let title = game["title"].as_str().unwrap_or("Oracle App");
    let install_path = roots.home.join("Games").join(title);
    let entry = json!({
        "id": app,
        "product": {
            "id": app,
            "title": title,
            "productDetail": {
                "iconUrl": "https://example.invalid/icon.png",
                "details": {
                    "backgroundUrl1": "",
                    "backgroundUrl2": "",
                    "developer": "Synthetic Dev",
                    "esrbRatins": "",
                    "gameModes": [],
                    "genres": ["Synthetic"],
                    "keywords": [],
                    "legacyProductIds": [],
                    "logoUrl": "",
                    "otherDevelopers": [],
                    "pegiRating": "",
                    "pgCrownImageUrl": "",
                    "publisher": "Synthetic Pub",
                    "releaseDate": "2020-01-01",
                    "screenshots": [],
                    "shortDescription": "A synthetic game",
                    "trailerImageUrl": "",
                    "uskRating": "",
                    "videos": [],
                    "websites": { "official": null, "steam": null, "support": null, "gog": null }
                }
            }
        }
    });
    let installed = if game["installed"].as_bool() == Some(false) {
        json!([])
    } else {
        json!([{
            "id": app,
            "version": "1.0.0",
            "path": if game["installPath"].as_bool() == Some(false) {
                String::new()
            } else {
                install_path.to_string_lossy().into_owned()
            },
            "size": 1024,
        }])
    };
    write(&ctx.paths.library_json, &json!([entry]).to_string());
    write(&ctx.paths.installed_json, &installed.to_string());
    std::fs::create_dir_all(&install_path).map_err(|e| e.to_string())?;
    gamelib_nile::library::load::refresh_installed(ctx);
    Ok(())
}

/// Builds the world of one case: a fake profile, the contexts around it, the seeded game and the recorders. Seeding is not
/// part of the case, so the recorders are cleared at the end of it.
pub fn build_world(name: &str, golden: &Value) -> Result<World, String> {
    build_world_on_clock(name, golden, Arc::new(SystemClock))
}

/// [`build_world`] with the engine reading `clock`, for a test that fixes how long a run took.
pub fn build_world_on_clock(
    name: &str,
    golden: &Value,
    clock: Arc<dyn Clock>,
) -> Result<World, String> {
    let input = golden["input"].clone();
    let platform = platform_of(golden).map_err(|e| format!("{name}: {e}"))?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = tmp.path().canonicalize().map_err(|e| e.to_string())?;
    let home = root.join("home");
    let app_folder = root.join("app");
    let public = root.join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    let tools = root.join("tools");
    for dir in [&home, &app_folder, &public, &user_data, &tools] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_nile(&public, platform);

    // The global settings the case set.
    let mut defaults = serde_json::Map::new();
    if let Some(settings) = input["settings"].as_object() {
        defaults.extend(settings.clone());
    }
    write(
        &app_folder.join("config.json"),
        &json!({ "version": "v0", "defaultSettings": defaults }).to_string(),
    );

    let recorded = Arc::new(Recorded::default());
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock,
            engine_platform(platform),
            EnginePaths {
                app_folder: app_folder.clone(),
                user_data: user_data.clone(),
                tools_path: tools.clone(),
                user_home: home.clone(),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true)
        .with_emitter(recorded.clone())
        .with_ui(recorded.clone()),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), tools.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: app_folder.clone(),
            user_data: user_data.clone(),
            temp: root.join("temp"),
            public_dir: Some(public.clone()),
        },
        "0.11.0".to_string(),
        shutdown.clone(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch =
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorded.clone()));

    let paths = NilePaths::derive(&app_folder, &user_data, &tools);
    let roots = Roots {
        root: root.clone(),
        home: home.clone(),
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
        tools: tools.clone(),
    };
    let records = Arc::new(StepRecords::default());
    let runner = Arc::new(ScriptedRunner {
        case: roots.expand_value(golden),
        recorded: recorded.clone(),
        records: records.clone(),
        launch: launch.clone(),
        verdict: Mutex::new(None),
    });
    let ctx = NileCtx::new(launch, paths, platform).with_runner(runner.clone());

    // The game the case started with, and the umu runner (`defaultUmuPath`) when the case has one.
    seed_game(&ctx, &roots, &input["game"])?;
    if input["umuInstalled"].as_bool() == Some(true) {
        write(&tools.join("runtimes/umu/umu_run.py"), "#!/bin/sh\n");
    }

    // The process the case ran under: a quiet environment.
    let empty_bin = root.join("empty-bin");
    std::fs::create_dir_all(&empty_bin).map_err(|e| e.to_string())?;
    let mut env = BTreeMap::new();
    env.insert("PATH".to_string(), empty_bin.to_string_lossy().into_owned());
    let host = RunnerHost {
        env: env.clone(),
        path: empty_bin.to_string_lossy().into_owned(),
    };
    let hosts = LaunchHosts {
        runner: host.clone(),
        prepare: serde_json::from_value(json!({ "wine": { "env": env } }))
            .map_err(|e| e.to_string())?,
        ..LaunchHosts::default()
    };
    let steps = Arc::new(ScriptedSteps {
        real: GamelibLaunchSteps::new(ctx.clone(), hosts),
        input: roots.expand_value(&input),
        case: name.to_string(),
        orders: ordered_env_answers(name),
        records: records.clone(),
        recorded: recorded.clone(),
    });
    // Seeding is not part of the case.
    recorded.clear();
    Ok(World {
        ctx,
        recorded,
        records,
        roots,
        platform,
        shutdown,
        input,
        host,
        steps,
        runner,
        _tmp: tmp,
    })
}

// ---------------------------------------------------------------------------------------------------------
// The scripted steps
// ---------------------------------------------------------------------------------------------------------

/// A launcher answer read with its keys in file order (a JS object keeps its insertion order, which the env merge shows).
#[derive(Debug, Clone, PartialEq)]
struct OrderedObject(Vec<(String, Value)>);

impl<'de> serde::Deserialize<'de> for OrderedObject {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> serde::de::Visitor<'de> for Entries {
            type Value = OrderedObject;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<OrderedObject, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry::<String, Value>()? {
                    entries.push(entry);
                }
                Ok(OrderedObject(entries))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Answer {
    Map(OrderedObject),
    Other(Value),
}

#[derive(serde::Deserialize)]
struct OnlyLauncher {
    #[serde(default)]
    launcher: BTreeMap<String, Answer>,
}

#[derive(serde::Deserialize)]
struct OnlyInput {
    input: OnlyLauncher,
}

/// The `envVars` of a wine prepare answer, read in file order.
#[derive(serde::Deserialize)]
struct WineAnswer {
    #[serde(rename = "envVars", default)]
    env_vars: Option<OrderedObject>,
}

#[derive(serde::Deserialize)]
struct OnlyWineLauncher {
    #[serde(rename = "prepareWineLaunch", default)]
    prepare_wine_launch: Option<WineAnswer>,
}

#[derive(serde::Deserialize)]
struct OnlyWine {
    input: OnlyWineInput,
}

#[derive(serde::Deserialize)]
struct OnlyWineInput {
    #[serde(default)]
    launcher: Option<OnlyWineLauncher>,
}

/// The env answers of a case's launcher steps in the order the file lists their keys.
fn ordered_env_answers(name: &str) -> BTreeMap<String, Vec<(String, String)>> {
    let family = if golden_dir("launch").join(format!("{name}.json")).exists() {
        "launch"
    } else {
        "hooks"
    };
    let path = golden_dir(family).join(format!("{name}.json"));
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<OnlyInput>(&text) else {
        return BTreeMap::new();
    };
    let mut orders: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    if let Some(wine) = serde_json::from_str::<OnlyWine>(&text)
        .ok()
        .and_then(|w| w.input.launcher)
        .and_then(|l| l.prepare_wine_launch)
        .and_then(|a| a.env_vars)
    {
        orders.insert(
            "prepareWineLaunch.envVars".to_string(),
            wine.0
                .into_iter()
                .map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string()))
                .collect(),
        );
    }
    orders.extend(
        parsed
            .input
            .launcher
            .into_iter()
            .filter_map(|(step, answer)| match answer {
                Answer::Map(pairs) => Some((
                    step,
                    pairs
                        .0
                        .into_iter()
                        .map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string()))
                        .collect(),
                )),
                Answer::Other(_) => None,
            }),
    );
    orders
}

/// The launcher steps of a case: they answer what the TS rig's launcher answered and record each call in the TS shape.
pub struct ScriptedSteps {
    real: GamelibLaunchSteps,
    input: Value,
    case: String,
    orders: BTreeMap<String, Vec<(String, String)>>,
    pub records: Arc<StepRecords>,
    recorded: Arc<Recorded>,
}

impl ScriptedSteps {
    fn answer(&self, step: &str) -> Value {
        self.input["launcher"]
            .get(step)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The step's recorded call, and the throw the case scripted for it.
    fn call(&self, step: &str, args: Value) -> Result<(), LaunchError> {
        self.recorded.event(format!("launcher.{step}"));
        self.records
            .launcher_calls
            .lock()
            .unwrap()
            .push(json!({ "step": step, "args": args }));
        match self.input["launcher"]["throws"][step].as_str() {
            Some(text) => Err(LaunchError::new(format!("Error: {text}"))),
            None => Ok(()),
        }
    }

    fn rust(&self, channel: &str, args: Value) {
        self.recorded.event(format!("rust {channel}"));
        self.records
            .rust
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "args": [args] }));
    }

    fn env_answer(&self, step: &str) -> Vec<(String, String)> {
        self.orders.get(step).cloned().unwrap_or_default()
    }
}

impl LaunchSteps for ScriptedSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.input["gameSettings"].clone()
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Result<Value, LaunchError> {
        self.rust(
            "engine_launch_settings_get",
            json!({ "key": key, "stored": stored }),
        );
        // The channel the case scripted answers a malformed value: the TS launch threw on it.
        let scripted = &self.input["channels"]["engine_launch_settings_get"];
        if scripted["answer"].is_string() {
            return Err(LaunchError::new(
                "Error: engine_launch_settings_get: the answer is not an object",
            ));
        }
        // The settings the engine registry overlays on the stored ones (`{ ...stored, ...overlay }`).
        let mut settings = stored.clone();
        if let (Some(target), Some(overlay)) = (
            settings.as_object_mut(),
            self.input["engineOverlay"].as_object(),
        ) {
            for (key, value) in overlay {
                target.insert(key.clone(), value.clone());
            }
        }
        Ok(settings)
    }

    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>> {
        Box::pin(async move {
            self.call(
                "prepareLaunch",
                json!({
                    "gameSettings": settings,
                    "logWriter": log.target_value(),
                    "gameInfo": game_info,
                }),
            )?;
            let answer = self.answer("prepareLaunch");
            Ok(PrepareResult {
                success: answer["success"].as_bool().unwrap_or(true),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                mango_hud_command: None,
                game_mode_bin: None,
                game_scope_command: None,
            })
        })
    }

    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            self.call(
                "setupWrapperEnvVars",
                json!({ "wrapperEnv": { "appName": app_name, "appRunner": "nile" } }),
            )?;
            Ok(self.env_answer("setupWrapperEnvVars"))
        })
    }

    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "gameSettings": settings });
            if let Some(path) = install_path {
                args["installPath"] = json!(path);
            }
            self.call("setupEnvVars", args)?;
            Ok(self.env_answer("setupEnvVars"))
        })
    }

    fn known_fix_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            self.call(
                "getKnownFixesEnvVariables",
                json!({ "appName": app_name, "runner": "nile" }),
            )?;
            Ok(self.env_answer("getKnownFixesEnvVariables"))
        })
    }

    fn wrappers<'a>(
        &'a self,
        settings: &'a Value,
        _mango_hud_command: Option<&'a [String]>,
        _game_mode_bin: Option<&'a str>,
        _game_scope_command: Option<&'a [String]>,
    ) -> SeamFuture<'a, Result<Vec<String>, LaunchError>> {
        Box::pin(async move {
            self.call("setupWrappers", json!({ "gameSettings": settings }))?;
            Ok(self
                .answer("setupWrappers")
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a GameLogWriter,
    ) -> SeamFuture<'a, Result<WinePrepareResult, LaunchError>> {
        Box::pin(async move {
            self.call(
                "prepareWineLaunch",
                json!({
                    "game": { "appName": app_name, "runner": "nile" },
                    "logWriter": log.target_value(),
                }),
            )?;
            let answer = self.answer("prepareWineLaunch");
            Ok(WinePrepareResult {
                success: answer["success"].as_bool().unwrap_or(true),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                env_vars: self.env_answer_of(&answer),
            })
        })
    }

    fn umu_supported(&self, settings: &Value) -> bool {
        self.real.umu_supported(settings)
    }

    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>> {
        Box::pin(async move {
            self.rust(
                "info_umu_get",
                json!({ "appName": app_name, "runner": "nile" }),
            );
            let umu = &self.input["umuId"];
            if let Some(text) = umu["rejects"].as_str() {
                return Err(LaunchError::new(format!("Error: {text}")));
            }
            Ok(umu["id"].as_str().map(str::to_string))
        })
    }

    fn wine_flags(&self, settings: &Value, wrapper: &str) -> Result<Vec<String>, LaunchError> {
        self.real.wine_flags(settings, wrapper)
    }

    fn known_fix_launch_overrides<'a>(
        &'a self,
        app_name: &'a str,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Value, LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "appName": app_name, "runner": "nile" });
            if let Some(path) = install_path {
                args["installPath"] = json!(path);
            }
            self.rust("knownfix_launch_overrides", args);
            let fix = &self.input["knownFix"];
            if let Some(text) = fix["rejects"].as_str() {
                return Err(LaunchError::new(format!("Error: {text}")));
            }
            Ok(fix
                .get("value")
                .cloned()
                .unwrap_or_else(|| json!({ "launchArgs": [], "exeOverride": null })))
        })
    }

    fn run_wine_helper<'a>(
        &'a self,
        run: WineHelperRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded
                .event(format!("wine {}", run.command_parts.join(" ")));
            self.records.wine_commands.lock().unwrap().push(json!({
                "gameSettings": run.settings,
                "commandParts": run.command_parts,
                "wait": true,
                "protonVerb": run.proton_verb,
            }));
            Ok(CommandOutput::default())
        })
    }

    fn tracked_kill<'a>(
        &'a self,
        runner: &'a str,
        key: &'a str,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.rust(
                "launch_tracked_kill",
                json!({ "runner": runner, "key": key }),
            );
            match self.input["channels"]["launch_tracked_kill"]["throws"].as_str() {
                Some(text) => Err(format!("Error: {text}")),
                None => Ok(()),
            }
        })
    }

    fn spawn_wineserver<'a>(
        &'a self,
        bin: &'a str,
        wine_prefix: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded.event(format!("spawnAsync {bin}"));
            self.records.spawn_async.lock().unwrap().push(json!({
                "bin": bin,
                "args": ["-k"],
                "opts": { "env": { "WINEPREFIX": wine_prefix }, "timeout": 15000 },
            }));
            Ok(CommandOutput::default())
        })
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        _bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            self.recorded
                .event(format!("killBottleWineServerWith {wineserver}"));
            true
        })
    }
}

impl ScriptedSteps {
    /// The env a wine prepare answer carries, in the file's key order (the `prepareWineLaunch` answer's `envVars`).
    fn env_answer_of(&self, answer: &Value) -> Vec<(String, String)> {
        self.orders
            .get("prepareWineLaunch.envVars")
            .cloned()
            .unwrap_or_else(|| {
                answer["envVars"]
                    .as_object()
                    .map(|map| {
                        map.iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The hooks source
// ---------------------------------------------------------------------------------------------------------

/// What the shell hands `NileHooks`, over a case's world: its context, the process hosts, the scripted steps, `isCLINoGui`, and
/// the settings sink (which records the writes, global first).
pub struct RigSource {
    pub ctx: Arc<NileCtx>,
    pub steps: Arc<ScriptedSteps>,
    pub cli_no_gui: bool,
    pub host: RunnerHost,
    recorded: Arc<Recorded>,
    records: Arc<StepRecords>,
}

impl World {
    pub fn source(&self, cli_no_gui: bool) -> RigSource {
        RigSource {
            ctx: Arc::new(self.ctx.clone()),
            steps: self.steps.clone(),
            cli_no_gui,
            host: self.host.clone(),
            recorded: self.recorded.clone(),
            records: self.records.clone(),
        }
    }
}

impl LaunchSource for RigSource {
    fn ctx(&self) -> Option<Arc<NileCtx>> {
        Some(self.ctx.clone())
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: self.host.clone(),
            ..LaunchHosts::default()
        }
    }

    fn cli_no_gui(&self) -> bool {
        self.cli_no_gui
    }

    fn steps(&self, _ctx: &Arc<NileCtx>, _hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        self.steps.clone()
    }

    fn set_wine_version(
        &self,
        scope: WineScope<'_>,
        value: &Value,
    ) -> Result<(), gamelib_launch::hooks::HookError> {
        let (label, record) = match scope {
            WineScope::Global => (
                "global",
                json!({ "scope": "global", "key": "wineVersion", "value": value }),
            ),
            WineScope::Game(app) => (
                "game",
                json!({ "scope": "game", "appName": app, "key": "wineVersion", "value": value }),
            ),
        };
        self.recorded.event(format!("setting {label} wineVersion"));
        self.records.setting_writes.lock().unwrap().push(record);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------
// The "didn't start" dialog
// ---------------------------------------------------------------------------------------------------------

/// The one dialog of a launch of the seeded game that did not start.
pub fn did_not_start() -> Value {
    json!({
        "title": "Launch aborted",
        "message": "Oracle App didn't start. Check the launch log (Settings > Logs).",
        "type": "ERROR",
    })
}

/// The named delta of a case whose launch did not start: that one dialog, raised just before the launch's last step.
/// No other facet of the recording changes.
pub fn expect_did_not_start_dialog(expected: &mut Value) {
    expected["dialogs"] = json!([did_not_start()]);
    let timeline = expected["timeline"].as_array_mut().expect("timeline");
    let at = timeline
        .iter()
        .rposition(|entry| entry.as_str() == Some("flushLogForwarder"))
        .expect("the launch's last step");
    timeline.splice(
        at..at,
        [
            json!("appState.raiseMainWindowForInAppDialog"),
            json!("frontend showDialog Launch aborted"),
        ],
    );
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

/// What every launch and hooks case compares besides its answer: the runner calls, the wine commands, the spawns, the status
/// frames, the dialogs, the general log (with the timeline step each line was written at), the game's own log, the timeline, the
/// settings writes, the shell calls and the frames on the bus. `flushLogForwarder` is the TS log forwarder's own event (Rust has
/// none, `nile-flush-log-forwarder-is-ts-only`), and the hooks recording ran without a catalogue, so its dialog title is the key.
///
/// `expected` is the recording with the replay's named deltas applied.
pub fn compare_effects(
    name: &str,
    world: &World,
    expected: &Value,
    hooks_family: bool,
) -> Result<(), String> {
    let records = &world.records;
    let roots = &world.roots;
    let recorded = &world.recorded;
    let list =
        |m: &Mutex<Vec<Value>>| roots.normalise_value(&Value::Array(m.lock().unwrap().clone()));

    let mut want_calls = expected["runnerCalls"].clone();
    if let Some(calls) = want_calls.as_array_mut() {
        for call in calls {
            if let Some(targets) = call["logTargets"].as_array_mut() {
                targets.retain(|t| t["target"]["kind"] != json!("runner"));
            }
        }
    }
    let mut want_dialogs = expected["dialogs"].clone();
    if hooks_family {
        if let Some(dialogs) = want_dialogs.as_array_mut() {
            for dialog in dialogs {
                if dialog["title"] == json!("box.error.launchAborted") {
                    dialog["title"] = json!("Launch aborted");
                }
            }
        }
    }
    let want_timeline: Vec<Value> = expected["timeline"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|event| event != "flushLogForwarder")
        .map(|event| match event.as_str() {
            Some("frontend showDialog box.error.launchAborted") if hooks_family => {
                json!("frontend showDialog Launch aborted")
            }
            _ => event,
        })
        .collect();
    let timeline: Vec<Value> = recorded
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|event| json!(event))
        .collect();
    let timeline = roots.normalise_value(&Value::Array(timeline));

    let compared: Vec<(&str, Value, Value)> = vec![
        ("runnerCalls", list(&records.runner_calls), want_calls),
        (
            "delivered",
            list(&records.delivered),
            expected["delivered"].clone(),
        ),
        (
            "wineCommands",
            list(&records.wine_commands),
            expected["wineCommands"].clone(),
        ),
        (
            "spawnAsync",
            list(&records.spawn_async),
            expected["spawnAsync"].clone(),
        ),
        (
            "launcherCalls",
            list(&records.launcher_calls),
            expected["launcherCalls"].clone(),
        ),
        ("rust", list(&records.rust), expected["rust"].clone()),
        (
            "settingWrites",
            list(&records.setting_writes),
            expected["settingWrites"].clone(),
        ),
        (
            "statusUpdates",
            roots.normalise_value(&Value::Array(
                recorded.status_updates.lock().unwrap().clone(),
            )),
            expected["statusUpdates"].clone(),
        ),
        (
            "dialogs",
            roots.normalise_value(&Value::Array(recorded.dialogs.lock().unwrap().clone())),
            want_dialogs,
        ),
        ("bus", list(&recorded.bus), expected["bus"].clone()),
        (
            "logs",
            roots.normalise_value(&Value::Array(recorded.logs.lock().unwrap().clone())),
            expected["logs"].clone(),
        ),
        (
            "writerLines",
            roots.normalise_value(&Value::Array(recorded.writer_lines.lock().unwrap().clone())),
            expected["writerLines"].clone(),
        ),
        ("timeline", timeline, Value::Array(want_timeline)),
    ];
    for (what, got, want) in compared {
        if !same_on_host(&got, &want) {
            return Err(format!(
                "{name}: {what} was {got}, the recording has {want}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod exit_tests {
    use super::exit_result;
    use serde_json::json;

    #[test]
    fn a_missing_or_malformed_exit_is_an_error_not_a_success() {
        for exit in [
            json!(null),
            json!({}),
            json!({ "code": 0 }),
            json!({ "signal": null }),
            json!({ "code": "0", "signal": null }),
            json!({ "code": null, "signal": null }),
        ] {
            assert!(exit_result(&exit, "out", "err").is_err(), "{exit}");
        }
        let ok = exit_result(&json!({ "code": 0, "signal": null }), "out", "err").unwrap();
        assert_eq!((ok.stdout.as_str(), ok.error), ("out", None));
        let failed = exit_result(&json!({ "code": 2, "signal": null }), "out", "err").unwrap();
        assert_eq!(failed.stdout, "");
        assert_eq!(failed.error.as_deref(), Some("Process exited with code 2"));
    }
}
