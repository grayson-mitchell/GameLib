//! What `golden_install.rs` and `golden_setup.rs` share (92.2-18, D-13, D-18): the replay world of one recorded case. A nile
//! context over a fresh fake profile, a scripted nile runner that answers the recording's `delivered` chunks and exit, the
//! recording seams (log lines, the renderer's messages, the sidecar's frames, the dialog answers, the PowerShell child) and one
//! timeline of all of it in order, the placeholder swap back to the recording's `<HOME>` / `<CONFIG>` / `<BIN>`, and the
//! comparison helpers. Included with `mod replay;` (each integration test file is its own crate, so a helper one of them leaves
//! unused is fine).

#![allow(dead_code)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::{BoxFuture, Pipe};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::install_observer::InstallObserver;
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::library::{self, stores};
use gamelib_nile::runner::{NileRunner, SeamFuture};
use gamelib_nile::setup::post_install::{
    PostInstallError, PostInstallSpawn, SpawnFuture, SpawnOutput,
};
use gamelib_nile::testing::{host_form_value, load_transcript_named, HOST_WINDOWS};
use gamelib_store::host::{OpSummary, StoreChange, StoreHost};
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// The path tokens the goldens write where a real root stood in the recording.
pub const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<ARCH>"];

/// The app and title the install and setup oracles use.
pub const APP: &str = "amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b";
pub const TITLE: &str = "Caravan SandWitch";

// ---------------------------------------------------------------------------------------------------------
// Roots, platforms
// ---------------------------------------------------------------------------------------------------------

/// `process.arch` of this build, the segment under `bin/`.
pub fn node_arch() -> &'static str {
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

/// The real roots of one replayed case and the swap back to the recording's placeholders.
pub struct Roots {
    pub home: PathBuf,
    pub config: PathBuf,
    pub bin: PathBuf,
}

impl Roots {
    pub fn normalise(&self, text: &str) -> String {
        let mut pairs = [
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.bin.to_string_lossy().into_owned(), "<BIN>"),
            (self.home.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        let out = host_form_value(
            &Value::String(out),
            &["<CONFIG>", "<BIN>", "<HOME>"],
            HOST_WINDOWS,
        );
        out.as_str()
            .unwrap_or_default()
            .replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
    }

    /// [`Roots::normalise`] over every string of a value.
    pub fn normalise_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.normalise(text))
    }

    /// `<HOME>` in a seed or a script is the case's real home.
    pub fn expand_home(&self, value: &Value) -> Value {
        let home = self.home.to_string_lossy().into_owned();
        map_strings(value, &|text| text.replace("<HOME>", &home))
    }

    pub fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home.to_string_lossy())
    }
}

pub fn map_strings(value: &Value, f: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(f(text)),
        Value::Array(items) => Value::Array(items.iter().map(|v| map_strings(v, f)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), map_strings(v, f)))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub fn platform_of(name: &str, case: &Value) -> Result<Platform, String> {
    match case["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("linux") => Ok(Platform::Linux),
        Some("win32") => Ok(Platform::Windows),
        other => Err(format!("{name}: a platform of {other:?}")),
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
// The recorder
// ---------------------------------------------------------------------------------------------------------

/// The log sink, the renderer's emitter, the sidecar's frames and the timeline of all of it.
#[derive(Default)]
pub struct Recorder {
    /// Every line the crate logs, as the goldens spell one: `LEVEL Prefix: text`.
    pub lines: Mutex<Vec<String>>,
    /// The renderer's messages: `[channel, args]`.
    pub frontend: Mutex<Vec<(String, Vec<Value>)>>,
    /// The sidecar's frames: `[channel, args]`.
    pub sidecar: Mutex<Vec<(String, Vec<Value>)>>,
    /// The ordered facts the recording's `timeline` holds: a frontend message with its status, the install stall watchdog's
    /// pause, a spawn, a dialog. Progress updates collapse into one `progress` entry.
    pub timeline: Mutex<Vec<String>>,
    /// The install observer's progress payloads, in order.
    pub observed_progress: Mutex<Vec<Value>>,
    /// The install observer's waits on the user, as `{ appName, awaiting }`, in order.
    pub observed_awaiting: Mutex<Vec<Value>>,
}

impl Recorder {
    pub fn event(&self, text: String) {
        let mut timeline = self.timeline.lock().unwrap();
        if text == "progress" && timeline.last().is_some_and(|last| last == "progress") {
            return;
        }
        timeline.push(text);
    }

    pub fn frontend_on(&self, channel: &str) -> Vec<Value> {
        self.frontend
            .lock()
            .unwrap()
            .iter()
            .filter(|(c, _)| c == channel)
            .map(|(_, args)| args.first().cloned().unwrap_or(Value::Null))
            .collect()
    }

    pub fn sidecar_on(&self, channel: &str) -> Vec<Value> {
        self.sidecar
            .lock()
            .unwrap()
            .iter()
            .filter(|(c, _)| c == channel)
            .map(|(_, args)| args.first().cloned().unwrap_or(Value::Null))
            .collect()
    }
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap()
            .push(format!("{} {}: {msg}", level.as_str(), prefix.as_str()));
    }
}

impl FrontendEmitter for Recorder {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        match channel {
            "progressUpdate" => self.event("progress".to_string()),
            "gameStatusUpdate" => {
                let status = args
                    .first()
                    .and_then(|a| a.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.event(format!("frontend gameStatusUpdate {status}"));
            }
            other => self.event(format!("frontend {other}")),
        }
        self.frontend
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

impl EngineUi for Recorder {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.sidecar
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

/// The install stall watchdog's two taps: progress payloads, and the waits on the user (which keep the TS bus event's
/// name on the timeline).
impl InstallObserver for Recorder {
    fn progress(&self, _app_name: &str, payload: &Value) {
        self.observed_progress.lock().unwrap().push(payload.clone());
    }

    fn awaiting_user(&self, app_name: &str, awaiting: bool) {
        self.event(format!("event installAwaitingUser-{app_name}"));
        self.observed_awaiting
            .lock()
            .unwrap()
            .push(json!({ "appName": app_name, "awaiting": awaiting }));
    }
}

/// One question the crate asked: title, message, buttons.
pub type Asked = (String, String, Vec<String>);

/// Answers the retry question from a script, in order (`None` is a dismissal: the answer a rejected transport reads as), and
/// records the question on the timeline as `dialog showMessageBox`.
pub struct Dialogs {
    pub recorder: Arc<Recorder>,
    pub answers: Mutex<VecDeque<Option<usize>>>,
    pub asked: Mutex<Vec<Asked>>,
}

impl LaunchDialogs for Dialogs {
    fn ask(&self, title: &str, message: &str, buttons: &[String]) -> BoxFuture<Option<usize>> {
        self.recorder.event("dialog showMessageBox".to_string());
        self.asked
            .lock()
            .unwrap()
            .push((title.to_string(), message.to_string(), buttons.to_vec()));
        let answer = self.answers.lock().unwrap().pop_front().flatten();
        Box::pin(std::future::ready(answer))
    }
}

// ---------------------------------------------------------------------------------------------------------
// The PowerShell child
// ---------------------------------------------------------------------------------------------------------

/// What a scripted powershell answers: its result, or a start that fails.
#[derive(Clone)]
pub enum Spawned {
    Output(SpawnOutput),
    Rejects,
}

/// `powershellExit`, `powershellNoProcess` and `powershellFailure` of the oracle's rig.
pub fn ps_exit(code: i64) -> Spawned {
    Spawned::Output(SpawnOutput {
        code: Some(0),
        stdout: format!("GAMELIB-POSTINSTALL-EXIT:{code}\r\n"),
        stderr: String::new(),
    })
}

pub fn ps_no_process() -> Spawned {
    Spawned::Output(SpawnOutput {
        code: Some(0),
        stdout: "GAMELIB-POSTINSTALL-NONE\r\n".to_string(),
        stderr: String::new(),
    })
}

pub fn ps_failure(message: &str) -> Spawned {
    Spawned::Output(SpawnOutput {
        code: Some(1),
        stdout: String::new(),
        stderr: format!("{message}\r\n"),
    })
}

pub fn ps_raw(code: i32, stdout: &str) -> Spawned {
    Spawned::Output(SpawnOutput {
        code: Some(code),
        stdout: stdout.to_string(),
        stderr: String::new(),
    })
}

/// The program a statement starts: the `-FilePath` literal, unquoted.
pub fn file_path_of(statement: &str) -> Option<String> {
    let at = statement.find("-FilePath '")? + "-FilePath '".len();
    let rest = &statement[at..];
    let mut out = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
                continue;
            }
            return Some(out);
        }
        out.push(c);
    }
    None
}

/// A `spawn` script for the post-install: each program answers its queued answers, one per spawn, the last repeating (a
/// program that was not scripted rejects, so a missing script is never a silent answer).
pub struct Spawns {
    pub recorder: Arc<Recorder>,
    queues: Mutex<BTreeMap<String, Vec<Spawned>>>,
    /// `(argv, cwd)` of every spawn.
    pub calls: Mutex<Vec<(Vec<String>, String)>>,
}

impl Spawns {
    pub fn new(recorder: Arc<Recorder>, scripts: Vec<(&str, Vec<Spawned>)>) -> Spawns {
        Spawns {
            recorder,
            queues: Mutex::new(
                scripts
                    .into_iter()
                    .map(|(program, queue)| (program.to_string(), queue))
                    .collect(),
            ),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl PostInstallSpawn for Spawns {
    fn spawn<'a>(&'a self, argv: Vec<String>, cwd: String) -> SpawnFuture<'a> {
        let program = argv.last().and_then(|s| file_path_of(s));
        self.recorder.event(format!(
            "spawn powershell {}",
            program.clone().unwrap_or_default()
        ));
        self.calls.lock().unwrap().push((argv, cwd));
        let answer = {
            let mut queues = self.queues.lock().unwrap();
            match program.as_deref().and_then(|p| queues.get_mut(p)) {
                Some(queue) if queue.len() > 1 => Some(queue.remove(0)),
                Some(queue) => queue.first().cloned(),
                None => None,
            }
        };
        Box::pin(std::future::ready(match answer {
            Some(Spawned::Output(output)) => Ok(output),
            _ => Err(PostInstallError::Spawn),
        }))
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted nile runner
// ---------------------------------------------------------------------------------------------------------

/// How a scripted run ends.
#[derive(Clone)]
pub enum Exit {
    Code(Option<i64>),
    Signal(String),
}

/// One scripted reply: what the child prints and how the run ends, or the result as it is.
pub enum Reply {
    Result(ExecResult),
    Transcript {
        chunks: Vec<(Pipe, String)>,
        exit: Exit,
        /// Files nile writes into its config folder before it exits.
        writes: Vec<(String, String)>,
    },
}

pub struct ReplayRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
    ctx: Mutex<Option<NileCtx>>,
}

fn trimmed(text: &str) -> String {
    text.trim_matches(is_js_space).to_string()
}

impl ReplayRunner {
    pub fn new(replies: Vec<Reply>) -> Arc<ReplayRunner> {
        Arc::new(ReplayRunner {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
            ctx: Mutex::new(None),
        })
    }

    pub fn calls(&self) -> Vec<RunnerCallArgs> {
        self.calls.lock().unwrap().clone()
    }
}

impl NileRunner for ReplayRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            let observe = args.observe;
            self.calls.lock().unwrap().push(args);
            let reply = self.replies.lock().unwrap().pop_front();
            let Some(reply) = reply else {
                return failed("no scripted reply");
            };
            let (chunks, exit, writes) = match reply {
                Reply::Result(result) => return result,
                Reply::Transcript {
                    chunks,
                    exit,
                    writes,
                } => (chunks, exit, writes),
            };
            let ctx = self.ctx.lock().unwrap().clone();
            if let Some(ctx) = &ctx {
                for (rel, text) in &writes {
                    let target = ctx.paths.nile_config.join(rel);
                    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                    // `<HOME>` is the case's own home (nile writes real paths). The text is JSON, so the home goes in
                    // JSON-escaped: a Windows home's `\` pasted raw is an invalid escape and nile reads the file as corrupted.
                    let home = Value::from(ctx.paths.user_data.to_string_lossy()).to_string();
                    let home = &home[1..home.len() - 1];
                    std::fs::write(target, text.replace("<HOME>", home)).unwrap();
                }
            }
            let (mut stdout, mut stderr) = (String::new(), String::new());
            for (pipe, text) in &chunks {
                if observe {
                    sink.chunk(*pipe, text);
                }
                match pipe {
                    Pipe::Stdout => stdout.push_str(text),
                    Pipe::Stderr => stderr.push_str(text),
                }
            }
            match exit {
                Exit::Code(Some(code)) if code != 0 => {
                    failed(&format!("Process exited with code {code}"))
                }
                Exit::Signal(signal) => failed(&format!("Process terminated with signal {signal}")),
                Exit::Code(_) => ExecResult {
                    stdout: trimmed(&stdout),
                    stderr: trimmed(&stderr),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                },
            }
        })
    }
}

fn failed(message: &str) -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: message.to_string(),
        full_command: String::new(),
        error: Some(message.to_string()),
        abort: None,
    }
}

pub fn exec_of(result: &Value) -> ExecResult {
    ExecResult {
        stdout: result["stdout"].as_str().unwrap_or("").to_string(),
        stderr: result["stderr"].as_str().unwrap_or("").to_string(),
        full_command: String::new(),
        error: result["error"].as_str().map(str::to_string),
        abort: result["abort"].as_bool(),
    }
}

/// The chunks the `at`-th run printed, from the recording's `delivered`.
pub fn delivered_chunks(case: &Value, at: usize) -> Vec<(Pipe, String)> {
    case["delivered"][at]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|chunk| {
            let pipe = if chunk["pipe"] == "stdout" {
                Pipe::Stdout
            } else {
                Pipe::Stderr
            };
            (pipe, chunk["text"].as_str().unwrap_or("").to_string())
        })
        .collect()
}

/// How a transcript reply ends: the named transcript's, or the one an inline reply carries.
pub fn exit_of(reply: &Value) -> Exit {
    let meta_exit = match &reply["transcript"] {
        Value::String(name) => load_transcript_named(name).meta["exit"].clone(),
        other => other["meta"]["exit"].clone(),
    };
    match meta_exit["signal"].as_str() {
        Some(signal) => Exit::Signal(signal.to_string()),
        None => Exit::Code(meta_exit["code"].as_i64()),
    }
}

// ---------------------------------------------------------------------------------------------------------
// One replay world
// ---------------------------------------------------------------------------------------------------------

/// What the nile stores took, in order, as the host reports it.
#[derive(Default)]
pub struct Writes {
    pub seen: Mutex<Vec<Value>>,
}

fn store_name(key: &str) -> Option<&'static str> {
    if key.ends_with("nile_library") {
        Some("nile_library")
    } else if key.ends_with("nile_install_info") {
        Some("nile_install_info")
    } else if key.ends_with("nile_store/config") {
        Some("nileConfigStore")
    } else {
        None
    }
}

fn record_change(writes: &Writes, change: &StoreChange) {
    let Some(store) = store_name(&change.store) else {
        return;
    };
    let entry = match &change.op {
        OpSummary::Set { key } if !key.starts_with("__timestamp") => json!({
            "store": store, "op": "set", "key": key,
            "value": change.value.as_ref().map(|v| v.to_value()).unwrap_or(Value::Null),
        }),
        OpSummary::Delete { key } if !key.starts_with("__timestamp") => {
            json!({ "store": store, "op": "delete", "key": key })
        }
        _ => return,
    };
    writes.seen.lock().unwrap().push(entry);
}

/// Waits until every store change already queued has been delivered to the listeners.
pub fn settle(ctx: &NileCtx) {
    let (tx, rx) = std::sync::mpsc::channel();
    ctx.launch.engine.host.post(Box::new(move || {
        let _ = tx.send(());
    }));
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .expect("the store host's dispatcher answers");
}

/// A seeded `fuel.json` as the oracle wrote it. The goldens load as `serde_json` values, whose objects are sorted, so the key
/// order of a post-install program (which the `PostInstall:` debug line prints) is the oracle's: `Command`, `Args`,
/// `HideWindow`, `ValidReturns` (no case lists both of the last two).
fn fuel_text(value: &Value) -> Option<String> {
    let entries = value["PostInstall"].as_array()?;
    let programs: Vec<String> = entries
        .iter()
        .map(|entry| {
            let fields: Vec<String> = ["Command", "Args", "HideWindow", "ValidReturns"]
                .iter()
                .filter_map(|key| entry.get(*key).map(|v| format!("{}:{v}", json!(key))))
                .collect();
            format!("{{{}}}", fields.join(","))
        })
        .collect();
    Some(format!("{{\"PostInstall\":[{}]}}", programs.join(",")))
}

pub fn write_seed_file(root: &Path, rel: &str, value: &Value, roots: &Roots) {
    let target = root.join(rel);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    let text = match value {
        Value::String(text) => roots.expand(text),
        other if rel.ends_with("fuel.json") && fuel_text(other).is_some() => {
            fuel_text(other).unwrap_or_default()
        }
        other => serde_json::to_string(&roots.expand_home(other)).unwrap(),
    };
    std::fs::write(target, text).unwrap();
}

pub struct World {
    pub _root: tempfile::TempDir,
    pub roots: Roots,
    pub runner: Arc<ReplayRunner>,
    pub recorder: Arc<Recorder>,
    pub dialogs: Arc<Dialogs>,
    pub writes: Arc<Writes>,
    pub ctx: NileCtx,
    pub shutdown: Shutdown,
    /// The stored library list as the seed left it, before any write is recorded.
    pub seeded_library: Value,
}

/// The pieces a case scripts.
pub struct Script {
    pub replies: Vec<Reply>,
    /// The retry question's answers, in order; `None` is a dismissal.
    pub answers: Vec<Option<usize>>,
    /// `maxWorkers` of the global settings.
    pub max_workers: Option<u64>,
    /// The context holds no dialogs (a headless run): a question is never asked and reads as a dismissal.
    pub no_dialogs: bool,
}

/// Builds the world of a case: the roots, the context, the seed applied in the oracle's order (the warm library, the home
/// files), and the store recording that starts after it.
pub fn world(name: &str, case: &Value, script: Script) -> Result<World, String> {
    world_with(name, case, script, Shutdown::new())
}

/// [`world`] over a given shutdown token (the shutdown test passes the process-wide one).
pub fn world_with(
    name: &str,
    case: &Value,
    script: Script,
    shutdown: Shutdown,
) -> Result<World, String> {
    let platform = platform_of(name, case)?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    for dir in [&home, &app, &public] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_nile(&public, platform);
    if let Some(workers) = script.max_workers {
        std::fs::write(
            app.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "maxWorkers": workers } }).to_string(),
        )
        .map_err(|e| e.to_string())?;
    }
    let paths = NilePaths::derive(&app, &home, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
    };

    let recorder = Arc::new(Recorder::default());
    gamelib_engine::testing::observe_installs_on_this_thread(recorder.clone());
    let dialogs = Arc::new(Dialogs {
        recorder: recorder.clone(),
        answers: Mutex::new(script.answers.into()),
        asked: Mutex::new(Vec::new()),
    });
    let runner = ReplayRunner::new(script.replies);
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform(platform),
            EnginePaths {
                app_folder: app.clone(),
                user_data: home.clone(),
                tools_path: app.join("tools"),
                user_home: app.join("home"),
                temp: app.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true)
        .with_emitter(recorder.clone())
        .with_ui(recorder.clone()),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), app.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: app.clone(),
            user_data: home.clone(),
            temp: app.join("temp"),
            public_dir: Some(public),
        },
        "0.0.0-test".to_string(),
        shutdown.clone(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch = LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder.clone());
    let launch = Arc::new(if script.no_dialogs {
        launch
    } else {
        launch.with_dialogs(dialogs.clone())
    });
    let ctx = NileCtx::new(launch, paths, platform).with_runner(runner.clone());
    *runner.ctx.lock().unwrap() = Some(ctx.clone());
    let writes = Arc::new(Writes::default());

    // The seed, applied in the oracle's order, before any store write is recorded.
    let seed = &case["input"]["seed"];
    if let Some(files) = seed["warm"]["config"].as_object() {
        for (rel, value) in files {
            write_seed_file(&ctx.paths.nile_config, rel, value, &roots);
        }
        library::reload(&ctx);
        stores::write_library(&ctx, library::entries(&ctx))
            .map_err(|_| format!("{name}: the warm library could not be stored"))?;
    }
    for (rel, value) in seed["home"].as_object().into_iter().flatten() {
        write_seed_file(&home, rel, value, &roots);
    }
    settle(&ctx);
    let seeded_library = Value::Array(
        stores::stored_library(&ctx)
            .iter()
            .map(Json::to_value)
            .collect(),
    );
    let sink = writes.clone();
    ctx.launch
        .engine
        .host
        .on_any_change(Box::new(move |change| record_change(&sink, change)));

    Ok(World {
        _root: root,
        roots,
        runner,
        recorder,
        dialogs,
        writes,
        ctx,
        shutdown,
        seeded_library,
    })
}

// ---------------------------------------------------------------------------------------------------------
// Comparison
// ---------------------------------------------------------------------------------------------------------

/// Both sides go through `host_form_value` first (D-13): the recordings are darwin and linux runs, replayed on every host.
pub fn same_case(name: &str, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: {field}: the crate has {got}, the recording has {recorded}"
        ))
    }
}

/// What the crate was handed for one nile call, against what the recording has (no log targets: they are the shell's).
pub fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    roots: &Roots,
) -> Result<(), String> {
    let field = |f: &str| format!("call {at}: {f}");
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    same_case(
        name,
        &field("commandParts"),
        json!(words),
        recorded["commandParts"].clone(),
    )?;
    let runner = &args.runner;
    same_case(
        name,
        &field("runner"),
        json!({
            "name": runner.name.as_str(),
            "bin": runner.bin,
            "dir": runner.dir.as_deref().map(|d| roots.normalise(d)),
            "logPrefix": runner.log_prefix,
        }),
        recorded["runner"].clone(),
    )?;
    let env: Vec<Value> = args
        .env
        .0
        .iter()
        .map(|(k, v)| json!([k, roots.normalise(v)]))
        .collect();
    same_case(
        name,
        &field("env"),
        Value::Array(env),
        recorded["env"].clone(),
    )?;
    same_case(
        name,
        &field("abortId"),
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
    )?;
    same_case(
        name,
        &field("logMessagePrefix"),
        json!(args.log_message_prefix),
        recorded
            .get("logMessagePrefix")
            .cloned()
            .unwrap_or(Value::Null),
    )?;
    same_case(
        name,
        &field("observe"),
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    if args.spawn_class != SpawnClassArg::Helper {
        return Err(format!("{name}: call {at}: spawnClass: not a helper"));
    }
    Ok(())
}

/// Every regular file under `root`, `{ "<relative path>": "<text>" }`.
pub fn snapshot_files(root: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, text);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// A file's text as the comparison reads it: parsed JSON where it is JSON (key order is not compared), else the text.
pub fn file_value(roots: &Roots, text: &str) -> Value {
    match serde_json::from_str::<Value>(text) {
        Ok(value) => roots.normalise_value(&value),
        Err(_) => Value::String(roots.normalise(text)),
    }
}

/// `{filesWritten, filesRemoved}` of the nile config folder between two snapshots, as the goldens spell them.
pub fn files_between(
    roots: &Roots,
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> (Value, Value) {
    let written: serde_json::Map<String, Value> = after
        .iter()
        .filter(|(rel, text)| before.get(*rel) != Some(*text))
        .map(|(rel, text)| (rel.clone(), file_value(roots, text)))
        .collect();
    let removed: Vec<Value> = before
        .keys()
        .filter(|rel| !after.contains_key(*rel))
        .map(|rel| json!(rel))
        .collect();
    (Value::Object(written), Value::Array(removed))
}

/// The recording's `files.filesWritten`, each file read the way [`file_value`] reads the crate's.
pub fn recorded_files(roots: &Roots, case: &Value) -> (Value, Value) {
    let files: serde_json::Map<String, Value> = case["files"]["filesWritten"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(rel, text)| (rel.clone(), file_value(roots, text.as_str().unwrap_or(""))))
        .collect();
    (Value::Object(files), case["files"]["filesRemoved"].clone())
}

/// The store writes in order, consecutive identical ones collapsed on both sides: the recording is the TS stores' `set` and
/// `delete` calls, and a Rust `set` of a value a store already holds is no event.
pub fn writes_of(world: &World) -> Vec<Value> {
    let mut writes = world.writes.seen.lock().unwrap().clone();
    writes.dedup();
    writes
        .iter()
        .map(|w| world.roots.normalise_value(w))
        .collect()
}

/// The recorded store writes that change something. The recording is the TS stores' `set` and `delete` calls, which fire for a
/// value the store already holds and a key it does not have; a Rust store reports a change only when there is one (delta
/// `nile-store-writes-that-change-nothing-are-not-events`). The walk starts from the seeded library and an empty install-info
/// store.
pub fn recorded_writes(case: &Value, seeded_library: &Value) -> Vec<Value> {
    let mut state: BTreeMap<(String, String), Value> = BTreeMap::new();
    state.insert(
        ("nile_library".to_string(), "library".to_string()),
        seeded_library.clone(),
    );
    let mut kept = Vec::new();
    for write in case["storeWrites"].as_array().cloned().unwrap_or_default() {
        let at = (
            write["store"].as_str().unwrap_or_default().to_string(),
            write["key"].as_str().unwrap_or_default().to_string(),
        );
        if write["op"] == "set" {
            if state.get(&at) == Some(&write["value"]) {
                continue;
            }
            state.insert(at, write["value"].clone());
        } else if state.remove(&at).is_none() {
            continue;
        }
        kept.push(write);
    }
    kept.dedup();
    kept
}

/// A `Json` of a `serde_json` value.
pub fn json_of(value: &Value) -> Json {
    Json::from(value.clone())
}

// ---------------------------------------------------------------------------------------------------------
// The setup's Wine and engine side
// ---------------------------------------------------------------------------------------------------------

use gamelib_engine::launch::step::{SelectArgs, SelectKind, SelectReply};
use gamelib_nile::setup::{SetupPorts, SetupSteps, StepFailed, WineCommand};

/// A case to replay alone while debugging; `None` is every case.
pub const ONLY: Option<&str> = None;

/// Whether [`ONLY`] lets the case run.
pub fn selected(name: &str) -> bool {
    ONLY.map_or(true, |only| only == name)
}

/// A case's name without its platform.
pub fn base_name(name: &str) -> &str {
    name.split("--").next().unwrap_or(name)
}

/// What the case's engine step answers.
#[derive(Clone)]
pub struct EngineAnswer {
    pub kind: SelectKind,
    pub key: Option<String>,
    pub log_lines: Vec<String>,
    /// The settings the engine overlays (`launchSettingsFor`).
    pub overlay: Option<Value>,
}

/// A [`SetupSteps`] that answers from the case's script and records every call in the recording's shapes: `rust` (the
/// channels the TS asked), `prefix_checks` and `wine_commands`.
pub struct Steps {
    pub settings: Value,
    pub engine: EngineAnswer,
    pub wine_ok: bool,
    pub rust: Mutex<Vec<Value>>,
    pub prefix_checks: Mutex<Vec<Value>>,
    pub wine_commands: Mutex<Vec<Value>>,
    /// What the Wine seam answers for a program (keyed by the first command part); a program not named exits 0.
    wine_answers: BTreeMap<String, Result<i32, StepFailed>>,
    /// The recording's timeline, when a case compares it (`launcher.verifyWinePrefix`, `wine <command>`).
    pub timeline: Mutex<Option<Arc<Recorder>>>,
}

impl Steps {
    pub fn new(settings: Value, engine: EngineAnswer, wine_ok: bool) -> Steps {
        Steps {
            settings,
            engine,
            wine_ok,
            rust: Mutex::new(Vec::new()),
            prefix_checks: Mutex::new(Vec::new()),
            wine_commands: Mutex::new(Vec::new()),
            wine_answers: BTreeMap::new(),
            timeline: Mutex::new(None),
        }
    }

    /// The same steps, with `program` answering `answer`: an exit code as it crosses from Wine (0 to 255), or a program
    /// that did not run.
    pub fn answering(mut self, program: &str, answer: Result<i32, StepFailed>) -> Steps {
        self.wine_answers.insert(program.to_string(), answer);
        self
    }

    /// The same steps, noting the prefix check and every wine command on `recorder`'s timeline.
    pub fn on_timeline(self, recorder: Arc<Recorder>) -> Steps {
        *self.timeline.lock().unwrap() = Some(recorder);
        self
    }

    fn event(&self, text: String) {
        if let Some(recorder) = self.timeline.lock().unwrap().as_ref() {
            recorder.event(text);
        }
    }

    /// A step list for a case that never reaches the Wine side (Windows, or nothing to run).
    pub fn inert() -> Steps {
        Steps::new(
            json!({}),
            EngineAnswer {
                kind: SelectKind::Skip,
                key: None,
                log_lines: Vec::new(),
                overlay: None,
            },
            true,
        )
    }

    fn note(&self, channel: &str, args: Value) {
        self.rust
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "args": [args] }));
    }
}

impl SetupSteps for Steps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.settings.clone()
    }

    fn engine_step<'a>(&'a self, args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        self.note(
            "engine_launch_select",
            json!({
                "runner": args.runner,
                "appName": args.app_name,
                "title": args.title,
                "installPath": args.install_path,
                "platform": args.platform,
                "isNative": args.is_native,
                "settings": args.settings,
                "offline": args.offline,
                "purpose": "setup",
            }),
        );
        let answer = self.engine.clone();
        Box::pin(async move {
            SelectReply {
                kind: answer.kind,
                key: answer.key,
                selection: None,
                prefix: None,
                log_lines: answer.log_lines,
                launch_settings: answer.overlay,
            }
        })
    }

    fn launch_settings(&self, key: &str, stored: &Value) -> Value {
        self.note(
            "engine_launch_settings_get",
            json!({ "key": key, "stored": stored }),
        );
        self.engine
            .overlay
            .clone()
            .unwrap_or_else(|| stored.clone())
    }

    fn end_engine_launch(&self, key: &str) {
        self.note("engine_launch_end", json!({ "key": key }));
    }

    fn check_wine<'a>(&'a self, app_name: &'a str, settings: &'a Value) -> SeamFuture<'a, bool> {
        self.note(
            "launch_check_wine_before_launch",
            json!({
                "appName": app_name,
                "runner": "nile",
                "wineVersion": settings["wineVersion"],
            }),
        );
        let ok = self.wine_ok;
        Box::pin(async move { ok })
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        self.event("launcher.verifyWinePrefix".to_string());
        self.prefix_checks
            .lock()
            .unwrap()
            .push(json!({ "gameSettings": settings }));
        Box::pin(async { Ok(()) })
    }

    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<i32, StepFailed>> {
        self.event(format!("wine {}", command.command_parts.join(" ")));
        let answer = command
            .command_parts
            .first()
            .and_then(|program| self.wine_answers.get(program))
            .copied()
            .unwrap_or(Ok(0));
        self.wine_commands.lock().unwrap().push(json!({
            "gameSettings": command.game_settings,
            "gameInstallPath": command.game_install_path,
            "commandParts": command.command_parts,
            "wait": command.wait,
            "protonVerb": command.proton_verb,
            "startFolder": command.start_folder,
        }));
        Box::pin(async move { answer })
    }
}

/// The ports a case hands the setup: the scripted steps, the scripted PowerShell and a file test that says no path is a file
/// (a Windows case replays on a posix host, where the recorded file test of a Command was against an empty game folder).
pub fn ports(steps: Arc<Steps>, spawns: Arc<Spawns>) -> SetupPorts {
    SetupPorts {
        steps,
        spawn: spawns,
        is_file: Arc::new(|_| false),
    }
}

/// The files nile writes into its config folder when a run ends: `(relative path, text)`.
pub type Writing = Vec<(String, String)>;

/// The scripted replies of a case, from the recording's `reply` list: a result as it is, or a transcript with the chunks the
/// recording delivered (an unobserved run delivered none, so its transcript is read from the committed one, with CRLF where the
/// recording had it), its exit, and the files `writes(name, at)` says nile writes when its `at`-th run ends.
pub fn replies_of(
    name: &str,
    case: &Value,
    writes: &dyn Fn(&str, usize) -> Writing,
) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(at, reply)| {
            if reply["result"].is_object() {
                return Ok(Reply::Result(exec_of(&reply["result"])));
            }
            if reply["transcript"].is_null() {
                return Err(format!(
                    "{name}: reply {at} holds no result and no transcript"
                ));
            }
            let mut chunks = delivered_chunks(case, at);
            if let (true, Some(id)) = (chunks.is_empty(), reply["transcript"].as_str()) {
                let crlf = reply["crlf"] == true;
                chunks = load_transcript_named(id)
                    .chunks
                    .iter()
                    .map(|c| {
                        let text = if crlf {
                            c.text.replace("\r\n", "\n").replace('\n', "\r\n")
                        } else {
                            c.text.clone()
                        };
                        (c.pipe, text)
                    })
                    .collect();
            }
            // A transcript the oracle built (no committed id) and nobody observed delivered no chunks; a single run's output is
            // what the entry returned.
            if chunks.is_empty() && reply["transcript"].is_object() {
                let returned = &case["result"]["returned"];
                let single = case["reply"]
                    .as_array()
                    .is_some_and(|replies| replies.len() == 1);
                if single {
                    for (pipe, field) in [(Pipe::Stdout, "stdout"), (Pipe::Stderr, "stderr")] {
                        if let Some(text) = returned[field].as_str().filter(|t| !t.is_empty()) {
                            chunks.push((pipe, text.to_string()));
                        }
                    }
                }
            }
            Ok(Reply::Transcript {
                chunks,
                exit: exit_of(reply),
                writes: writes(name, at),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// The whole-case comparison (golden_install and golden_lifecycle share it)
// ---------------------------------------------------------------------------------------------------------

/// What a family expects where Rust differs from the recording (its `deltas.json`): the recorded log, the recorded Rust-side
/// channels and the recorded timeline, each with the family's deltas applied, and the sidecar frames the recorded bus events
/// become. A family with no delta on a field passes the recorded value (see [`Expect::recorded`]).
pub struct Expect {
    pub log: Vec<Value>,
    pub rust: Vec<Value>,
    pub timeline: Vec<Value>,
    /// The install observer's waits on the user, as `{ appName, awaiting }`.
    pub awaiting: Vec<Value>,
    /// The install observer's progress payloads.
    pub progress: Vec<Value>,
}

impl Expect {
    /// The recording as it is: no delta on the log, the Rust-side channels or the timeline, and the frames its bus events were.
    pub fn recorded(case: &Value) -> Expect {
        let list = |field: &str| case[field].as_array().cloned().unwrap_or_default();
        let (awaiting, progress) = expected_frames(case);
        Expect {
            log: list("log"),
            rust: list("rust"),
            timeline: list("timeline"),
            awaiting,
            progress,
        }
    }
}

/// The recorded bus events as the install observer calls Rust makes: the install stall watchdog's pause, and one per
/// progress update.
pub fn expected_frames(case: &Value) -> (Vec<Value>, Vec<Value>) {
    let awaiting = case["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|event| {
            let name = event["name"].as_str()?;
            let app = name.strip_prefix("installAwaitingUser-")?;
            Some(json!({ "appName": app, "awaiting": event["args"][0] }))
        })
        .collect();
    let progress = case["progress"].as_array().cloned().unwrap_or_default();
    (awaiting, progress)
}

/// The nile calls against the recording's `runnerCalls`.
pub fn compare_calls(name: &str, case: &Value, world: &World) -> Result<(), String> {
    let recorded_calls = case["runnerCalls"].as_array().cloned().unwrap_or_default();
    let seen = world.runner.calls();
    if seen.len() != recorded_calls.len() {
        return Err(format!(
            "{name}: the crate ran {} calls, the recording has {}",
            seen.len(),
            recorded_calls.len()
        ));
    }
    for (at, (args, recorded)) in seen.iter().zip(&recorded_calls).enumerate() {
        check_call(name, at, args, recorded, &world.roots)?;
    }
    Ok(())
}

/// The log lines in order, against `expected`.
pub fn compare_log(name: &str, world: &World, expected: Vec<Value>) -> Result<(), String> {
    let log: Vec<Value> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|line| json!(world.roots.normalise(line)))
        .collect();
    same_case(name, "log", Value::Array(log), Value::Array(expected))
}

/// The renderer's messages (`progress`, `statusUpdates`, `bus`) and the sidecar's frames.
pub fn compare_messages(
    name: &str,
    case: &Value,
    world: &World,
    expect: &Expect,
) -> Result<(), String> {
    same_case(
        name,
        "progress",
        Value::Array(world.recorder.frontend_on("progressUpdate")),
        case["progress"].clone(),
    )?;
    same_case(
        name,
        "statusUpdates",
        Value::Array(world.recorder.frontend_on("gameStatusUpdate")),
        case["statusUpdates"].clone(),
    )?;
    let bus: Vec<Value> = world
        .recorder
        .frontend
        .lock()
        .unwrap()
        .iter()
        .filter(|(channel, _)| channel != "progressUpdate" && channel != "gameStatusUpdate")
        .map(|(channel, args)| json!({ "channel": channel, "args": args }))
        .collect();
    same_case(name, "bus", Value::Array(bus), case["bus"].clone())?;
    same_case(
        name,
        "events.installAwaitingUser",
        Value::Array(world.recorder.observed_awaiting.lock().unwrap().clone()),
        Value::Array(expect.awaiting.clone()),
    )?;
    same_case(
        name,
        "events.progressUpdate",
        Value::Array(world.recorder.observed_progress.lock().unwrap().clone()),
        Value::Array(expect.progress.clone()),
    )
}

/// The stores and the files: the writes the nile stores took, the files nile's config folder gained, lost or changed, and the
/// in-memory library and installed map. `rewrite` is applied to every recorded value first (a family's path delta).
pub fn compare_state(
    name: &str,
    case: &Value,
    world: &World,
    before: &BTreeMap<String, String>,
    rewrite: &dyn Fn(&Value) -> Value,
) -> Result<(), String> {
    same_case(
        name,
        "storeWrites",
        Value::Array(writes_of(world)),
        rewrite(&Value::Array(recorded_writes(
            case,
            &world.roots.normalise_value(&world.seeded_library),
        ))),
    )?;
    let after = snapshot_files(&world.ctx.paths.nile_config);
    let (written, removed) = files_between(&world.roots, before, &after);
    let (recorded_written, recorded_removed) = recorded_files(&world.roots, case);
    same_case(
        name,
        "files.filesWritten",
        written,
        rewrite(&recorded_written),
    )?;
    same_case(name, "files.filesRemoved", removed, recorded_removed)?;
    let library_entries: Vec<Value> = library::entries(&world.ctx)
        .iter()
        .map(|e| e.to_value())
        .filter(|e| e["app_name"] == APP)
        .collect();
    let installed: Vec<Value> = library::installed_records(&world.ctx)
        .iter()
        .map(|e| e.to_value())
        .collect();
    same_case(
        name,
        "memory",
        world
            .roots
            .normalise_value(&json!({ "library": library_entries, "installed": installed })),
        rewrite(&case["memory"]),
    )
}

/// The ordered timeline of the recorder, against `expected`.
pub fn compare_timeline(name: &str, world: &World, expected: Vec<Value>) -> Result<(), String> {
    let timeline: Vec<Value> = world
        .recorder
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|entry| json!(entry))
        .collect();
    same_case(
        name,
        "timeline",
        world.roots.normalise_value(&Value::Array(timeline)),
        Value::Array(expected),
    )
}

/// The retry question and the PowerShell children of an install-style case.
pub fn compare_dialogs_and_spawns(
    name: &str,
    case: &Value,
    world: &World,
    spawns: &Spawns,
) -> Result<(), String> {
    let asked: Vec<Value> = world
        .dialogs
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(title, message, buttons)| json!({ "title": title, "message": message, "buttons": buttons }))
        .collect();
    let recorded_dialogs: Vec<Value> = case["dialogs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| json!({ "title": d["title"], "message": d["message"], "buttons": d["buttons"] }))
        .collect();
    same_case(
        name,
        "dialogs",
        Value::Array(asked),
        Value::Array(recorded_dialogs),
    )?;
    let spawned: Vec<Value> = spawns
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|(argv, cwd)| {
            json!({
                "command": "powershell",
                "argv": argv,
                "options": { "cwd": cwd, "windowsHide": true },
            })
        })
        .collect();
    same_case(
        name,
        "spawnCalls",
        world.roots.normalise_value(&Value::Array(spawned)),
        case["spawnCalls"].clone(),
    )
}

/// An install-style case after its entry ran: every field of the recording against the crate, the family's deltas in `expect`.
/// The order is the oracle's: the answer, the nile calls, the log, the messages, the dialogs and PowerShell children, the Rust
/// channels (the crate asks none), the stores and files, the timeline.
pub fn compare_install_style(
    name: &str,
    case: &Value,
    world: &World,
    spawns: &Spawns,
    before: &BTreeMap<String, String>,
    answer: &Value,
    expect: Expect,
) -> Result<(), String> {
    same_case(
        name,
        "result",
        world.roots.normalise_value(answer),
        case["result"]["returned"].clone(),
    )?;
    compare_calls(name, case, world)?;
    compare_log(name, world, expect.log.clone())?;
    compare_messages(name, case, world, &expect)?;
    compare_dialogs_and_spawns(name, case, world, spawns)?;
    same_case(
        name,
        "rust",
        Value::Array(Vec::new()),
        Value::Array(expect.rust.clone()),
    )?;
    compare_state(name, case, world, before, &|value| value.clone())?;
    compare_timeline(name, world, expect.timeline)
}
