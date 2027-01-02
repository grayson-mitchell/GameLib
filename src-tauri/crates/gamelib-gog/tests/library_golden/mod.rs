//! The rig of the Rust replay of `golden/library` (92-09 recorded it from the real `GOGLibraryManager` and `GOGGame`, D-13):
//! one case in, every recorded facet compared. `golden_library.rs` (92-18) drives the refresh, overlay and mac-arch cases over
//! it; 92-19 and 92-20 replay their own prefixes over it in binaries of their own.
//!
//! **The partition.** Every case belongs to one owner by its prefix ([`PREFIXES_92_18`], [`PREFIXES_92_19`],
//! [`PREFIXES_92_20`]); [`CASES_92_19`] names the cases that carry a 92-18 prefix but show the offline-installer check acting,
//! which 92-19 owns. A case with another prefix fails the partition test naming it.
//!
//! **What a case compares** (each against the recording, named in the failure): `result`; the runner calls (argv, runner,
//! environment, sanitizer, abort id) and what the observer was handed; the requests (a `Replay` pins each one and fails on a
//! left-over exchange); the `timeline` in the recording's own words (every library step, runner call, request, retry sleep
//! and store write a Rust run makes, in order); the `logs` with the timeline position each was written at; the `sleeps`, and
//! the paused clock's elapsed time against their sum; the `emits`; the gog runner log (`runnerLog`); the persisted stores after
//! (`store.after`) and, as a check on the seed, before; the in-memory library and installed map (`memory`); the files under
//! `<CONFIG>` (`disk`); and the case's own `extra`. A case's deltas are applied to what is expected by the caller's
//! [`CaseHooks::expect`], so a difference is a named delta or a failure.
//!
//! **Time.** A case runs on a paused clock (`start_paused`), so the retry sleeps cost nothing and are measured: the clock's
//! elapsed time must equal the sum of the recorded `sleeps`.

#![allow(dead_code)]

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_core::process::Pipe as CorePipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::{Http, HttpFuture, Method, Replay, Request};
use gamelib_gog::library::LibraryEvent;
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{
    fragment, golden_dir, host_form, host_form_value, load_transcript_named,
    slash_after_placeholders, Fragmentation, Pipe, HOST_WINDOWS, PATH_PLACEHOLDERS,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{parse as parse_ordered, to_compact_bytes, Json, Obj as JsonObj};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Map, Value};

// ---------------------------------------------------------------------------------------------------------
// The partition
// ---------------------------------------------------------------------------------------------------------

/// The prefixes 92-18 replays: refresh, the installed overlay and its reads, and the mac-arch push.
pub const PREFIXES_92_18: &[&str] = &["refresh--", "overlay--", "mac-arch--"];

/// The prefixes 92-19 replays: the library reads.
pub const PREFIXES_92_19: &[&str] = &[
    "branch-password--",
    "branches--",
    "builds--",
    "executable--",
    "extra-info--",
    "install-info--",
    "is-native--",
    "launch-options--",
    "linux-installer-languages--",
    "offline-installer--",
    "pinned-status--",
    "product-api--",
    "updates--",
];

/// The prefix 92-20 replays: the boot init.
pub const PREFIXES_92_20: &[&str] = &["init--"];

/// Cases that carry a 92-18 prefix but show the offline-installer check acting, which 92-19 owns. Measured over the 32: no
/// recorded `refresh--`, `overlay--` or `mac-arch--` case makes the check's runner call (`import`), its build request or its
/// manifest write (their installed games either have no install folder, as in D-09, or a folder the check finds current).
pub const CASES_92_19: &[&str] = &[];

/// Who replays a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    P92_18,
    P92_19,
    P92_20,
}

/// The owner of a case, by name; `None` for a name with no known prefix.
pub fn owner_of(name: &str) -> Option<Owner> {
    if CASES_92_19.contains(&name) {
        return Some(Owner::P92_19);
    }
    let has = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
    if has(PREFIXES_92_18) {
        Some(Owner::P92_18)
    } else if has(PREFIXES_92_19) {
        Some(Owner::P92_19)
    } else if has(PREFIXES_92_20) {
        Some(Owner::P92_20)
    } else {
        None
    }
}

/// The clock a case starts on (the oracle's own was a different instant; only differences count).
pub const CLOCK_START: u64 = 1_700_000_000_000;

/// The app version the oracle's profile ran as (the `User-Agent` of every recorded `axiosClient` request).
pub const APP_VERSION: &str = "0.11.0";

// ---------------------------------------------------------------------------------------------------------
// The trace
// ---------------------------------------------------------------------------------------------------------

/// The case's events in the recording's own words, in order.
#[derive(Default)]
pub struct Trace {
    events: Mutex<Vec<String>>,
}

impl Trace {
    pub fn note(&self, event: impl Into<String>) {
        self.events.lock().unwrap().push(event.into());
    }

    pub fn len(&self) -> usize {
        self.events.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn all(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted runner
// ---------------------------------------------------------------------------------------------------------

/// One scripted reply: the chunks the child prints and how it exits, or an abort.
struct Reply {
    chunks: Vec<(CorePipe, String)>,
    code: Option<i64>,
    abort: bool,
}

impl Reply {
    fn stdout(&self) -> String {
        if self.abort || self.code.is_some_and(|c| c != 0) {
            return String::new();
        }
        let text: String = self
            .chunks
            .iter()
            .filter(|(pipe, _)| *pipe == CorePipe::Stdout)
            .map(|(_, t)| t.as_str())
            .collect();
        text.trim_matches(is_js_space).to_string()
    }
}

/// A [`GogRunner`] that records every call it is handed and answers the scripted reply, the way `callRunner` settles one.
pub struct ScriptRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
    delivered: Mutex<Vec<Vec<String>>>,
    trace: Arc<Trace>,
}

impl ScriptRunner {
    pub fn calls(&self) -> Vec<RunnerCallArgs> {
        self.calls.lock().unwrap().clone()
    }

    pub fn delivered(&self) -> Vec<Vec<String>> {
        self.delivered.lock().unwrap().clone()
    }
}

impl GogRunner for ScriptRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let observe = args.observe;
            // `runner auth`: the gogdl subcommand, behind `--auth-config-path <auth.json>`.
            self.trace.note(format!(
                "runner {}",
                args.command_parts.get(2).map_or("", String::as_str)
            ));
            let at = {
                self.calls.lock().unwrap().push(args);
                let mut delivered = self.delivered.lock().unwrap();
                delivered.push(Vec::new());
                delivered.len() - 1
            };
            let Some(reply) = self.replies.lock().unwrap().pop_front() else {
                return ExecResult {
                    stdout: String::new(),
                    stderr: "no scripted reply".to_string(),
                    full_command: String::new(),
                    error: Some("no scripted reply".to_string()),
                    abort: None,
                };
            };
            if observe && !reply.abort {
                for (pipe, text) in &reply.chunks {
                    sink.chunk(*pipe, text);
                    self.delivered.lock().unwrap()[at].push(text.clone());
                }
            }
            if reply.abort {
                return ExecResult {
                    stdout: String::new(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: Some(true),
                };
            }
            match reply.code {
                Some(code) if code != 0 => {
                    let message = format!("Process exited with code {code}");
                    ExecResult {
                        stdout: String::new(),
                        stderr: message.clone(),
                        full_command: String::new(),
                        error: Some(message),
                        abort: None,
                    }
                }
                _ => {
                    let stderr: String = reply
                        .chunks
                        .iter()
                        .filter(|(pipe, _)| *pipe == CorePipe::Stderr)
                        .map(|(_, t)| t.as_str())
                        .collect();
                    ExecResult {
                        stdout: reply.stdout(),
                        stderr: stderr.trim_matches(is_js_space).to_string(),
                        full_command: String::new(),
                        error: None,
                        abort: None,
                    }
                }
            }
        })
    }
}

fn core_pipe(pipe: Pipe) -> CorePipe {
    match pipe {
        Pipe::Stdout => CorePipe::Stdout,
        Pipe::Stderr => CorePipe::Stderr,
    }
}

fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .ok_or_else(|| format!("{name}: no reply"))?
        .iter()
        .map(|reply| {
            if reply["source"] == "abort" {
                return Ok(Reply {
                    chunks: Vec::new(),
                    code: None,
                    abort: true,
                });
            }
            let chunks: Vec<(CorePipe, String)> = match reply["transcript"].as_str() {
                Some(id) => {
                    let transcript = load_transcript_named(id);
                    let mode = match reply["fragment"].as_str() {
                        Some("line") => Fragmentation::Line,
                        Some("whole") => Fragmentation::Whole,
                        Some("split-mid-line") => Fragmentation::SplitMidLine,
                        _ => Fragmentation::Recorded,
                    };
                    fragment(
                        &transcript.chunks,
                        mode,
                        reply["crlf"].as_bool().unwrap_or(false),
                    )
                    .into_iter()
                    .map(|c| (core_pipe(c.pipe), c.text))
                    .collect()
                }
                None => reply["chunks"]
                    .as_array()
                    .ok_or_else(|| format!("{name}: a reply with neither a transcript nor chunks"))?
                    .iter()
                    .map(|c| {
                        let pipe = match c["pipe"].as_str() {
                            Some("stdout") => CorePipe::Stdout,
                            Some("stderr") => CorePipe::Stderr,
                            other => return Err(format!("{name}: a chunk's pipe is {other:?}")),
                        };
                        Ok((pipe, c["text"].as_str().unwrap_or("").to_string()))
                    })
                    .collect::<Result<_, String>>()?,
            };
            Ok(Reply {
                chunks,
                code: reply["exit"]["code"].as_i64(),
                abort: false,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// The sinks
// ---------------------------------------------------------------------------------------------------------

/// One line of the general log, with the timeline position it was written at.
#[derive(Debug, Clone, PartialEq)]
pub struct LogLine {
    pub step: usize,
    pub level: String,
    pub prefix: String,
    pub text: String,
}

/// The log sink: every general line (with its position in the trace) and every line the gog runner log was given.
pub struct Recorder {
    pub lines: Mutex<Vec<LogLine>>,
    pub runner_log: Mutex<Vec<String>>,
    trace: Arc<Trace>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            if batch.target != LogTarget::Runner(LogRunner::Gog) {
                continue;
            }
            for entry in batch.entries {
                if let Entry::Line { msg, .. } = entry {
                    self.runner_log.lock().unwrap().push(format!("gog: {msg}"));
                }
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines.lock().unwrap().push(LogLine {
            step: self.trace.len(),
            level: level.as_str().to_lowercase(),
            prefix: prefix.as_str().to_string(),
            text: msg.to_string(),
        });
    }
}

/// What the renderer was pushed: `(channel, first argument)`.
#[derive(Default)]
pub struct RecordingEmitter {
    pub pushed: Mutex<Vec<(String, Value)>>,
}

impl FrontendEmitter for RecordingEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        self.pushed.lock().unwrap().push((
            channel.to_string(),
            args.into_iter().next().unwrap_or(Value::Null),
        ));
    }
}

/// The UI the sign-in frames go to.
#[derive(Default)]
pub struct RecordingUi {
    pub frames: Mutex<Vec<(String, Vec<Value>)>>,
}

impl EngineUi for RecordingUi {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

/// `Replay` that notes each request in the recording's timeline words (`http GET <host><path>`, no query).
pub struct TracingHttp {
    pub inner: Arc<Replay>,
    pub trace: Arc<Trace>,
}

impl Http for TracingHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Delete => "DELETE",
            _ => "OTHER",
        };
        let target = request.url.trim_start_matches("https://");
        let target = target.split('?').next().unwrap_or(target);
        self.trace.note(format!(
            "http {method} {}",
            target.replace("%3C", "<").replace("%3E", ">")
        ));
        self.inner.send(request)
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

/// What the launch context writes to and pushes through.
pub struct Sinks {
    pub recorder: Arc<Recorder>,
    pub ui: Option<Arc<dyn EngineUi>>,
    pub emitter: Arc<dyn FrontendEmitter>,
}

/// The launch context over a case's roots.
pub fn launch_ctx(
    app: &Path,
    user_data: &Path,
    platform: Platform,
    public: PathBuf,
    clock: Arc<dyn Clock>,
    online: bool,
    sinks: Sinks,
) -> Arc<LaunchCtx> {
    let Sinks {
        recorder,
        ui,
        emitter,
    } = sinks;
    let shutdown = Shutdown::new();
    let mut engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        clock,
        engine_platform(platform),
        EnginePaths {
            app_folder: app.to_path_buf(),
            user_data: user_data.to_path_buf(),
            tools_path: app.join("tools"),
            user_home: app.join("home"),
            temp: app.join("temp"),
        },
        shutdown.clone(),
    )
    .with_online(online)
    .with_emitter(emitter);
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
    let wine = Arc::new(WineCtx::new(engine.clone(), app.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: app.to_path_buf(),
            user_data: user_data.to_path_buf(),
            temp: app.join("temp"),
            public_dir: Some(public),
        },
        APP_VERSION.to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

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

/// A case's roots and the placeholders the recording writes for them.
pub struct Roots {
    pub home: PathBuf,
    pub config: PathBuf,
    pub tools: PathBuf,
    pub bin: PathBuf,
}

impl Roots {
    /// `text` with the real roots replaced by their placeholders.
    pub fn normalise(&self, text: &str) -> String {
        let mut pairs = [
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.tools.to_string_lossy().into_owned(), "<TOOLS>"),
            (self.bin.to_string_lossy().into_owned(), "<BIN>"),
            (self.home.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        let out = slash_after_placeholders(&out, &["<CONFIG>", "<TOOLS>", "<BIN>", "<HOME>"]);
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
    }

    /// `value` with every string normalised.
    pub fn normalise_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.normalise(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.normalise_value(v)).collect())
            }
            Value::Object(members) => Value::Object(
                members
                    .iter()
                    .map(|(k, v)| (k.clone(), self.normalise_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// `text` with the placeholders replaced by the real roots (the seed's direction).
    pub fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home.to_string_lossy())
            .replace("<CONFIG>", &self.config.to_string_lossy())
            .replace("<TOOLS>", &self.tools.to_string_lossy())
    }

    pub fn expand_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.expand(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.expand_value(v)).collect())
            }
            Value::Object(members) => Value::Object(
                members
                    .iter()
                    .map(|(k, v)| (k.clone(), self.expand_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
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

/// Writes the bundled gogdl the resolver looks for, for `platform` under `public/bin/<arch>`.
fn write_bundled_gogdl(public: &Path, platform: Platform) {
    let mut dir = public.join("bin").join(node_arch());
    let file = match platform {
        Platform::Mac => {
            dir = dir.join("darwin").join("gogdl");
            "gogdl"
        }
        Platform::Linux => {
            dir = dir.join("linux");
            "gogdl"
        }
        Platform::Windows => {
            dir = dir.join("win32");
            "gogdl.exe"
        }
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), b"").unwrap();
}

/// Standard base64 (RFC 4648, padding optional) decoded, for the recordings of a binary body.
pub fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut have) = (0u32, 0u32);
    for byte in text.bytes().filter(|b| !b.is_ascii_whitespace()) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            other => return Err(format!("a base64 body holds the byte {other}")),
        };
        bits = (bits << 6) | u32::from(value);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    Ok(out)
}

/// The exchanges of a case as a `Replay` reads them: each recorded body in a file beside the list.
fn replay_of(name: &str, case: &Value, dir: &Path) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"]
        .as_array()
        .ok_or_else(|| format!("{name}: http"))?
    {
        let mut item = exchange.clone();
        let id = exchange["id"].as_str().ok_or("an exchange id")?;
        if let Some(encoded) = exchange["response"]["bodyBase64"].as_str() {
            // A binary body (a gen-2 manifest is zlib data): its bytes in a file beside the list.
            let file = format!("{id}.body");
            std::fs::write(dir.join(&file), base64_decode(encoded)?).map_err(|e| e.to_string())?;
            item["response"]["bodyFile"] = json!(file);
            item["response"]
                .as_object_mut()
                .ok_or("response")?
                .remove("bodyBase64");
        } else if let Some(body) = exchange["response"]["body"].as_str() {
            let file = format!("{id}.body");
            std::fs::write(dir.join(&file), body).map_err(|e| e.to_string())?;
            item["response"]["bodyFile"] = json!(file);
            item["response"]
                .as_object_mut()
                .ok_or("response")?
                .remove("body");
        }
        exchanges.push(item);
    }
    std::fs::write(
        dir.join("exchanges.json"),
        serde_json::to_vec(&exchanges).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Replay::from_case(dir)
        .map(Arc::new)
        .map_err(|e| format!("{name}: http: {e}"))
}

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

type Hook = Box<dyn Fn() + Send + Sync>;
type HookList = Arc<Mutex<Vec<(Option<usize>, Hook)>>>;

/// One case's world: the context over a fresh profile, and the recorders around it.
pub struct Rig {
    pub root: tempfile::TempDir,
    pub ctx: GogCtx,
    pub roots: Roots,
    pub platform: Platform,
    pub trace: Arc<Trace>,
    pub recorder: Arc<Recorder>,
    pub emitter: Arc<RecordingEmitter>,
    pub ui: Arc<RecordingUi>,
    pub runner: Arc<ScriptRunner>,
    pub replay: Arc<Replay>,
    pub clock: Arc<FixedClock>,
    /// How many refresh flights began.
    pub flights: Arc<AtomicUsize>,
    /// How many writes the api-info batch has seen (across passes).
    pub batch_sets: Arc<AtomicUsize>,
    hooks: HookList,
    pub stdout_lengths: Vec<usize>,
    pub online: bool,
}

impl Rig {
    /// Runs `hook` right after the `nth` (1-based; `None`: every) write of the api-info batch, as the recording's
    /// `after('apiInfoCache', 'set', nth)` did.
    pub fn after_batch_set(&self, nth: Option<usize>, hook: Hook) {
        self.hooks.lock().unwrap().push((nth, hook));
    }

    /// Ends the cycles the observer and the hooks make through the context.
    pub fn finish(&self) {
        self.hooks.lock().unwrap().clear();
        self.ctx.library().observe(Arc::new(|_| {}));
    }

    /// The host-side half of a runner call's arguments.
    pub fn host(&self) -> RunnerHost {
        RunnerHost::default()
    }

    /// The arguments of `gog_refresh` over the runner host.
    pub fn refresh_args(&self) -> Vec<Value> {
        vec![json!({}), json!({ "env": {}, "path": "" })]
    }
}

fn observer(
    trace: Arc<Trace>,
    flights: Arc<AtomicUsize>,
    batch_sets: Arc<AtomicUsize>,
    hooks: HookList,
) -> Arc<dyn Fn(&LibraryEvent) + Send + Sync> {
    Arc::new(move |event| {
        match event {
            LibraryEvent::Flight => {
                flights.fetch_add(1, Ordering::SeqCst);
                return;
            }
            LibraryEvent::BatchOpen => trace.note("store.apiInfoCache.use_in_memory"),
            LibraryEvent::BatchSet(key) => trace.note(format!("store.apiInfoCache.set {key}")),
            LibraryEvent::BatchCommit => trace.note("store.apiInfoCache.commit"),
            LibraryEvent::BatchDiscard => trace.note("store.apiInfoCache.discard"),
            LibraryEvent::Sleep(ms) => trace.note(format!("sleep {ms}")),
            LibraryEvent::StoreSet(store, key) => trace.note(format!("store.{store}.set {key}")),
            LibraryEvent::StoreSetKeyed(store, key) => {
                trace.note(format!("store.{store}.set {key}"));
            }
        }
        if matches!(event, LibraryEvent::BatchSet(_)) {
            let seen = batch_sets.fetch_add(1, Ordering::SeqCst) + 1;
            let hooks = hooks.lock().unwrap();
            for (nth, hook) in hooks.iter() {
                if nth.is_none() || *nth == Some(seen) {
                    hook();
                }
            }
        }
    })
}

/// The seeded file `path` of the case file `name` with its keys in the order the recording wrote them: the case is loaded as a
/// `serde_json::Value` (sorted keys), which would reorder a manifest a replay rewrites and so change its bytes.
fn ordered_seed_file(name: &str, path: &str) -> Option<Json> {
    let file = golden_dir("library").join(format!("{name}.json"));
    let document = parse_ordered(&std::fs::read(file).ok()?).ok()?;
    document
        .get("input")?
        .get("seed")?
        .get("files")?
        .get(path)
        .cloned()
}

/// `value` with the roots' placeholders replaced by the real roots in every string.
fn expand_json(roots: &Roots, value: &Json) -> Json {
    match value {
        Json::Str(text) => Json::Str(roots.expand(text)),
        Json::Arr(items) => Json::Arr(items.iter().map(|v| expand_json(roots, v)).collect()),
        Json::Obj(members) => {
            let mut out = JsonObj::new();
            for (key, member) in members.iter() {
                out.insert_js(key.clone(), expand_json(roots, member));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

/// What a case's seed puts in the profile before the flow runs (the oracle's `seedProfile`).
fn seed(name: &str, case: &Value, rig: &Rig) -> Result<(), String> {
    let seed = &case["input"]["seed"];
    let known = [
        "signedIn",
        "library",
        "memoryLibrary",
        "installed",
        "apiInfo",
        "installInfo",
        "privateBranches",
        "files",
        "dirs",
        "languages",
    ];
    for key in seed.as_object().into_iter().flatten().map(|(k, _)| k) {
        if !known.contains(&key.as_str()) {
            return Err(format!(
                "{name}: input.seed.{key}: this replay cannot seed it"
            ));
        }
    }
    let ctx = &rig.ctx;
    let roots = &rig.roots;
    if seed["signedIn"] != false {
        store(ctx, GogStore::Config)
            .map_err(|_| "no config store")?
            .set("isLoggedIn", Json::Bool(true))
            .map_err(|e| e.to_string())?;
    }
    for dir in seed["dirs"].as_array().into_iter().flatten() {
        let path = roots.expand(dir.as_str().ok_or("a dir")?);
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    }
    for (path, content) in seed["files"].as_object().into_iter().flatten() {
        let target = PathBuf::from(roots.expand(path));
        std::fs::create_dir_all(target.parent().ok_or("a file's parent")?)
            .map_err(|e| e.to_string())?;
        let text = match content {
            Value::String(text) => text.clone(),
            other => match ordered_seed_file(name, path) {
                Some(ordered) => String::from_utf8(to_compact_bytes(&expand_json(roots, &ordered)))
                    .map_err(|e| e.to_string())?,
                None => {
                    serde_json::to_string(&roots.expand_value(other)).map_err(|e| e.to_string())?
                }
            },
        };
        std::fs::write(&target, text).map_err(|e| e.to_string())?;
    }
    if let Some(library) = seed.get("library").filter(|v| v.is_array()) {
        cache(ctx, GogCache::Library)
            .map_err(|_| "no library cache")?
            .set("games", Json::from(roots.expand_value(library)))
            .map_err(|e| e.to_string())?;
    }
    if let Some(installed) = seed.get("installed").filter(|v| v.is_array()) {
        store(ctx, GogStore::Installed)
            .map_err(|_| "no installed store")?
            .set("installed", Json::from(roots.expand_value(installed)))
            .map_err(|e| e.to_string())?;
    }
    for (key, value) in seed["apiInfo"].as_object().into_iter().flatten() {
        cache(ctx, GogCache::ApiInfo)
            .map_err(|_| "no api info cache")?
            .set(key, Json::from(value.clone()))
            .map_err(|e| e.to_string())?;
    }
    for (key, value) in seed["installInfo"].as_object().into_iter().flatten() {
        cache(ctx, GogCache::InstallInfo)
            .map_err(|_| "no install info cache")?
            .set(key, Json::from(roots.expand_value(value)))
            .map_err(|e| e.to_string())?;
    }
    for (app, password) in seed["privateBranches"].as_object().into_iter().flatten() {
        store(ctx, GogStore::PrivateBranches)
            .map_err(|_| "no private branches store")?
            .set(app, Json::from(password.clone()))
            .map_err(|e| e.to_string())?;
    }
    if let Some(memory) = seed.get("memoryLibrary").and_then(Value::as_array) {
        let mut state = ctx.library().lock();
        for entry in memory {
            let entry = Json::from(roots.expand_value(entry));
            if let Some(app) = entry.get("app_name").and_then(Json::as_str) {
                state.library.insert(app.to_string(), entry.clone());
            }
        }
    }
    Ok(())
}

/// Whether a case runs online: the recorder's `online` was not written into the golden, but a 92-18 case that reaches gogdl (a
/// scripted reply) is online, the signed-out refresh is online (it never asks), and every other 92-18 case ran offline.
fn online_of(name: &str, replies: usize) -> bool {
    // 92-19's reads were recorded online unless the case says so (the recorder's default was online).
    if owner_of(name) == Some(Owner::P92_19) {
        return !OFFLINE_92_19.contains(&name);
    }
    replies > 0 || name == "refresh--darwin--signed-out"
}

/// The 92-19 cases recorded with the app offline.
pub const OFFLINE_92_19: &[&str] = &[
    "install-info--darwin--offline-cached",
    "install-info--darwin--offline-no-cache",
    "updates--darwin--offline",
];

/// The `Rig` of a case, seeded, with the recorders bound.
pub fn build_rig(name: &str, case: &Value) -> Result<Rig, String> {
    let platform = platform_of(name, case)?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_gogdl(&public, platform);
    let paths = GogPaths::derive(&app, &user_data, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        tools: root.path().join("tools"),
        bin: public.join("bin"),
    };
    let trace = Arc::new(Trace::default());
    let clock = Arc::new(FixedClock::new(CLOCK_START));
    let recorder = Arc::new(Recorder {
        lines: Mutex::new(Vec::new()),
        runner_log: Mutex::new(Vec::new()),
        trace: trace.clone(),
    });
    let replies = replies_of(name, case)?;
    let online = online_of(name, replies.len());
    let stdout_lengths = replies
        .iter()
        .map(|reply| reply.stdout().encode_utf16().count())
        .collect();
    let runner = Arc::new(ScriptRunner {
        replies: Mutex::new(replies.into()),
        calls: Mutex::new(Vec::new()),
        delivered: Mutex::new(Vec::new()),
        trace: trace.clone(),
    });
    let http_dir = root.path().join("http");
    std::fs::create_dir_all(&http_dir).map_err(|e| e.to_string())?;
    let replay = replay_of(name, case, &http_dir)?;
    let tracing = Arc::new(TracingHttp {
        inner: replay.clone(),
        trace: trace.clone(),
    });
    let ui = Arc::new(RecordingUi::default());
    let emitter = Arc::new(RecordingEmitter::default());
    let ctx = GogCtx::new(
        launch_ctx(
            &app,
            &user_data,
            platform,
            public,
            clock.clone(),
            online,
            Sinks {
                recorder: recorder.clone(),
                ui: Some(ui.clone()),
                emitter: emitter.clone(),
            },
        ),
        paths,
        platform,
    )
    .with_runner(runner.clone())
    .with_http(tracing);
    let flights = Arc::new(AtomicUsize::new(0));
    let batch_sets = Arc::new(AtomicUsize::new(0));
    let hooks = Arc::new(Mutex::new(Vec::new()));
    let rig = Rig {
        root,
        ctx,
        roots,
        platform,
        trace,
        recorder,
        emitter,
        ui,
        runner,
        replay,
        clock,
        flights,
        batch_sets,
        hooks,
        stdout_lengths,
        online,
    };
    seed(name, case, &rig)?;
    Ok(rig)
}

// ---------------------------------------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------------------------------------

fn sorted_by(items: &mut [Value], field: &str) {
    items.sort_by(|a, b| {
        let left = a[field].as_str().unwrap_or("");
        let right = b[field].as_str().unwrap_or("");
        left.cmp(right)
    });
}

/// The persisted stores as the golden records them (`snapshotStores`).
pub fn snapshot_stores(rig: &Rig) -> Result<Value, String> {
    let ctx = &rig.ctx;
    let digest = |value: &Json| {
        let field = |key: &str| value.get(key).map_or(Value::Null, Json::to_value);
        json!({
            "id": field("id"),
            "etag": field("etag"),
            "external_id": field("external_id"),
            "type": field("type"),
        })
    };
    let api: Map<String, Value> = cache(ctx, GogCache::ApiInfo)
        .map_err(|_| "no api info cache")?
        .entries()
        .into_iter()
        .map(|(key, value)| (key, digest(&value)))
        .collect();
    let install_info: Map<String, Value> = cache(ctx, GogCache::InstallInfo)
        .map_err(|_| "no install info cache")?
        .entries()
        .into_iter()
        .map(|(key, value)| (key, value.to_value()))
        .collect();
    let private: Map<String, Value> = store(ctx, GogStore::PrivateBranches)
        .map_err(|_| "no private branches store")?
        .snapshot()
        .into_iter()
        .map(|(key, value)| (key, value.to_value()))
        .collect();
    let games = cache(ctx, GogCache::Library)
        .map_err(|_| "no library cache")?
        .get_opt("games")
        .map_or(Value::Null, |games| games.to_value());
    let installed = store(ctx, GogStore::Installed)
        .map_err(|_| "no installed store")?
        .get("installed")
        .map_or(Value::Null, |installed| installed.to_value());
    Ok(rig.roots.normalise_value(&json!({
        "games": games,
        "apiInfoCache": api,
        "installInfo": install_info,
        "installed": installed,
        "privateBranches": private,
    })))
}

/// The in-memory library (with the overlay a read gives it) and installed map, sorted by app name (`snapshotMemory`).
pub fn snapshot_memory(rig: &Rig) -> Value {
    let state = rig.ctx.library().lock();
    let mut library: Vec<Value> = state.games_overlaid().iter().map(Json::to_value).collect();
    sorted_by(&mut library, "app_name");
    let mut installed: Vec<Value> = state.installed_games.values().map(Json::to_value).collect();
    sorted_by(&mut installed, "appName");
    rig.roots
        .normalise_value(&json!({ "library": library, "installedGames": installed }))
}

/// The files and folders under `<CONFIG>`, sorted by path (`snapshotDisk`).
pub fn snapshot_disk(rig: &Rig) -> Value {
    let root = rig.ctx.paths.gogdl_config_root.clone();
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    fn walk(dir: &Path, root: &Path, rig: &Rig, out: &mut Vec<(String, Option<String>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let full = entry.path();
            let relative = full
                .strip_prefix(root)
                .unwrap_or(&full)
                .to_string_lossy()
                .replace('\\', "/");
            let path = format!("<CONFIG>/{relative}");
            if full.is_dir() {
                out.push((path, None));
                walk(&full, root, rig, out);
            } else {
                let text = std::fs::read_to_string(&full).unwrap_or_default();
                out.push((path, Some(rig.roots.normalise(&text))));
            }
        }
    }
    walk(&root, &root, rig, &mut out);
    out.sort();
    Value::Array(
        out.into_iter()
            .map(|(path, text)| match text {
                Some(text) => json!({ "path": path, "text": text }),
                None => json!({ "path": path }),
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

/// Both sides go through `host_form_value` first (D-15, windows-latest run 49049417490): the recordings are darwin and
/// linux runs, replayed on every host, and on a Windows host the crate joins with `\` where the recording has `/`. On
/// macOS and Linux `host_form_value` is the identity, so those legs stay byte-exact. Every stores, memory, disk, emits and
/// extra comparison of the rig goes through here.
pub fn same(name: &str, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: {field}: Rust has {got}, the recording has {recorded}"
        ))
    }
}

/// `value` with every `null` member of an object dropped (the TS `undefined` is absent from a recording, and a Rust `None` is
/// `null`).
pub fn strip_nulls(value: &Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), strip_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(strip_nulls).collect()),
        other => other.clone(),
    }
}

/// The abort id Rust gives a recorded call: the recorded one, except that the game page's details read has its own (delta
/// `gog-install-info-has-its-own-abort-id`).
fn expected_abort_id(recorded: &Value) -> Value {
    let id = recorded.get("abortId").cloned().unwrap_or(Value::Null);
    match id.as_str() {
        Some(app) if recorded["commandParts"][2] == "info" => json!(format!("{app}/install-info")),
        _ => id,
    }
}

/// What a runner call was handed, against what the recording has.
fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    roots: &Roots,
) -> Result<(), String> {
    let field = |f: &str| format!("runnerCalls[{at}].{f}");
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    same(
        name,
        &field("commandParts"),
        json!(words),
        recorded["commandParts"].clone(),
    )?;
    let runner = &args.runner;
    same(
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
    same(
        name,
        &field("env"),
        Value::Array(env),
        recorded["env"].clone(),
    )?;
    let sanitizer = match args.log_sanitizer {
        Some(LogSanitizer::GogAuth) => json!("gogAuth"),
        None => Value::Null,
        Some(_) => json!("another sanitizer"),
    };
    same(
        name,
        &field("logSanitizer"),
        sanitizer,
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("abortId"),
        json!(args.abort_id),
        expected_abort_id(recorded),
    )?;
    same(
        name,
        &field("observe"),
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    same(
        name,
        &field("skipErrorHandler"),
        json!(args.skip_error_handler),
        json!(recorded["skipErrorHandler"].as_bool().unwrap_or(false)),
    )?;
    if args.spawn_class != SpawnClassArg::Helper {
        return Err(format!("{name}: {}: not a helper", field("spawnClass")));
    }
    Ok(())
}

/// What a case is expected to show, read from the recording and then changed by the caller's deltas.
#[derive(Debug, Clone)]
pub struct Expect {
    pub result: Value,
    pub timeline: Vec<String>,
    pub logs: Vec<LogLine>,
    /// Lines Rust writes that the recording does not hold (a delta's): each `(level, prefix, text)` must be among the lines Rust
    /// wrote, and is taken out before the rest are compared.
    pub extra_logs: Vec<(String, String, String)>,
    pub sleeps: Vec<u64>,
    pub emits: Value,
    pub runner_log: Vec<String>,
    pub store_before: Value,
    pub store_after: Value,
    pub memory: Value,
    pub disk: Value,
    pub extra: Value,
    /// Facets not compared because the delta behind them is not written yet; each is printed as `pending delta`.
    pub pending: Vec<&'static str>,
}

impl Expect {
    pub fn of(name: &str, case: &Value) -> Result<Expect, String> {
        let list = |key: &str| {
            case[key]
                .as_array()
                .cloned()
                .ok_or_else(|| format!("{name}: {key} is not a list"))
        };
        Ok(Expect {
            result: case["result"].clone(),
            timeline: list("timeline")?
                .iter()
                .map(|t| t.as_str().unwrap_or_default().to_string())
                .collect(),
            logs: list("logs")?
                .iter()
                .map(|log| LogLine {
                    step: log["step"].as_u64().unwrap_or_default() as usize,
                    level: log["level"].as_str().unwrap_or_default().to_string(),
                    // The TS logger's default prefix is the empty one (`LogPrefix.General`).
                    prefix: log["prefix"].as_str().unwrap_or_default().to_string(),
                    text: log["text"].as_str().unwrap_or_default().to_string(),
                })
                .collect(),
            extra_logs: Vec::new(),
            sleeps: list("sleeps")?
                .iter()
                .map(|s| s.as_u64().unwrap_or_default())
                .collect(),
            emits: case["emits"].clone(),
            runner_log: list("runnerLog")?
                .iter()
                .map(|t| t.as_str().unwrap_or_default().to_string())
                .collect(),
            store_before: case["store"]["before"].clone(),
            store_after: case["store"]["after"].clone(),
            memory: case["memory"].clone(),
            disk: case["disk"].clone(),
            extra: case["extra"].clone(),
            pending: Vec::new(),
        })
    }
}

/// What driving a case produced, in the recording's own words.
pub struct Driven {
    pub result: Value,
    pub extra: Map<String, Value>,
    /// How many `rust` channel calls the flow made (the wiki cache clear of a sign-out).
    pub rust_calls: usize,
}

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// What a family's binary supplies.
pub struct CaseHooks {
    /// Drives the entry a case records.
    pub drive: for<'a> fn(&'a Rig, &'a str, &'a Value) -> BoxFut<'a, Result<Driven, String>>,
    /// Applies the case's deltas to what is expected.
    pub expect: fn(&str, &Value, &mut Expect) -> Result<(), String>,
}

fn facet_pending(name: &str, expect: &Expect, facet: &str) -> bool {
    let held = expect.pending.contains(&facet);
    if held {
        println!("pending delta: {name} ({facet})");
    }
    held
}

/// The recorded `libraryFile` text as the games it holds; Rust's own file is read the same way.
fn library_file_games(text: &str) -> Value {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|doc| doc.get("games").cloned())
        .unwrap_or(Value::Null)
}

/// What a compared case leaves for the caller to assert beyond the recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaseReport {
    /// The library's `rev` when the case ended: one per write that changed it.
    pub rev: u64,
}

/// Replays one case. `Ok` is a compared case.
pub async fn replay_case(
    name: &str,
    case: &Value,
    hooks: &CaseHooks,
) -> Result<CaseReport, String> {
    same(name, "case", case["case"].clone(), json!(name))?;
    const KNOWN: &[&str] = &[
        "family",
        "case",
        "platform",
        "entry",
        "input",
        "reply",
        "runnerCalls",
        "delivered",
        "result",
        "rust",
        "threw",
        "replyNote",
        "timeline",
        "logs",
        "http",
        "sleeps",
        "emits",
        "runnerLog",
        "store",
        "memory",
        "disk",
        "extra",
    ];
    for key in case.as_object().ok_or("the case is not an object")?.keys() {
        if !KNOWN.contains(&key.as_str()) {
            return Err(format!(
                "{name}: the golden has a facet this replay does not compare: {key}"
            ));
        }
    }
    let mut expect = Expect::of(name, case)?;
    (hooks.expect)(name, case, &mut expect)?;

    let rig = build_rig(name, case)?;
    // The seed is what the recording started from.
    let before = snapshot_stores(&rig)?;
    if !facet_pending(name, &expect, "store.before") {
        same(name, "store.before", before, expect.store_before.clone())?;
    }
    rig.ctx.library().observe(observer(
        rig.trace.clone(),
        rig.flights.clone(),
        rig.batch_sets.clone(),
        rig.hooks.clone(),
    ));
    let started = tokio::time::Instant::now();
    let driven = (hooks.drive)(&rig, name, case).await;
    let elapsed = started.elapsed();
    rig.ctx.library().observe(Arc::new(|_| {}));
    let driven = match driven {
        Ok(driven) => driven,
        Err(error) => {
            rig.finish();
            return Err(error);
        }
    };
    let outcome = compare(name, case, &rig, &expect, driven, elapsed);
    let report = CaseReport {
        rev: gamelib_gog::library::snapshot(&rig.ctx).rev,
    };
    rig.finish();
    outcome.map(|()| report)
}

fn compare(
    name: &str,
    case: &Value,
    rig: &Rig,
    expect: &Expect,
    driven: Driven,
    elapsed: Duration,
) -> Result<(), String> {
    // The requests: every one matched its recorded twin and none is left over.
    rig.replay
        .finish()
        .map_err(|e| format!("{name}: http: {e}"))?;

    if !facet_pending(name, expect, "result") {
        same(
            name,
            "result",
            strip_nulls(&rig.roots.normalise_value(&driven.result)),
            strip_nulls(&expect.result),
        )?;
    }

    // The runner calls and what the observer was handed.
    let seen = rig.runner.calls();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls.length",
        json!(seen.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (args, recorded)) in seen.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, args, recorded, &rig.roots)?;
    }
    same(
        name,
        "delivered",
        json!(rig.runner.delivered()),
        case["delivered"].clone(),
    )?;

    // The timeline, in the recording's own words.
    if !facet_pending(name, expect, "timeline") {
        let host = |lines: &[String]| -> Vec<String> {
            lines
                .iter()
                .map(|l| host_form(l, PATH_PLACEHOLDERS, HOST_WINDOWS))
                .collect()
        };
        let got = host(&rig.trace.all());
        let want_timeline = host(&expect.timeline);
        if got != want_timeline {
            let at = got
                .iter()
                .zip(&want_timeline)
                .position(|(g, w)| g != w)
                .unwrap_or_else(|| got.len().min(want_timeline.len()));
            return Err(format!(
                "{name}: timeline: first difference at {at}: Rust has {:?}, the recording has {:?}",
                got.get(at),
                want_timeline.get(at)
            ));
        }
    }

    // The log lines, in order, each at the timeline position it was written at.
    if !facet_pending(name, expect, "logs") {
        let mut got: Vec<LogLine> = rig
            .recorder
            .lines
            .lock()
            .unwrap()
            .iter()
            .map(|line| LogLine {
                text: rig.roots.normalise(&line.text),
                ..line.clone()
            })
            .collect();
        for (level, prefix, text) in &expect.extra_logs {
            let at = got
                .iter()
                .position(|l| {
                    &l.level == level
                        && &l.prefix == prefix
                        && host_form(&l.text, PATH_PLACEHOLDERS, HOST_WINDOWS)
                            == host_form(text, PATH_PLACEHOLDERS, HOST_WINDOWS)
                })
                .ok_or_else(|| {
                    format!("{name}: logs: Rust did not write the delta's line {text:?}")
                })?;
            got.remove(at);
        }
        let got_lines: Vec<(usize, &str, &str, String)> = got
            .iter()
            .map(|l| {
                (
                    l.step,
                    l.level.as_str(),
                    l.prefix.as_str(),
                    host_form(&l.text, PATH_PLACEHOLDERS, HOST_WINDOWS),
                )
            })
            .collect();
        let want_lines: Vec<(usize, &str, &str, String)> = expect
            .logs
            .iter()
            .map(|l| {
                (
                    l.step,
                    l.level.as_str(),
                    l.prefix.as_str(),
                    host_form(&l.text, PATH_PLACEHOLDERS, HOST_WINDOWS),
                )
            })
            .collect();
        if got_lines != want_lines {
            return Err(format!(
                "{name}: logs: Rust has {got_lines:?}, the recording has {want_lines:?}"
            ));
        }
    }

    // The retry sleeps are the recording's, and the paused clock really spent them.
    let sleeps: Vec<u64> = rig
        .trace
        .all()
        .iter()
        .filter_map(|event| event.strip_prefix("sleep ")?.parse().ok())
        .collect();
    same(name, "sleeps", json!(sleeps), json!(expect.sleeps))?;
    let total: u64 = expect.sleeps.iter().sum();
    same(
        name,
        "sleeps.elapsed",
        json!(elapsed.as_millis() as u64),
        json!(total),
    )?;

    // What the renderer was pushed.
    let emits: Vec<Value> = rig
        .emitter
        .pushed
        .lock()
        .unwrap()
        .iter()
        .map(|(channel, payload)| json!({ "channel": channel, "payload": payload }))
        .collect();
    same(
        name,
        "emits",
        rig.roots.normalise_value(&Value::Array(emits)),
        expect.emits.clone(),
    )?;
    same(
        name,
        "runnerLog",
        json!(rig.recorder.runner_log.lock().unwrap().clone()),
        json!(expect.runner_log),
    )?;

    // The stores, the in-memory library and the files.
    if !facet_pending(name, expect, "store.after") {
        same(
            name,
            "store.after",
            snapshot_stores(rig)?,
            expect.store_after.clone(),
        )?;
    }
    if !facet_pending(name, expect, "memory") {
        same(name, "memory", snapshot_memory(rig), expect.memory.clone())?;
    }
    same(name, "disk", snapshot_disk(rig), expect.disk.clone())?;

    // The case's own facts.
    let mut extra = driven.extra.clone();
    let mut want_extra = expect.extra.clone();
    if let (Some(file), Some(Value::String(recorded_file))) = (
        extra.remove("libraryFile"),
        want_extra.get("libraryFile").cloned(),
    ) {
        same(
            name,
            "extra.libraryFile",
            rig.roots.normalise_value(&file),
            library_file_games(&recorded_file),
        )?;
        want_extra
            .as_object_mut()
            .ok_or("extra")?
            .remove("libraryFile");
    }
    same(
        name,
        "extra",
        rig.roots.normalise_value(&Value::Object(extra)),
        want_extra,
    )?;
    same(
        name,
        "rust",
        json!(driven.rust_calls),
        json!(case["rust"].as_array().map_or(0, Vec::len)),
    )?;
    same(name, "threw", Value::Null, case["threw"].clone())?;
    Ok(())
}

/// The games in `libraryFile`: Rust's own persisted file read back.
pub fn library_file_value(rig: &Rig) -> Value {
    let path = rig
        .ctx
        .launch
        .engine
        .paths
        .user_data
        .join("store_cache")
        .join("gog_library.json");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    library_file_games(&text)
}

// ---------------------------------------------------------------------------------------------------------
// A small context for the tests that are not replays
// ---------------------------------------------------------------------------------------------------------

/// An `Http` that answers every request as a refused connection, so a test that forgot to script one reaches no network.
pub struct NoNetwork;

impl Http for NoNetwork {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(async { Err(gamelib_gog::http::HttpError::Network("refused".to_string())) })
    }
}

/// A context over a fresh profile, with the recorders the replay's rig has and none of a case's seed.
pub struct Quick {
    pub root: tempfile::TempDir,
    pub ctx: GogCtx,
    pub recorder: Arc<Recorder>,
    pub emitter: Arc<RecordingEmitter>,
    pub trace: Arc<Trace>,
    pub roots: Roots,
}

/// A macOS context, online, whose UI is `ui` (`None`: a CLI run) and whose HTTP is [`NoNetwork`] until a test replaces it.
pub fn quick(ui: Option<Arc<dyn EngineUi>>) -> Quick {
    let platform = Platform::Mac;
    let root = tempfile::tempdir().expect("tempdir");
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app, &public, &user_data] {
        std::fs::create_dir_all(dir).expect("dir");
    }
    write_bundled_gogdl(&public, platform);
    let paths = GogPaths::derive(&app, &user_data, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        tools: root.path().join("tools"),
        bin: public.join("bin"),
    };
    let trace = Arc::new(Trace::default());
    let recorder = Arc::new(Recorder {
        lines: Mutex::new(Vec::new()),
        runner_log: Mutex::new(Vec::new()),
        trace: trace.clone(),
    });
    let emitter = Arc::new(RecordingEmitter::default());
    let ctx = GogCtx::new(
        launch_ctx(
            &app,
            &user_data,
            platform,
            public,
            Arc::new(FixedClock::new(CLOCK_START)),
            true,
            Sinks {
                recorder: recorder.clone(),
                ui,
                emitter: emitter.clone(),
            },
        ),
        paths,
        platform,
    )
    .with_http(Arc::new(NoNetwork));
    Quick {
        root,
        ctx,
        recorder,
        emitter,
        trace,
        roots,
    }
}

/// A scripted runner that answers `runs` `gogdl auth` runs with the real `auth-cached` transcript.
pub fn auth_cached_runner(trace: Arc<Trace>, runs: usize) -> Arc<ScriptRunner> {
    let one = json!({ "source": "real", "transcript": "auth-cached", "fragment": "recorded", "crlf": false,
        "exit": { "code": 0, "signal": null } });
    let case = json!({ "reply": vec![one; runs] });
    Arc::new(ScriptRunner {
        replies: Mutex::new(
            replies_of("auth-cached", &case)
                .expect("the replies")
                .into(),
        ),
        calls: Mutex::new(Vec::new()),
        delivered: Mutex::new(Vec::new()),
        trace,
    })
}

/// The signed-in flag every library op past the sign-in check needs.
pub fn sign_in(ctx: &GogCtx) {
    store(ctx, GogStore::Config)
        .expect("config store")
        .set("isLoggedIn", Json::Bool(true))
        .expect("flag");
}
