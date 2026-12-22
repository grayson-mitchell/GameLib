//! The rig of the Rust replay of `golden/launch` (92-10 recorded it from the real `GOGGame.launch`, `getCyberpunkMods` and
//! `setCyberpunkModConfig`, D-13): one case in, a world seeded the way the oracle's `launchRig` seeded it, and the recorders
//! around it. `golden_launch.rs` (92-24) drives every case over it; `golden_hooks.rs` (92-26) drives `golden/hooks` over the same
//! world through [`RigSource`], the test `LaunchSource` of `GogHooks`.
//!
//! **The world.** A fake profile under a canonical temp root; the library game and its installed record from the case's `game`
//! (the folder is created unless the case says it is gone); the global settings from `settings`; the stored user from `user`;
//! the bundled gogdl and comet binaries the resolver looks for. gogdl and comet run on a [`ScriptedRunner`] (nothing is
//! spawned): gogdl answers the case's `reply` list in order, comet delivers the case's `cometChunks` and then waits to be
//! stopped. The launcher steps are [`ScriptedLaunchSteps`]: they answer what the TS rig's launcher answered, record each call in
//! the TS shape, and run the steps the TS ran for real (`getWineFlagsArray`, `isUmuSupported`) over a real
//! `GamelibLaunchSteps`.
//!
//! **The recorders.** One timeline across everything, as the oracle kept: each general log line carries the timeline length it
//! was written at (`step`). The golden's placeholders (`<HOME>`, `<TOOLS>`, `<BIN>`, `<CONFIG>`) are real directories while a case
//! runs and placeholders again in what is compared; the sentinel tokens of the synthetic `auth` answer are `<TOKEN>`.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_core::process::Pipe as CorePipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{global_settings_merged, SettingsFacts};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::launch::step::{Purpose, SelectArgs, SelectKind, SelectReply};
use gamelib_engine::sinks::EngineUi;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::elevation::{ElevatedFuture, ElevatedSpawn, ElevationError};
use gamelib_gog::launch::steps::{
    log_prefix_updated, prefix_updated_hook, CommandOutput, GameLogWriter, GamelibLaunchSteps,
    LaunchError, LaunchHosts, LaunchSteps, PrepareResult, WineCommandRequest, WinePrepareResult,
};
use gamelib_gog::launch::LaunchSource;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::library::LibraryEvent;
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::setup::{SetupSteps, StepFailed, WineCommand};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{
    golden_dir, host_form_value, plain_root, OrderedObject, HOST_WINDOWS, PATH_PLACEHOLDERS,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    app_name_from_command_parts, note_handler_verdict, ExecResult, RunnerCallArgs, RunnerHost,
    SpawnClassArg,
};
use gamelib_launch::runner::error_handler::HandlerVerdict;
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

pub const APP: &str = "1000000001";
pub const TITLE: &str = "Oracle Quest";
pub const CYBERPUNK: &str = "1423049311";
/// The sentinels the synthetic `auth` answer carries; the golden writes the two tokens as `<TOKEN>`.
pub const ACCESS: &str = "gamelib-oracle-access-token";
pub const REFRESH: &str = "gamelib-oracle-refresh-token";
pub const USER_ID: &str = "gamelib-oracle-user-id";
pub const USERNAME: &str = "gamelib-oracle-username";

/// The four sentinel values of a run (a test plants others).
#[derive(Debug, Clone)]
pub struct Sentinels {
    pub access: String,
    pub refresh: String,
    pub user_id: String,
    pub username: String,
}

impl Default for Sentinels {
    fn default() -> Sentinels {
        Sentinels {
            access: ACCESS.to_string(),
            refresh: REFRESH.to_string(),
            user_id: USER_ID.to_string(),
            username: USERNAME.to_string(),
        }
    }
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

/// The profile a case runs in and the placeholders the recording writes for it.
#[derive(Clone)]
pub struct Roots {
    pub root: PathBuf,
    pub home: PathBuf,
    pub config: PathBuf,
    pub tools: PathBuf,
    pub bin: PathBuf,
}

impl Roots {
    fn pairs(&self) -> Vec<(String, &'static str)> {
        let mut pairs: Vec<(String, &'static str)> = Vec::new();
        for (root, placeholder) in [
            (&self.config, "<CONFIG>"),
            (&self.tools, "<TOOLS>"),
            (&self.bin, "<BIN>"),
            (&self.home, "<HOME>"),
        ] {
            let real = root.to_string_lossy().into_owned();
            pairs.push((real.replace('/', "\\"), placeholder));
            pairs.push((real, placeholder));
        }
        pairs.sort_by_key(|(real, _)| std::cmp::Reverse(real.len()));
        pairs
    }

    /// What the replay recorded, in the golden's words.
    pub fn normalise(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (real, placeholder) in self.pairs() {
            out = out.replace(real.as_str(), placeholder);
        }
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
            .replace(&format!("<BIN>\\{}", node_arch()), "<BIN>/<ARCH>")
    }

    /// A golden's text with its placeholders made real.
    pub fn expand(&self, text: &str) -> String {
        text.replace("<CONFIG>", &self.config.to_string_lossy())
            .replace("<TOOLS>", &self.tools.to_string_lossy())
            .replace("<HOME>", &self.home.to_string_lossy())
    }

    pub fn normalise_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.normalise(text))
    }

    pub fn expand_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.expand(text))
    }
}

/// Whether the Rust side and the recording agree once both are in the host's path form (D-15, windows-latest run
/// 49049417490): the recordings are darwin runs replayed on every host, and on a Windows host the crate joins with `\`
/// where the recording has `/` after a placeholder. Both sides go through `host_form_value` with the one placeholder
/// list; on macOS and Linux that is the identity, so those legs stay byte-exact. Failure text keeps printing the raw
/// values, not the normalised ones.
pub fn same_on_host(got: &Value, want: &Value) -> bool {
    host_form_value(got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(want, PATH_PLACEHOLDERS, HOST_WINDOWS)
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

// ---------------------------------------------------------------------------------------------------------
// The recorders
// ---------------------------------------------------------------------------------------------------------

/// Everything the replay records, in the shape the TS recorded it (paths still real).
#[derive(Default)]
pub struct Recorded {
    pub timeline: Mutex<Vec<String>>,
    pub logs: Mutex<Vec<Value>>,
    pub writer_lines: Mutex<Vec<Value>>,
    pub comet_lines: Mutex<Vec<String>>,
    pub status_updates: Mutex<Vec<Value>>,
    pub dialogs: Mutex<Vec<Value>>,
    pub bus: Mutex<Vec<Value>>,
    pub store_writes: Mutex<Vec<Value>>,
}

impl Recorded {
    pub fn event(&self, text: impl Into<String>) {
        self.timeline.lock().unwrap().push(text.into());
    }

    fn clear(&self) {
        self.timeline.lock().unwrap().clear();
        self.logs.lock().unwrap().clear();
        self.writer_lines.lock().unwrap().clear();
        self.comet_lines.lock().unwrap().clear();
        self.status_updates.lock().unwrap().clear();
        self.dialogs.lock().unwrap().clear();
        self.bus.lock().unwrap().clear();
        self.store_writes.lock().unwrap().clear();
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn level_label(level: Level) -> &'static str {
    match level {
        Level::Debug => "DEBUG",
        Level::Info => "INFO",
        Level::Warning => "WARNING",
        Level::Error => "ERROR",
    }
}

fn game_target_value(target: &LogTarget) -> Value {
    match target {
        LogTarget::Game {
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
            match &batch.target {
                LogTarget::Game { .. } => {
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
                LogTarget::Runner(LogRunner::Comet) => {
                    for entry in batch.entries {
                        if let Entry::Raw(raw) = entry {
                            self.comet_lines.lock().unwrap().push(raw);
                            self.event("comet log");
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        let step = self.timeline.lock().unwrap().len();
        let prefix = prefix.as_str();
        self.logs.lock().unwrap().push(json!({
            "step": step,
            "level": level_name(level),
            "prefix": if prefix.is_empty() { Value::Null } else { json!(prefix) },
            "text": msg,
        }));
    }
}

impl FrontendEmitter for Recorded {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        match channel {
            "gameStatusUpdate" => {
                let update = args.first().cloned().unwrap_or(Value::Null);
                self.event(format!(
                    "frontend gameStatusUpdate {}",
                    update["status"].as_str().unwrap_or_default()
                ));
                self.status_updates.lock().unwrap().push(update);
            }
            "pushGameToLibrary" => {
                self.event("frontend pushGameToLibrary");
                self.bus
                    .lock()
                    .unwrap()
                    .push(json!({ "channel": channel, "args": args }));
            }
            _ => {}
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
// The scripted runner
// ---------------------------------------------------------------------------------------------------------

/// One scripted gogdl reply: what the child prints and how it exits, or an abort.
struct Reply {
    chunks: Vec<(CorePipe, String)>,
    code: Option<i64>,
    abort: bool,
}

/// Which sentinel each `<TOKEN>` of a text stands for: every one is the access token unless the case names the order.
fn expand_tokens(text: &str, tokens: &Sentinels, order: &[&str]) -> String {
    let pick = |which: &str| match which {
        "refresh" => tokens.refresh.clone(),
        _ => tokens.access.clone(),
    };
    let mut seen = 0;
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<TOKEN") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail.find('>').map_or(tail.len(), |e| e + 1);
        let token = &tail[..end];
        if token == "<TOKEN>" {
            out.push_str(&pick(order.get(seen).copied().unwrap_or("access")));
            seen += 1;
        } else {
            // `<TOKEN:a-b>` and `<TOKEN:a->`: a slice of the access token.
            let range = token.trim_start_matches("<TOKEN:").trim_end_matches('>');
            let (from, to) = range.split_once('-').unwrap_or((range, ""));
            let from: usize = from.parse().unwrap_or(0);
            let to: usize = to.parse().unwrap_or(tokens.access.len());
            out.push_str(&tokens.access[from..to.min(tokens.access.len())]);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out.replace("<USER_ID>", &tokens.user_id)
}

fn replies_of(case: &Value, tokens: &Sentinels) -> Vec<Reply> {
    case["reply"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|reply| {
            if reply["source"] == "abort" || reply["abort"] == json!(true) {
                return Reply {
                    chunks: Vec::new(),
                    code: None,
                    abort: true,
                };
            }
            let chunks = reply["chunks"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|chunk| {
                    let pipe = match chunk["pipe"].as_str() {
                        Some("stdout") => CorePipe::Stdout,
                        _ => CorePipe::Stderr,
                    };
                    let text = chunk["text"].as_str().unwrap_or_default();
                    // The access token is `access_token` and `session_id`, the refresh token its own field.
                    let text = text
                        .replace(
                            "\"refresh_token\":\"<TOKEN>\"",
                            "\"refresh_token\":\"\u{0}R\"",
                        )
                        .replace(
                            "\"access_token\":\"<TOKEN>\"",
                            "\"access_token\":\"\u{0}A\"",
                        )
                        .replace("\"session_id\":\"<TOKEN>\"", "\"session_id\":\"\u{0}A\"")
                        .replace("\u{0}R", &tokens.refresh)
                        .replace("\u{0}A", &tokens.access)
                        .replace("<USER_ID>", &tokens.user_id);
                    (pipe, text)
                })
                .collect();
            Reply {
                chunks,
                code: reply["exit"]["code"].as_i64(),
                abort: false,
            }
        })
        .collect()
}

/// The runner both gogdl and comet go through. It records every call and answers like `callRunner` settles one.
pub struct ScriptedRunner {
    replies: Mutex<VecDeque<Reply>>,
    recorded: Arc<Recorded>,
    /// The launch context `call_runner` would note a run's handler verdict on.
    launch: Arc<LaunchCtx>,
    /// What the error handler "did" with the game's run: noted before the run answers, under the abort id the call
    /// names, as `call_runner` notes it. `None` notes nothing.
    pub verdict: Mutex<Option<HandlerVerdict>>,
    /// gogdl's calls, in order (comet's is kept apart).
    pub calls: Mutex<Vec<RunnerCallArgs>>,
    /// What each gogdl call settled with, in the golden's shape, and what each observer was delivered.
    pub exec_results: Mutex<Vec<Value>>,
    pub delivered: Mutex<Vec<Vec<String>>>,
    pub comet_call: Mutex<Option<RunnerCallArgs>>,
    comet_chunks: Vec<(CorePipe, String)>,
    comet_stop: tokio::sync::Notify,
    pub comet_unregistered: Mutex<bool>,
    pub comet_killed: Mutex<bool>,
    /// A comet that ignores the stop it is told (the bound test).
    pub comet_deaf: std::sync::atomic::AtomicBool,
    /// A case whose run the TS rejected (`runRunnerCommand` threw): once `auth` has answered, the bundled gogdl is gone, so the
    /// launch cannot even start and `run_gogdl` fails the way the production runner fails a run it cannot begin.
    break_gogdl_after_auth: Option<PathBuf>,
}

impl ScriptedRunner {
    fn is_comet(args: &RunnerCallArgs) -> bool {
        args.abort_id.as_deref() == Some("gog-comet")
    }
}

impl GogRunner for ScriptedRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            if Self::is_comet(&args) {
                self.recorded.event("comet spawn gog-comet");
                *self.comet_call.lock().unwrap() = Some(args.clone());
                for (pipe, text) in &self.comet_chunks {
                    sink.chunk(*pipe, text);
                }
                self.comet_stop.notified().await;
                return ExecResult {
                    stdout: String::new(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: Some(true),
                };
            }
            let observe = args.observe;
            let subcommand = args.command_parts.get(2).cloned().unwrap_or_default();
            // `gogdl save-sync` prints the timestamp it reached and the caller stores it as `<app>.<name>`: the store has no
            // callback, so the replay notes the write where the run that earned it ends (the hooks family's timeline has it).
            let stored_key = (subcommand == "save-sync")
                .then(|| {
                    let at = args.command_parts.iter().position(|p| p == "--name")?;
                    Some(format!(
                        "{}.{}",
                        args.command_parts.get(4)?,
                        args.command_parts.get(at + 1)?
                    ))
                })
                .flatten();
            self.recorded.event(format!("runner {subcommand}"));
            if let Some(verdict) = *self.verdict.lock().unwrap() {
                if subcommand == "launch" {
                    let key = args
                        .abort_id
                        .clone()
                        .filter(|id| !id.is_empty())
                        .unwrap_or_else(|| {
                            app_name_from_command_parts(&args.command_parts, RunnerName::Gog)
                        });
                    note_handler_verdict(&self.launch, &key, verdict);
                }
            }
            self.calls.lock().unwrap().push(args);
            // A launch no recording scripted (a difference's launch, which the TS never reached) exits cleanly, as the oracle's
            // `GAME_EXITED` reply does.
            let reply = self.replies.lock().unwrap().pop_front().or_else(|| {
                (subcommand == "launch").then(|| Reply {
                    chunks: Vec::new(),
                    code: Some(0),
                    abort: false,
                })
            });
            let Some(reply) = reply else {
                return ExecResult {
                    stdout: String::new(),
                    stderr: "no scripted reply".to_string(),
                    full_command: String::new(),
                    error: Some("no scripted reply".to_string()),
                    abort: None,
                };
            };
            let mut delivered = Vec::new();
            if observe && !reply.abort {
                for (pipe, text) in &reply.chunks {
                    sink.chunk(*pipe, text);
                    delivered.push(text.clone());
                }
            }
            self.delivered.lock().unwrap().push(delivered);
            if subcommand == "auth" {
                if let Some(path) = &self.break_gogdl_after_auth {
                    let _ = std::fs::remove_file(path);
                }
            }
            if reply.abort {
                self.exec_results.lock().unwrap().push(json!({
                    "stdout": "",
                    "stderr": "",
                    "fullCommand": "<REDACTED_BY_RUST>",
                    "abort": true,
                }));
                return ExecResult {
                    stdout: String::new(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: Some(true),
                };
            }
            let joined = |wanted: CorePipe| -> String {
                let text: String = reply
                    .chunks
                    .iter()
                    .filter(|(pipe, _)| *pipe == wanted)
                    .map(|(_, t)| t.as_str())
                    .collect();
                text.trim().to_string()
            };
            match reply.code {
                Some(code) if code != 0 => {
                    let message = format!("Process exited with code {code}");
                    self.exec_results.lock().unwrap().push(json!({
                        "stdout": "",
                        "stderr": message,
                        "fullCommand": "<REDACTED_BY_RUST>",
                        "error": message,
                    }));
                    ExecResult {
                        stdout: String::new(),
                        stderr: message.clone(),
                        full_command: String::new(),
                        error: Some(message),
                        abort: None,
                    }
                }
                _ => {
                    let (stdout, stderr) = (joined(CorePipe::Stdout), joined(CorePipe::Stderr));
                    self.exec_results.lock().unwrap().push(json!({
                        "stdout": stdout,
                        "stderr": stderr,
                        "fullCommand": "<REDACTED_BY_RUST>",
                    }));
                    if let Some(key) = stored_key.filter(|_| !stdout.is_empty()) {
                        self.recorded.event(format!("store.syncStore.set {key}"));
                    }
                    ExecResult {
                        stdout,
                        stderr,
                        full_command: String::new(),
                        error: None,
                        abort: None,
                    }
                }
            }
        })
    }

    fn abort_run(&self, _launch: &LaunchCtx, abort_id: &str) -> bool {
        if abort_id != "gog-comet" {
            return false;
        }
        if self.comet_deaf.load(std::sync::atomic::Ordering::SeqCst) {
            return true;
        }
        self.recorded.event("comet unregister");
        self.recorded.event("comet kill");
        *self.comet_unregistered.lock().unwrap() = true;
        *self.comet_killed.lock().unwrap() = true;
        self.comet_stop.notify_one();
        true
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted steps
// ---------------------------------------------------------------------------------------------------------

/// What the launcher steps record, in the TS shape.
#[derive(Default)]
pub struct StepRecords {
    pub launcher_calls: Mutex<Vec<Value>>,
    pub wine_commands: Mutex<Vec<Value>>,
    pub spawn_async: Mutex<Vec<Value>>,
    pub rust: Mutex<Vec<Value>>,
    /// How often the setup asked the engine step, and how often it released an engine.
    pub engine_steps: AtomicUsize,
    pub engine_releases: AtomicUsize,
}

/// No elevated launch is ever asked for (a case is a Mac or Linux game, or a Windows one with no setup).
struct NoElevation;

impl ElevatedSpawn for NoElevation {
    fn spawn<'a>(&'a self, _args: Vec<String>, _cwd: Option<String>) -> ElevatedFuture<'a> {
        Box::pin(async { Err(ElevationError::Spawn) })
    }
}

/// The Wine and engine side of `setup` for the two `setup--` cases: the engine step answers `skip` or `refused`, the Wine check
/// is true, and every call is recorded the way the TS rig recorded it.
struct RigSetup {
    records: Arc<StepRecords>,
    recorded: Arc<Recorded>,
    settings: Value,
    refused: bool,
}

impl SetupSteps for RigSetup {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.settings.clone()
    }

    fn engine_step<'a>(&'a self, args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        Box::pin(async move {
            self.records.engine_steps.fetch_add(1, Ordering::SeqCst);
            self.recorded.event("rust engine_launch_select");
            self.records.rust.lock().unwrap().push(json!([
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
                    "purpose": match args.purpose { Purpose::Setup => "setup", Purpose::Launch => "launch" },
                }]
            ]));
            SelectReply {
                kind: if self.refused {
                    SelectKind::Refused
                } else {
                    SelectKind::Skip
                },
                key: self.refused.then(|| format!("gog:{}", args.app_name)),
                selection: None,
                prefix: None,
                log_lines: Vec::new(),
                launch_settings: None,
            }
        })
    }

    fn launch_settings(&self, _key: &str, stored: &Value) -> Value {
        stored.clone()
    }

    fn end_engine_launch(&self, _key: &str) {
        self.records.engine_releases.fetch_add(1, Ordering::SeqCst);
    }

    fn check_wine<'a>(&'a self, app_name: &'a str, settings: &'a Value) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            self.recorded.event("rust launch_check_wine_before_launch");
            self.records.rust.lock().unwrap().push(json!([
                "launch_check_wine_before_launch",
                [{
                    "appName": app_name,
                    "runner": "gog",
                    "wineVersion": settings.get("wineVersion").cloned().unwrap_or(Value::Null),
                }]
            ]));
            true
        })
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move {
            self.recorded.event("launcher.verifyWinePrefix");
            self.records
                .launcher_calls
                .lock()
                .unwrap()
                .push(json!({ "step": "verifyWinePrefix", "args": { "gameSettings": settings } }));
            Ok(())
        })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>> {
        Box::pin(async move { Ok(path.to_string()) })
    }

    fn run_wine_command<'a>(
        &'a self,
        _command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move { Ok(()) })
    }
}

/// A launcher answer read with its keys in file order (a JS object keeps its insertion order, which the env merge shows).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Answer {
    Map(OrderedObject),
    Other(Value),
}

#[derive(serde::Deserialize)]
struct OnlyLauncher {
    launcher: BTreeMap<String, Answer>,
}

#[derive(serde::Deserialize)]
struct OnlyInput {
    input: OnlyLauncher,
}

/// The env answers of a case's launcher steps in the order the file lists their keys.
fn ordered_env_answers(name: &str) -> BTreeMap<String, Vec<(String, String)>> {
    let path = golden_dir("launch").join(format!("{name}.json"));
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<OnlyInput>(&text) else {
        return BTreeMap::new();
    };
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
        })
        .collect()
}

/// The launcher steps the TS rig scripted (`launchRig.ts`): the case's `launcher` answers, recorded in the TS shape. The two
/// steps the TS ran for real (`getWineFlagsArray`, `isUmuSupported`) are the production ones.
pub struct ScriptedLaunchSteps {
    ctx: GogCtx,
    real: GamelibLaunchSteps,
    input: Value,
    case_name: String,
    env_orders: BTreeMap<String, Vec<(String, String)>>,
    pub records: Arc<StepRecords>,
    recorded: Arc<Recorded>,
    windows_paths: bool,
}

impl ScriptedLaunchSteps {
    fn answer(&self, step: &str) -> Value {
        self.input["launcher"]
            .get(step)
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn call(&self, step: &str, args: Value) {
        // The TS timeline names the command runner's step without the launcher's prefix.
        if step.starts_with("commandRunner.") {
            self.recorded.event(step.to_string());
        } else {
            self.recorded.event(format!("launcher.{step}"));
        }
        self.records
            .launcher_calls
            .lock()
            .unwrap()
            .push(json!({ "step": step, "args": args }));
    }

    fn rust(&self, channel: &str, args: Value) {
        self.recorded.event(format!("rust {channel}"));
        self.records
            .rust
            .lock()
            .unwrap()
            .push(json!([channel, [args]]));
    }

    fn env_answer(&self, step: &str) -> Vec<(String, String)> {
        self.env_orders.get(step).cloned().unwrap_or_default()
    }

    fn deploy_output(&self) -> CommandOutput {
        let deploy = &self.input["deploy"];
        CommandOutput {
            stdout: deploy["stdout"].as_str().unwrap_or_default().to_string(),
            stderr: deploy["stderr"].as_str().unwrap_or_default().to_string(),
            code: None,
        }
    }
}

impl LaunchSteps for ScriptedLaunchSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.input["gameSettings"].clone()
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value {
        self.rust(
            "engine_launch_settings_get",
            json!({ "key": key, "stored": stored }),
        );
        stored.clone()
    }

    fn ask_force_uninstall<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, ()> {
        Box::pin(async move {
            self.rust(
                "launch_ask_force_uninstall",
                json!({ "runner": "gog", "appName": app_name }),
            );
        })
    }

    fn run_shutdown_helper<'a>(
        &'a self,
        _settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> SeamFuture<'a, ()> {
        Box::pin(async move {
            self.rust(
                "run_shutdown_helper",
                json!({ "commandParts": command_parts, "protonVerb": proton_verb }),
            );
        })
    }

    fn spawn_wineserver<'a>(&'a self, bin: &'a str, wine_prefix: &'a str) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            self.rust(
                "spawn_wineserver",
                json!({ "bin": bin, "winePrefix": wine_prefix }),
            );
            false
        })
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            self.rust(
                "engine_bottle_kill_wineserver",
                json!({ "bottleName": bottle, "wineserverBin": wineserver }),
            );
            true
        })
    }

    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>> {
        Box::pin(async move {
            // The one case the hooks family recorded with a rejection in the launch's settings step: `launch_settings` answers a
            // value (it cannot fail), so the first step that can fail is where the replay stands the rejection (the exception
            // path itself is `launch::launch`'s, replayed by `golden/launch`).
            if self.case_name == "launch--darwin--exception" {
                return Err(LaunchError::new("Error: synthetic engine settings failure"));
            }
            self.call(
                "prepareLaunch",
                json!({
                    "gameSettings": settings,
                    "logWriter": log.target_value(),
                    "gameInfo": game_info,
                }),
            );
            let answer = self.answer("prepareLaunch");
            let success = answer["success"].as_bool().unwrap_or(true);
            Ok(PrepareResult {
                success,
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
                json!({ "wrapperEnv": { "appName": app_name, "appRunner": "gog" } }),
            );
            Ok(self.env_answer("setupWrapperEnvVars"))
        })
    }

    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            self.call(
                "setupEnvVars",
                json!({ "gameSettings": settings, "installPath": install_path }),
            );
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
                json!({ "appName": app_name, "runner": "gog" }),
            );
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
            self.call("setupWrappers", json!({ "gameSettings": settings }));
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
                    "game": { "appName": app_name, "runner": "gog" },
                    "logWriter": log.target_value(),
                }),
            );
            let answer = self.answer("prepareWineLaunch");
            if answer != json!("real") {
                let success = answer["success"].as_bool().unwrap_or(true);
                return Ok(WinePrepareResult {
                    success,
                    failure_reason: answer["failureReason"].as_str().map(str::to_string),
                    env_vars: answer["envVars"]
                        .as_object()
                        .map(|map| {
                            map.iter()
                                .map(|(k, v)| {
                                    (k.clone(), v.as_str().unwrap_or_default().to_string())
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
            // The prepare step of the two `setup--` cases: Rust's begin half, the store's hook, Rust's finish half.
            let info = gamelib_gog::library::overlay::game_info(&self.ctx, app_name)
                .map(|info| info.to_value())
                .unwrap_or(Value::Null);
            let stored = self.input["gameSettings"].clone();
            self.rust(
                "launch_prepare_wine_begin",
                json!({
                    "runner": "gog",
                    "appName": app_name,
                    "title": info["title"],
                    "canRunOffline": false,
                    "folderName": info["folder_name"],
                    "storedSettings": stored,
                }),
            );
            log.write_entry("info", &[json!("synthetic wine prepare, first half")]);
            log_prefix_updated(&self.ctx, false);
            let setup = RigSetup {
                records: self.records.clone(),
                recorded: self.recorded.clone(),
                settings: stored.clone(),
                refused: self.case_name.contains("engine-refused"),
            };
            prefix_updated_hook(
                &self.ctx,
                &setup,
                &NoElevation,
                self.windows_paths,
                app_name,
                // The synthetic begin half answers the stored settings and marks no folder.
                &stored,
                None,
            )
            .await?;
            self.rust(
                "launch_prepare_wine_finish",
                json!({
                    "runner": "gog",
                    "appName": app_name,
                    "title": info["title"],
                    "installPath": info["install"]["install_path"],
                    "folderName": info["folder_name"],
                    "settings": stored,
                    "storedSettings": stored,
                    "prefixUpdated": true,
                    "mergesTier1Env": true,
                    "isGog": true,
                }),
            );
            log.write_entry("info", &[json!("synthetic wine prepare, second half")]);
            Ok(WinePrepareResult {
                success: true,
                failure_reason: None,
                env_vars: vec![("WINEPREFIX".to_string(), "/opt/oracle-prefix".to_string())],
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
                json!({ "appName": app_name, "runner": "gog" }),
            );
            Ok(self.input["umuId"]["id"].as_str().map(str::to_string))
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
            self.rust(
                "knownfix_launch_overrides",
                json!({ "appName": app_name, "runner": "gog", "installPath": install_path }),
            );
            Ok(self
                .input
                .get("knownFix")
                .and_then(|fix| fix.get("value"))
                .cloned()
                .unwrap_or_else(|| json!({ "launchArgs": [] })))
        })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, LaunchError>> {
        Box::pin(async move {
            self.call(
                "commandRunner.getWinePath",
                json!({ "path": path, "variant": "win", "gameSettings": settings }),
            );
            Ok(self.input["winePath"].as_str().unwrap_or(path).to_string())
        })
    }

    fn run_wine_command<'a>(
        &'a self,
        request: WineCommandRequest,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded
                .event(format!("wine {}", request.command_parts.join(" ")));
            self.records.wine_commands.lock().unwrap().push(json!({
                "commandParts": request.command_parts,
                "wait": request.wait,
                "gameSettings": request.game_settings,
                "gameInstallPath": request.game_install_path,
                "startFolder": request.start_folder,
            }));
            Ok(self.deploy_output())
        })
    }

    fn spawn_command<'a>(
        &'a self,
        bin: &'a str,
        args: &'a [String],
        cwd: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded.event(format!("spawnAsync {bin}"));
            self.records.spawn_async.lock().unwrap().push(json!({
                "bin": bin,
                "args": args,
                "opts": { "cwd": cwd },
            }));
            Ok(self.deploy_output())
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------------------

pub struct World {
    pub ctx: GogCtx,
    pub recorded: Arc<Recorded>,
    pub records: Arc<StepRecords>,
    pub runner: Arc<ScriptedRunner>,
    pub steps: Arc<ScriptedLaunchSteps>,
    pub roots: Roots,
    pub host: RunnerHost,
    pub platform: Platform,
    pub shutdown: Shutdown,
    pub tokens: Sentinels,
    pub app: String,
    pub input: Value,
    _tmp: tempfile::TempDir,
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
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

/// The bundled gogdl the resolver looks for, for `platform` under `public/bin/<arch>`.
fn bundled_gogdl(public: &Path, platform: Platform) -> PathBuf {
    let base = public.join("bin").join(node_arch());
    match platform {
        Platform::Mac => base.join("darwin").join("gogdl/gogdl"),
        Platform::Linux => base.join("linux").join("gogdl"),
        Platform::Windows => base.join("win32").join("gogdl.exe"),
    }
}

/// The bundled gogdl and comet the resolver looks for, for `platform` under `public/bin/<arch>`.
fn write_bundled(public: &Path, platform: Platform) {
    let base = public.join("bin").join(node_arch());
    let (dir, gogdl, comet) = match platform {
        Platform::Mac => (base.join("darwin"), "gogdl/gogdl", "comet"),
        Platform::Linux => (base.join("linux"), "gogdl", "comet"),
        Platform::Windows => (base.join("win32"), "gogdl.exe", "comet.exe"),
    };
    for file in [gogdl, comet] {
        write(&dir.join(file), "");
    }
}

pub fn platform_of(golden: &Value) -> Result<Platform, String> {
    match golden["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("win32") => Ok(Platform::Windows),
        Some("linux") => Ok(Platform::Linux),
        other => Err(format!("a platform of {other:?}")),
    }
}

/// The text of a comet chunk, with the tokens the golden wrote as `<TOKEN>` put back.
fn comet_chunks_of(name: &str, input: &Value, tokens: &Sentinels) -> Vec<(CorePipe, String)> {
    // The chunks that name both tokens: `refresh <TOKEN> ok, access <TOKEN>` is the refresh token, then the access token.
    let order: &[&str] = if name.ends_with("comet-redacts-token-substrings") {
        &["access", "access", "refresh", "access"]
    } else {
        &[]
    };
    let mut seen = 0usize;
    input["cometChunks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|chunk| {
            let pipe = match chunk["pipe"].as_str() {
                Some("stdout") => CorePipe::Stdout,
                _ => CorePipe::Stderr,
            };
            let text = chunk["text"].as_str().unwrap_or_default();
            let count = text.matches("<TOKEN>").count();
            let expanded = expand_tokens(text, tokens, order.get(seen..).unwrap_or(&[]));
            seen += count;
            (pipe, expanded)
        })
        .collect()
}

/// Builds the world of one case.
pub fn build_world(
    name: &str,
    golden: &Value,
    tokens: Sentinels,
    seed_comet_chunks: Option<Vec<(CorePipe, String)>>,
) -> Result<World, String> {
    build_world_on_clock(
        name,
        golden,
        tokens,
        seed_comet_chunks,
        Arc::new(SystemClock),
    )
}

/// [`build_world`] with the engine reading `clock`, for a test that fixes how long a run took.
pub fn build_world_on_clock(
    name: &str,
    golden: &Value,
    tokens: Sentinels,
    seed_comet_chunks: Option<Vec<(CorePipe, String)>>,
    clock: Arc<dyn Clock>,
) -> Result<World, String> {
    let input = golden["input"].clone();
    let platform = platform_of(golden).map_err(|e| format!("{name}: {e}"))?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    // Canonicalisation stays. On Windows `canonicalize` answers a verbatim `\\?\C:\...` path, under which a `/` join, as in
    // the darwin-platform hook tests' manifest join (windows_paths=false), is not a separator, so the root is its plain form
    // (the same text on macOS and Linux). G-92.2-CI-2.
    let canonical = tmp.path().canonicalize().map_err(|e| e.to_string())?;
    let root = PathBuf::from(plain_root(&canonical.to_string_lossy()));
    let home = root.join("home");
    let app_folder = root.join("app");
    let public = root.join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app_folder, &public, &user_data, &root.join("tools")] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled(&public, platform);
    let tools = root.join("tools");
    let paths = GogPaths::derive(&app_folder, &user_data, &tools);
    let roots = Roots {
        root: root.clone(),
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        tools: tools.clone(),
        bin: public.join("bin"),
    };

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
    let online = input["online"].as_bool().unwrap_or(true);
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
        .with_online(online)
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

    let comet_chunks = match seed_comet_chunks {
        Some(chunks) => chunks,
        None => comet_chunks_of(name, &input, &tokens),
    };
    let runner = Arc::new(ScriptedRunner {
        launch: launch.clone(),
        verdict: Mutex::new(None),
        replies: Mutex::new(replies_of(golden, &tokens).into()),
        recorded: recorded.clone(),
        calls: Mutex::new(Vec::new()),
        exec_results: Mutex::new(Vec::new()),
        delivered: Mutex::new(Vec::new()),
        comet_call: Mutex::new(None),
        comet_chunks,
        comet_stop: tokio::sync::Notify::new(),
        comet_unregistered: Mutex::new(false),
        comet_killed: Mutex::new(false),
        comet_deaf: std::sync::atomic::AtomicBool::new(false),
        // A run the TS rejected: `golden/launch`'s quirk (c), and the hooks family's `sync_saves--*--throws-*` (the save-sync
        // call rejects after `auth` answered).
        break_gogdl_after_auth: (input["quirk"]
            .as_str()
            .is_some_and(|q| q.starts_with("(c)"))
            || (name.starts_with("sync_saves--") && name.contains("--throws-")))
        .then(|| bundled_gogdl(&public, platform)),
    });
    let ctx = GogCtx::new(launch, paths, platform).with_runner(runner.clone());

    // The store writes the case watches: the installed list, as the TS rig recorded its `set`.
    let observed = recorded.clone();
    let observed_ctx = ctx.clone();
    ctx.library().observe(Arc::new(move |event| {
        if matches!(event, LibraryEvent::StoreSet("installedGamesStore", _)) {
            observed.event("store.installedGamesStore.set installed");
            let value = store(&observed_ctx, GogStore::Installed)
                .ok()
                .and_then(|s| s.get("installed"))
                .map(|list| list.to_value())
                .unwrap_or(Value::Null);
            observed.store_writes.lock().unwrap().push(
                json!({ "store": "installedGamesStore", "op": "set", "key": "installed", "value": value }),
            );
        }
    }));

    // --- the seeds ---------------------------------------------------------------------------------------
    let game = &input["game"];
    let app = game["appName"].as_str().unwrap_or(APP).to_string();
    let title = game["title"].as_str().unwrap_or(TITLE).to_string();
    let install_path = home.join("Games").join(&title);
    if game["folder"] != json!(false) {
        std::fs::create_dir_all(&install_path).map_err(|e| e.to_string())?;
    }
    let mut record = json!({
        "install_path": install_path.to_string_lossy(),
        "appName": app,
        "executable": "",
        "install_size": "1 GB",
        "is_dlc": false,
        "version": "1.0",
        "language": "en-US",
        "buildId": "1000",
        "installedDLCs": [],
        "installedWithDLCs": false,
    });
    if let Some(platform) = game.get("platform") {
        record["platform"] = platform.clone();
    }
    if let Some(cyberpunk) = game.get("cyberpunk") {
        record["cyberpunk"] = cyberpunk.clone();
    }
    let entry = json!({
        "runner": "gog",
        "app_name": app,
        "title": title,
        "art_cover": "",
        "art_square": "",
        "folder_name": title,
        "install": {},
        "is_installed": false,
        "canRunOffline": false,
    });
    cache(&ctx, GogCache::Library)
        .map_err(|_| "the library cache")?
        .set("games", Json::from(json!([entry])))
        .map_err(|e| format!("{e:?}"))?;
    store(&ctx, GogStore::Installed)
        .map_err(|_| "the installed store")?
        .set("installed", Json::from(json!([record])))
        .map_err(|e| format!("{e:?}"))?;
    refresh_installed(&ctx);
    // The stored user.
    match input["user"].as_str().map(str::to_string) {
        Some(kind) if kind == "no-username" => store(&ctx, GogStore::Config)
            .map_err(|_| "the config store")?
            .set(
                "userData",
                Json::from(json!({ "userId": tokens.user_id, "galaxyUserId": tokens.user_id })),
            )
            .map_err(|e| format!("{e:?}"))?,
        _ if input["user"] == json!(true) => store(&ctx, GogStore::Config)
            .map_err(|_| "the config store")?
            .set(
                "userData",
                Json::from(json!({
                    "userId": tokens.user_id,
                    "username": tokens.username,
                    "galaxyUserId": tokens.user_id,
                })),
            )
            .map_err(|e| format!("{e:?}"))?,
        _ => {}
    }
    // The REDmod tool and the mods a deploy case reads.
    let put_redmod = input.get("deploy").is_some();
    let put_mods = put_redmod || name == "redmod-list--darwin--mixed";
    if put_redmod {
        write(&install_path.join("tools/redmod/bin/redMod.exe"), "");
    }
    if put_mods {
        for modname in ["modA", "modB"] {
            write(
                &install_path.join("mods").join(modname).join("info.json"),
                "{}",
            );
        }
        write(&install_path.join("mods/modC/notes.txt"), "x");
        write(&install_path.join("mods/readme.txt"), "x");
    }
    // The umu runner in the profile (`defaultUmuPath`).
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
    let records = Arc::new(StepRecords::default());
    let steps = Arc::new(ScriptedLaunchSteps {
        ctx: ctx.clone(),
        real: GamelibLaunchSteps::new(ctx.clone(), hosts),
        input: roots.expand_value(&input),
        case_name: name.to_string(),
        env_orders: ordered_env_answers(name),
        records: records.clone(),
        recorded: recorded.clone(),
        windows_paths: platform == Platform::Windows,
    });
    // Seeding is not part of the case.
    recorded.clear();
    let _ = global_settings_merged(&ctx.launch.engine, &SettingsFacts::default());
    Ok(World {
        ctx,
        recorded,
        records,
        runner,
        steps,
        roots,
        host,
        platform,
        shutdown,
        tokens,
        app,
        input,
        _tmp: tmp,
    })
}

/// The golden's shape of one runner call (what the caller added: the runner's own log target is the call's, not compared).
pub fn call_value(args: &RunnerCallArgs, roots: &Roots) -> Value {
    let mut call = serde_json::Map::new();
    call.insert("commandParts".into(), json!(args.command_parts));
    call.insert(
        "runner".into(),
        json!({
            "name": args.runner.name.as_str(),
            "bin": args.runner.bin,
            "dir": args.runner.dir,
            "logPrefix": args.runner.log_prefix,
        }),
    );
    let own: Vec<Value> = args
        .log_targets
        .iter()
        .filter_map(|t| serde_json::to_value(t).ok())
        .filter(|t| t["target"]["kind"] != json!("runner"))
        .map(without_nulls)
        .collect();
    call.insert("logTargets".into(), Value::Array(own));
    call.insert("env".into(), json!(args.env.0));
    let game = matches!(args.spawn_class, SpawnClassArg::Game);
    if game {
        call.insert("wrappers".into(), json!(args.wrappers));
        call.insert("spawnClass".into(), json!("game"));
    }
    if args.observe {
        call.insert("observe".into(), json!(true));
        call.insert("streamId".into(), json!("<STREAM>"));
    }
    if args.skip_error_handler {
        call.insert("skipErrorHandler".into(), json!(true));
    }
    if let Some(prefix) = &args.log_message_prefix {
        call.insert("logMessagePrefix".into(), json!(prefix));
    }
    if let Some(id) = &args.abort_id {
        call.insert("abortId".into(), json!(id));
    }
    if let Some(LogSanitizer::GogAuth) = args.log_sanitizer {
        call.insert("logSanitizer".into(), json!("gogAuth"));
    }
    roots.normalise_value(&Value::Object(call))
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

// ---------------------------------------------------------------------------------------------------------
// The hooks' source
// ---------------------------------------------------------------------------------------------------------

/// What the shell hands `GogHooks` (`LaunchSource`), over a case's world: its context (the caller may have given it another
/// `Http`), the process hosts, the scripted launcher steps and `isCLINoGui`.
pub struct RigSource {
    pub ctx: Arc<GogCtx>,
    pub hosts: LaunchHosts,
    pub steps: Arc<ScriptedLaunchSteps>,
    pub cli_no_gui: bool,
}

impl RigSource {
    pub fn new(world: &World, ctx: GogCtx, cli_no_gui: bool) -> RigSource {
        RigSource {
            ctx: Arc::new(ctx),
            hosts: LaunchHosts {
                runner: world.host.clone(),
                ..LaunchHosts::default()
            },
            steps: world.steps.clone(),
            cli_no_gui,
        }
    }
}

impl LaunchSource for RigSource {
    fn ctx(&self) -> Option<Arc<GogCtx>> {
        Some(self.ctx.clone())
    }

    fn hosts(&self) -> LaunchHosts {
        self.hosts.clone()
    }

    fn cli_no_gui(&self) -> bool {
        self.cli_no_gui
    }

    fn steps(&self, _ctx: &Arc<GogCtx>, _hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        self.steps.clone()
    }
}
