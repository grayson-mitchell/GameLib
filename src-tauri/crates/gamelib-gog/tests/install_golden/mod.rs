//! The rig of the Rust replay of `golden/install` (92-11 recorded it from the real `GOGGame` and `setup`, D-13): one case in, a
//! world seeded the way the oracle's `installRig` seeded it, and the recorders around it. `golden_install.rs` (92-21) drives the
//! `install--` and `update--` cases over it; 92-23 adds its `PREFIXES_92_23` replay to that file and reuses the rig.
//!
//! **The partition.** Every case of `golden/install` belongs to one plan by its prefix ([`PREFIXES_92_16`] `setup--` and
//! `redist--` (replayed by `golden_setup.rs`), [`PREFIXES_92_21`], [`PREFIXES_92_23`]); a file with another prefix fails the
//! partition test naming it.
//!
//! **The seed.** A recording does not hold what the oracle seeded, so the world reads it back from what the case does hold: the
//! library game and its folder from the case's kind (the capture title, or the Windows build of `Bloody Hell`), the install
//! record from `installed.before`, the files of the install folder from `disk.install` (zero-filled, of the recorded size), the
//! gogdl manifest and redist folder a Windows setup walks when `disk.gogdlConfig` lists a file, the stored branch password from
//! `input.branchPassword`, the worker count from `input.maxWorkers`, the signed-in user unless `input.user` is `false`, and the
//! recorded HTTP exchanges (a response of status 0 is a transport failure; the builds body is the committed recording).
//!
//! **Time.** A case runs on a paused clock (`start_paused`): the permission notice's 3 s lead is virtual time, recorded as
//! `gap:<ms>` on the timeline.
#![allow(dead_code)]

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::{BoxFuture, Pipe as CorePipe};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::launch::step::{SelectArgs, SelectKind, SelectReply};
use gamelib_engine::sinks::EngineUi;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::elevation::{ElevatedFuture, ElevatedSpawn, ElevationError};
use gamelib_gog::game::{InstallPorts, PostInstall};
use gamelib_gog::http::Replay;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::library::LibraryEvent;
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::setup::{SetupSteps, StepFailed, WineCommand};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{
    fixtures_root, fragment, load_transcript_named, plain_root, Fragmentation, Pipe,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::move_install::scripted::{MoveCall, ScriptedMover, ScriptedRun};
use gamelib_launch::move_install::{MoveFuture, MoveSpawner, OnData, RunOutcome, StartFailure};
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::spawn_async::SpawnAsyncResult;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_safety::remove::{check_removal, remove_tree};
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Item, Outcome, Reason, RemoveReply, Reply as SafetyReply, Request};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

// ---------------------------------------------------------------------------------------------------------
// The partition
// ---------------------------------------------------------------------------------------------------------

/// The prefixes 92-16 replays (`golden_setup.rs`); `redist--darwin--offline` is 92-20's gate, replayed there too.
pub const PREFIXES_92_16: &[&str] = &["setup--", "redist--"];
/// The prefixes 92-21 replays.
pub const PREFIXES_92_21: &[&str] = &["install--", "update--"];
/// The prefixes 92-23 replays.
pub const PREFIXES_92_23: &[&str] = &["import--", "move--", "repair--", "uninstall--"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    P92_16,
    P92_21,
    P92_23,
}

/// The owner of a case, by name; `None` for a name with no known prefix.
pub fn owner_of(name: &str) -> Option<Owner> {
    let has = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
    if has(PREFIXES_92_16) {
        Some(Owner::P92_16)
    } else if has(PREFIXES_92_21) {
        Some(Owner::P92_21)
    } else if has(PREFIXES_92_23) {
        Some(Owner::P92_23)
    } else {
        None
    }
}

/// The capture title: the real game the 92-07 transcripts were taken of.
pub const APP: &str = "1313144493";
pub const TITLE: &str = "Capture Title";
pub const MAC_FOLDER: &str = "Hero_of_the_Kingdom_TLT3.app";
/// The Windows build the win32 cases install.
pub const WINDOWS_APP: &str = "1542190742";
pub const WINDOWS_TITLE: &str = "Bloody Hell";
/// The branch password the oracle stored (`BRANCH_SENTINEL`), `<TOKEN>` in a recording.
pub const BRANCH_SENTINEL: &str = "gamelib-oracle-branch-password";
/// The access and refresh tokens of the oracle's synthetic `auth` answer.
pub const ACCESS_SENTINEL: &str = "gamelib-oracle-access-token";
pub const REFRESH_SENTINEL: &str = "gamelib-oracle-refresh-token";

/// The app of the import cases that read a real `gogdl import` transcript, and its title.
pub const IMPORT_APP: &str = "1769415595";
pub const IMPORT_TITLE: &str = "Imported Title";
/// The folder name of the import app's library entry.
pub const IMPORT_FOLDER: &str = "Balrum.app";

/// The app a case installs or updates, and its title: the Windows build for the win32 cases and `windows-build`. A case of
/// 92-23 is the capture title's (the win32 ones are the capture title on a Windows platform), except the two imports of a real
/// transcript, which are Balrum's.
pub fn app_of(name: &str) -> (&'static str, &'static str) {
    if owner_of(name) == Some(Owner::P92_23) {
        return if name.starts_with("import--")
            && (name.ends_with("scratch-copy") || name.ends_with("empty-folder"))
        {
            (IMPORT_APP, IMPORT_TITLE)
        } else {
            (APP, TITLE)
        };
    }
    if name.contains("--win32--") || name == "install--darwin--windows-build" {
        (WINDOWS_APP, WINDOWS_TITLE)
    } else {
        (APP, TITLE)
    }
}

// ---------------------------------------------------------------------------------------------------------
// Roots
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
pub struct Roots {
    pub root: PathBuf,
    pub home: PathBuf,
    pub config: PathBuf,
    pub tools: PathBuf,
    pub bin: PathBuf,
}

impl Roots {
    pub fn normalise(&self, text: &str) -> String {
        let mut pairs: Vec<(String, &str)> = Vec::new();
        for (root, placeholder) in [
            (&self.config, "<CONFIG>"),
            (&self.tools, "<TOOLS>"),
            (&self.bin, "<BIN>"),
            (&self.home, "<HOME>"),
        ] {
            let real = root.to_string_lossy().into_owned();
            // A path the mover or a setup step built with Windows separators names the same folder.
            pairs.push((real.replace('/', "\\"), placeholder));
            pairs.push((real, placeholder));
        }
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        // A runner folder built with Windows separators names the same folder (`host_form` settles the rest).
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
            .replace(&format!("<BIN>\\{}", node_arch()), "<BIN>/<ARCH>")
    }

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

fn map_strings(value: &Value, f: &dyn Fn(&str) -> String) -> Value {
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

// ---------------------------------------------------------------------------------------------------------
// The recorder
// ---------------------------------------------------------------------------------------------------------

/// The log sink, the renderer's emitter, the sidecar's frames, the notification surface and the timeline.
#[derive(Default)]
pub struct Recorder {
    pub lines: Mutex<Vec<(String, String, String)>>,
    pub frames: Mutex<Vec<(String, Vec<Value>)>>,
    pub sidecar: Mutex<Vec<(String, Vec<Value>)>>,
    pub notices: Mutex<Vec<(String, String)>>,
    pub awaiting: Mutex<Vec<bool>>,
    pub observed_progress: Mutex<Vec<Value>>,
    pub timeline: Mutex<Vec<String>>,
    last: Mutex<Option<tokio::time::Instant>>,
}

/// The install stall watchdog's two taps.
impl gamelib_engine::install_observer::InstallObserver for Recorder {
    fn progress(&self, _app_name: &str, payload: &Value) {
        self.observed_progress.lock().unwrap().push(payload.clone());
    }

    fn awaiting_user(&self, _app_name: &str, awaiting: bool) {
        self.awaiting.lock().unwrap().push(awaiting);
    }
}

impl Recorder {
    /// Adds an event to the timeline, with the virtual time that passed since the last one as `gap:<ms>`.
    pub fn event(&self, text: String) {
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

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        self.sidecar
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

/// One question the install asked: title, message, buttons, and the answer it got.
pub type Asked = (String, String, Vec<String>, Option<usize>);

/// Answers the setup's question from a script, in order (then the safe decline), and records it on the timeline.
pub struct Dialogs {
    pub recorder: Arc<Recorder>,
    pub answers: Mutex<VecDeque<usize>>,
    pub asked: Mutex<Vec<Asked>>,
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

/// The shipped English catalogue, read as JSON.
fn shipped() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../public/locales/en/gamelib.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `i18next.t(key)` of the shipped English, with `{{title}}` filled in and nothing escaped.
pub fn english(key: &str, title: &str) -> String {
    let mut node = shipped();
    for part in key.strip_prefix("gamelib:").unwrap_or(key).split('.') {
        node = node[part].clone();
    }
    node.as_str()
        .unwrap_or_else(|| panic!("{key}: not in the shipped catalogue"))
        .replace("{{title}}", title)
}

// ---------------------------------------------------------------------------------------------------------
// The scripted runner
// ---------------------------------------------------------------------------------------------------------

/// The chunks a reply prints and the real transcript they come from (its id and how it was cut), when it is one.
type Printed = (Vec<(CorePipe, String)>, Option<(String, String)>);

/// One scripted reply: the chunks the child prints and how it exits, or an abort.
pub struct Reply {
    pub chunks: Vec<(CorePipe, String)>,
    pub code: Option<i64>,
    pub abort: bool,
    /// The real transcript this reply replays and how it was cut, when it is one.
    pub transcript: Option<(String, String)>,
}

impl Reply {
    fn stdout(&self) -> String {
        let text: String = self
            .chunks
            .iter()
            .filter(|(pipe, _)| *pipe == CorePipe::Stdout)
            .map(|(_, t)| t.as_str())
            .collect();
        text.trim_matches(is_js_space).to_string()
    }

    fn stderr(&self) -> String {
        let text: String = self
            .chunks
            .iter()
            .filter(|(pipe, _)| *pipe == CorePipe::Stderr)
            .map(|(_, t)| t.as_str())
            .collect();
        text.trim_matches(is_js_space).to_string()
    }
}

fn core_pipe(pipe: Pipe) -> CorePipe {
    match pipe {
        Pipe::Stdout => CorePipe::Stdout,
        Pipe::Stderr => CorePipe::Stderr,
    }
}

/// The replies of a case, in the order gogdl is run.
pub fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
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
                    transcript: None,
                });
            }
            let (chunks, transcript): Printed = match reply["transcript"].as_str() {
                Some(id) => {
                    let transcript = load_transcript_named(id);
                    let (mode, word) = match reply["fragment"].as_str() {
                        Some("line") => (Fragmentation::Line, "line"),
                        Some("whole") => (Fragmentation::Whole, "whole"),
                        Some("split-mid-line") => (Fragmentation::SplitMidLine, "split-mid-line"),
                        _ => (Fragmentation::Recorded, "recorded"),
                    };
                    let chunks = fragment(
                        &transcript.chunks,
                        mode,
                        reply["crlf"].as_bool().unwrap_or(false),
                    )
                    .into_iter()
                    .map(|c| (core_pipe(c.pipe), c.text))
                    .collect();
                    (chunks, Some((id.to_string(), word.to_string())))
                }
                None => (
                    reply["chunks"]
                        .as_array()
                        .ok_or_else(|| {
                            format!("{name}: a reply with neither a transcript nor chunks")
                        })?
                        .iter()
                        .map(|c| {
                            let pipe = match c["pipe"].as_str() {
                                Some("stdout") => CorePipe::Stdout,
                                Some("stderr") => CorePipe::Stderr,
                                other => {
                                    return Err(format!("{name}: a chunk's pipe is {other:?}"))
                                }
                            };
                            Ok((pipe, c["text"].as_str().unwrap_or("").to_string()))
                        })
                        .collect::<Result<_, String>>()?,
                    None,
                ),
            };
            Ok(Reply {
                chunks,
                code: reply["exit"]["code"].as_i64(),
                abort: false,
                transcript,
            })
        })
        .collect()
}

/// A [`GogRunner`] that records every call it is handed and answers the scripted reply, the way `callRunner` settles one.
pub struct ScriptRunner {
    replies: Mutex<VecDeque<Reply>>,
    pub calls: Mutex<Vec<RunnerCallArgs>>,
    recorder: Arc<Recorder>,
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
            // `runner download`: the gogdl subcommand, behind `--auth-config-path <auth.json>`.
            self.recorder.event(format!(
                "runner {}",
                args.command_parts.get(2).map_or("", String::as_str)
            ));
            self.calls.lock().unwrap().push(args);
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
                _ => ExecResult {
                    stdout: reply.stdout(),
                    stderr: reply.stderr(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                },
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The scripted ports
// ---------------------------------------------------------------------------------------------------------

/// The elevated launch: answers the recorded codes in order, and records what it was handed.
pub struct ScriptedSpawn {
    pub recorder: Arc<Recorder>,
    pub codes: Mutex<VecDeque<Value>>,
    pub calls: Mutex<Vec<(Vec<String>, Option<String>)>>,
    /// What a declined launch printed on stderr (the oracle's was one character, an uninstall's eight).
    pub declined_stderr: String,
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
                        self.declined_stderr.clone()
                    },
                    timed_out: false,
                    aborted: false,
                }),
                _ => Err(ElevationError::Spawn),
            }
        })
    }
}

/// The Wine and engine side: nothing of an install or update asks for an engine, and a Wine call is recorded.
pub struct ScriptedSteps {
    pub wine: Mutex<Vec<Value>>,
    pub settings: Value,
    /// A case of 92-23 records its Wine calls as the oracle did (`wine_calls`) and on the timeline.
    pub lifecycle: bool,
    pub recorder: Arc<Recorder>,
    pub wine_calls: Mutex<Vec<Value>>,
    /// What `winepath -w` answers, in order (then the path itself).
    pub winepaths: Mutex<VecDeque<String>>,
}

impl SetupSteps for ScriptedSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.settings.clone()
    }

    fn engine_step<'a>(&'a self, _args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        Box::pin(async move {
            SelectReply {
                kind: SelectKind::Skip,
                key: None,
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

    fn end_engine_launch(&self, _key: &str) {}

    fn check_wine<'a>(&'a self, _app_name: &'a str, _settings: &'a Value) -> SeamFuture<'a, bool> {
        Box::pin(async move { true })
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move { Ok(()) })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>> {
        Box::pin(async move {
            if !self.lifecycle {
                return Ok(path.to_string());
            }
            self.recorder.event("wine getWinePath".to_string());
            let answer = self
                .winepaths
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| path.to_string());
            self.wine_calls
                .lock()
                .unwrap()
                .push(json!({ "call": "getWinePath", "path": path, "answer": answer }));
            Ok(answer)
        })
    }

    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move {
            if self.lifecycle {
                self.recorder.event("wine runWineCommand".to_string());
                self.wine_calls.lock().unwrap().push(json!({
                    "call": "runWineCommand",
                    "commandParts": command.command_parts,
                    "wait": command.wait,
                    "gameSettingsWine": command.game_settings.get("wineVersion").cloned().unwrap_or(Value::Null),
                }));
            }
            self.wine.lock().unwrap().push(json!({
                "commandParts": command.command_parts,
                "startFolder": command.start_folder,
            }));
            Ok(())
        })
    }
}

/// A post-install script that was never asked for (no case is a Linux build).
pub struct NoPostInstall;

impl PostInstall for NoPostInstall {
    fn run<'a>(&'a self, _script: &'a str) -> SeamFuture<'a, Result<(), ()>> {
        Box::pin(async move { Err(()) })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The mover of the folder ops (92-23)
// ---------------------------------------------------------------------------------------------------------

/// The safety and process seam of the folder ops. The probe and each spawn are the case's scripted answers (a [`ScriptedMover`]);
/// a safety check answers the case's scripted refusal, or the real guard's verdict; a removal answers the case's scripted
/// failure, or really deletes through `gamelib-safety`, so the disk after is the guard's own. A spawn of the move that worked
/// makes its destination folder (a fake move moves nothing, and the library notes an install folder that is missing).
///
/// The mover only ever writes inside the case's profile (`root`): a destination built in Windows form is mapped back to the
/// host path of the same folder, and any other destination (relative on the host, outside the profile, or climbing out of it)
/// is refused, nothing is created, and the refusal is recorded so the case fails naming it (92-31).
pub struct LifecycleMover {
    recorder: Arc<Recorder>,
    /// The profile every folder this mover makes lies under.
    root: PathBuf,
    /// Destinations the mover refused to create, as the case handed them over.
    refusals: Mutex<Vec<String>>,
    inner: ScriptedMover,
    /// `input.safety` `check says no: <reason>`: the install target is refused with this reason.
    check_no: Option<Reason>,
    /// `input.safety` `remove answers failed`.
    remove_failed: bool,
    /// Every safety call, in order: its wire name and its request.
    pub safety: Mutex<Vec<(String, Value)>>,
}

impl LifecycleMover {
    pub fn new(
        recorder: Arc<Recorder>,
        root: PathBuf,
        inner: ScriptedMover,
        input: &Value,
    ) -> Result<LifecycleMover, String> {
        let safety = input["safety"].as_str().unwrap_or_default();
        let check_no = match safety.strip_prefix("check says no: ") {
            Some(reason) => Some(
                serde_json::from_value::<Reason>(json!(reason))
                    .map_err(|e| format!("a reason of {reason:?}: {e}"))?,
            ),
            None => None,
        };
        Ok(LifecycleMover {
            recorder,
            root,
            refusals: Mutex::new(Vec::new()),
            inner,
            check_no,
            remove_failed: safety == "remove answers failed",
            safety: Mutex::new(Vec::new()),
        })
    }

    /// The probe and spawn calls the mover made, in order.
    pub fn process_calls(&self) -> Vec<MoveCall> {
        self.inner.calls()
    }

    pub fn misses(&self) -> Vec<MoveCall> {
        self.inner.misses()
    }

    /// The destinations the mover refused to create (outside the profile, or relative on this host).
    pub fn refusals(&self) -> Vec<String> {
        self.refusals.lock().unwrap().clone()
    }

    /// The host path of a move's destination, if it lies inside the profile. A Windows-form spelling of a profile path (the
    /// `real.replace('/', "\\")` form [`Roots::normalise`] recognises) goes back to the host form; a path that is relative on
    /// this host, outside the profile, or climbs out through `..` is `None`.
    fn confine(&self, destination: &str) -> Option<PathBuf> {
        let root = self.root.to_string_lossy().into_owned();
        let windows_root = root.replace('/', "\\");
        let host_form = match destination.strip_prefix(windows_root.as_str()) {
            Some(rest) if rest.is_empty() || rest.starts_with('\\') => {
                format!("{root}{}", rest.replace('\\', "/"))
            }
            _ => destination.to_string(),
        };
        let path = PathBuf::from(host_form);
        let climbs = path.components().any(|c| matches!(c, Component::ParentDir));
        (path.is_absolute() && !climbs && path.starts_with(&self.root)).then_some(path)
    }

    pub fn unconsumed(&self) -> usize {
        self.inner.unconsumed()
    }

    fn items(request: &Request, verdict_of: impl Fn(&str) -> (Tri, Reason)) -> Vec<Item> {
        request
            .targets
            .iter()
            .map(|target| {
                let (verdict, reason) = verdict_of(&target.id);
                Item {
                    id: target.id.clone(),
                    verdict,
                    reason,
                    other_key: None,
                    is_link: false,
                    absent: false,
                }
            })
            .collect()
    }
}

/// The destination folder of a move that worked: the last word of an rsync or mv run, the second of a robocopy run.
fn destination_of(command: &str, args: &[String]) -> Option<String> {
    match command {
        "robocopy" => args.get(1).cloned(),
        "rsync" | "mv" => args.last().cloned(),
        _ => None,
    }
}

impl MoveSpawner for LifecycleMover {
    fn probe<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout: Duration,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(async move {
            self.recorder
                .event(format!("process {command} {}", args.join(" ")));
            self.inner.probe(command, args, timeout).await
        })
    }

    fn spawn<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        on_data: Option<OnData>,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(async move {
            self.recorder.event(format!("spawnAsync {command}"));
            let outcome = self.inner.spawn(command, args, on_data).await;
            let worked = match &outcome {
                Ok(run) => match command {
                    "robocopy" => run.code.is_some_and(|code| (0..8).contains(&code)),
                    _ => run.code == Some(0),
                },
                Err(_) => false,
            };
            if let (true, Some(destination)) = (worked, destination_of(command, args)) {
                match self.confine(&destination) {
                    Some(path) => {
                        let _ = std::fs::create_dir_all(path);
                    }
                    None => self.refusals.lock().unwrap().push(destination),
                }
            }
            outcome
        })
    }

    fn copy_complete<'a>(
        &'a self,
        _source: &'a str,
        _destination: &'a str,
    ) -> MoveFuture<'a, bool> {
        Box::pin(async { true })
    }

    fn check_removal<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, SafetyReply> {
        Box::pin(async move {
            self.recorder.event("rust safety_check_removal".to_string());
            self.safety.lock().unwrap().push((
                "safety_check_removal".to_string(),
                serde_json::to_value(request).unwrap(),
            ));
            if let Some(reason) = self.check_no {
                let items = Self::items(request, |id| {
                    if id == "install" {
                        (Tri::No, reason)
                    } else {
                        (Tri::Yes, Reason::Ok)
                    }
                });
                return SafetyReply {
                    overall: Tri::No,
                    items,
                };
            }
            check_removal(request, CaseMode::Auto)
        })
    }

    fn remove_tree<'a>(&'a self, request: &'a Request) -> MoveFuture<'a, RemoveReply> {
        Box::pin(async move {
            self.recorder.event("rust safety_remove_tree".to_string());
            self.safety.lock().unwrap().push((
                "safety_remove_tree".to_string(),
                serde_json::to_value(request).unwrap(),
            ));
            if self.remove_failed {
                return RemoveReply {
                    overall: Tri::Yes,
                    items: Self::items(request, |_| (Tri::Yes, Reason::Ok)),
                    outcome: Outcome::Failed,
                };
            }
            remove_tree(request, CaseMode::Auto)
        })
    }
}

/// The probe of a case's `rsync` kind (`input.rsync`), as the oracle scripted it.
fn probe_run(kind: &str) -> Option<ScriptedRun> {
    let version = |text: &str| {
        ScriptedRun::exiting(Some(0)).with_chunks(vec![(CorePipe::Stdout, text.to_string())])
    };
    match kind {
        "GNU" => Some(version("rsync  version 3.2.7  protocol version 31")),
        "openrsync" => Some(version("openrsync: protocol version 29")),
        "absent" => Some(ScriptedRun::exiting(Some(127))),
        "timed out" => Some(ScriptedRun::exiting(Some(0)).timing_out()),
        _ => None,
    }
}

/// The mover of a case: the probe by `input.rsync`, each recorded rsync, mv or robocopy spawn with its recorded exit code (and,
/// for a failed one, the recorded error as its stderr), the safety answers by `input.safety`.
pub fn mover_of(
    recorder: &Arc<Recorder>,
    root: &Path,
    case: &Value,
) -> Result<LifecycleMover, String> {
    let mut inner = ScriptedMover::new();
    if let Some(run) = case["input"]["rsync"].as_str().and_then(probe_run) {
        inner = inner.probing(run);
    }
    let error = case["result"]["returned"]["error"].as_str();
    for spawn in case["spawns"].as_array().into_iter().flatten() {
        if !["rsync", "mv", "robocopy"].contains(&spawn["command"].as_str().unwrap_or_default()) {
            continue;
        }
        let code = spawn["code"].as_i64().map(|c| c as i32);
        let mut run = ScriptedRun::exiting(code);
        if let (Some(error), Some(code)) = (error, code) {
            if code != 0 && spawn["command"] != "robocopy" {
                run = run.with_stderr(error);
            }
        }
        inner = inner.spawning(run);
    }
    LifecycleMover::new(recorder.clone(), root.to_path_buf(), inner, &case["input"])
}

// ---------------------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------------------

pub struct World {
    pub ctx: GogCtx,
    pub recorder: Arc<Recorder>,
    pub runner: Arc<ScriptRunner>,
    pub replay: Arc<Replay>,
    pub dialogs: Arc<Dialogs>,
    pub spawn: Arc<ScriptedSpawn>,
    pub steps: Arc<ScriptedSteps>,
    pub mover: Arc<LifecycleMover>,
    pub roots: Roots,
    pub platform: Platform,
    pub app: &'static str,
    pub title: &'static str,
    pub replies: Vec<(Option<(String, String)>, bool)>,
    _tmp: tempfile::TempDir,
}

impl World {
    /// The ports an install or update is handed.
    pub fn ports(&self) -> InstallPorts {
        InstallPorts {
            steps: self.steps.clone(),
            elevated: self.spawn.clone(),
            post_install: Arc::new(NoPostInstall),
            // `hostPath: 'posix'`: the oracle ran a Windows platform with POSIX paths.
            windows_paths: false,
        }
    }

    /// The gogdl run's host (the scripted runner reads none of it).
    pub fn host(&self) -> RunnerHost {
        RunnerHost::default()
    }

    /// `<HOME>/Games`: the install parent.
    pub fn games_root(&self) -> PathBuf {
        self.roots.home.join("Games")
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

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// What the oracle's `seedSetup` wrote: a v2 gogdl manifest with a script interpreter and two redistributables, the interpreter
/// in the redist folder and the redist manifest naming both.
fn seed_setup(ctx: &GogCtx, app: &str) {
    let paths = &ctx.paths;
    write(
        &paths.manifests_dir.join(app),
        &json!({
            "version": 2,
            "scriptInterpreter": true,
            "dependencies": ["MSVC2017", "MSVC2017_x64"],
            "products": [{ "productId": app }],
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

/// The HTTP a case recorded, as a `Replay`: a response of status 0 is a transport failure, and the builds body is the
/// committed recording (`recorded/real/builds-capture-title`).
fn replay_of(name: &str, case: &Value, dir: &Path) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"]
        .as_array()
        .ok_or_else(|| format!("{name}: http"))?
    {
        let mut item = exchange.clone();
        if item["response"]["status"] == json!(0) {
            item["networkError"] = json!(true);
        }
        // A test's own answer, written out where the replay reads bodies.
        if !exchange["response"]["json"].is_null() {
            let file = format!("own-{}.json", exchanges.len());
            std::fs::write(dir.join(&file), exchange["response"]["json"].to_string())
                .map_err(|e| format!("{name}: {file}: {e}"))?;
            item["response"]["bodyFile"] = json!(file);
        } else if let Some(file) = exchange["response"]["bodyFile"].as_str() {
            let from = fixtures_root()
                .join("recorded")
                .join("real")
                .join("builds-capture-title")
                .join(file);
            std::fs::copy(&from, dir.join(file)).map_err(|e| format!("{name}: {file}: {e}"))?;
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

/// The 92-07 layout a case names (`input.layout`): its `before` or `after` list, else none.
pub fn layout_of(case: &Value, which: &str) -> Result<Vec<Value>, String> {
    let Some(layout) = case["input"]["layout"].as_str() else {
        return Ok(Vec::new());
    };
    let path = fixtures_root()
        .join("layouts")
        .join(format!("{layout}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{layout}: {e}"))?;
    let file: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(file[which].as_array().cloned().unwrap_or_default())
}

/// The files the oracle's uninstall rig put under the install folder (relative to it), with their text: the recording's
/// `disk.install` is what was left after, so the files before come from the oracle's rig by the case's name.
fn uninstall_files(
    name: &str,
    case: &Value,
    _roots: &Roots,
) -> Result<Vec<(String, String)>, String> {
    let files = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(path, text)| (path.to_string(), text.to_string()))
            .collect()
    };
    let keep_saves = [
        ("Contents/Info.plist", "plist"),
        ("Contents/MacOS/game", "x"),
        ("saves/slot1.sav", "save"),
        ("data/a.bin", "a"),
    ];
    if case["input"]["layout"].is_string() || name.ends_with("--not-installed") {
        return Ok(Vec::new());
    }
    if name.contains("unins000") || name.starts_with("uninstall--win32--") {
        return Ok(files(&[("unins000.exe", "x"), ("game.exe", "x")]));
    }
    let mut seeded = files(&keep_saves);
    if name.ends_with("keep-saves-unreadable") {
        seeded.push(("a/b/saves/x.sav".to_string(), "x".to_string()));
    }
    Ok(seeded)
}

/// `chmod` of a folder (unix only: the unreadable-folder case is a unix permission).
#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
pub fn set_mode(_path: &Path, _mode: u32) {}

/// The world of one case, seeded.
pub fn build_world(name: &str, case: &Value) -> Result<World, String> {
    let platform = match case["platform"].as_str() {
        Some("darwin") => Platform::Mac,
        Some("win32") => Platform::Windows,
        Some("linux") => Platform::Linux,
        other => return Err(format!("{name}: a platform of {other:?}")),
    };
    let (app, title) = app_of(name);
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    // The canonical path: the guard answers canonical paths, and a recording's placeholders must map back to them. On Windows
    // `canonicalize` answers a verbatim `\\?\C:\...` path, under which a `/` join is an invalid name (os error 123), so the
    // root is its plain form (the same text on macOS and Linux).
    let canonical = tmp.path().canonicalize().map_err(|e| e.to_string())?;
    let root = PathBuf::from(plain_root(&canonical.to_string_lossy()));
    let home = root.join("home");
    let app_folder = root.join("app");
    let public = root.join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app_folder, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_gogdl(&public, platform);
    let tools = root.join("tools");
    let paths = GogPaths::derive(&app_folder, &user_data, &tools);
    let roots = Roots {
        root: root.clone(),
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        tools,
        bin: public.join("bin"),
    };
    // The worker count the oracle's settings held: `input.maxWorkers`, else what a recorded gogdl call was handed.
    let recorded_workers = case["runnerCalls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|call| {
            let words = call["commandParts"].as_array()?;
            let at = words.iter().position(|w| w == "--max-workers")?;
            words.get(at + 1)?.as_str()?.parse::<u64>().ok()
        })
        .next();
    if let Some(workers) = case["input"]["maxWorkers"].as_u64().or(recorded_workers) {
        write(
            &app_folder.join("config.json"),
            &json!({ "version": "v0", "defaultSettings": { "maxWorkers": workers } }).to_string(),
        );
    }

    let recorder = Arc::new(Recorder::default());
    gamelib_engine::testing::observe_installs_on_this_thread(recorder.clone());
    let shutdown = Shutdown::new();
    let clock = Arc::new(FixedClock::new(1_796_990_400_000));
    // A notice that cannot be shown (the oracle's notification threw) is a headless engine: no UI to ask.
    let notice_throws = case["input"]["noticeThrows"].as_bool().unwrap_or(false);
    let engine_ctx = EngineCtx::new(
        Arc::new(StoreHost::new()),
        clock,
        engine_platform(platform),
        EnginePaths {
            app_folder: app_folder.clone(),
            user_data: user_data.clone(),
            tools_path: roots.tools.clone(),
            user_home: home.clone(),
            temp: root.join("temp"),
        },
        shutdown.clone(),
    )
    .with_emitter(recorder.clone())
    .with_online(true);
    let engine = Arc::new(if notice_throws {
        engine_ctx
    } else {
        engine_ctx.with_ui(recorder.clone())
    });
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
        info_platform(platform),
        InfoPaths {
            app_folder: app_folder.clone(),
            user_data: user_data.clone(),
            temp: root.join("temp"),
            public_dir: Some(public),
        },
        "0.11.0".to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    let answers: Vec<usize> = case["input"]["dialogAnswers"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .collect()
        })
        .unwrap_or_default();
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

    let replies = replies_of(name, case)?;
    let reply_facts = replies
        .iter()
        .map(|r| (r.transcript.clone(), r.abort))
        .collect();
    let runner = Arc::new(ScriptRunner {
        replies: Mutex::new(replies.into()),
        calls: Mutex::new(Vec::new()),
        recorder: recorder.clone(),
    });
    let http_dir = root.join("http");
    std::fs::create_dir_all(&http_dir).map_err(|e| e.to_string())?;
    let replay = replay_of(name, case, &http_dir)?;
    let ctx = GogCtx::new(launch, paths, platform)
        .with_runner(runner.clone())
        .with_http(replay.clone());

    // The timeline's store write: the installed store, as the TS rig recorded its `set`.
    let observed = recorder.clone();
    ctx.library().observe(Arc::new(move |event| {
        if matches!(event, LibraryEvent::StoreSet("installedGamesStore", _)) {
            observed.event("store.installedGamesStore.set installed".to_string());
        }
    }));

    // --- the seeds ---------------------------------------------------------------------------------------
    let games_root = home.join("Games");
    let installed_before: Vec<Value> = case["installed"]["before"]
        .as_array()
        .map(|list| list.iter().map(|r| roots.expand_value(r)).collect())
        .unwrap_or_default();
    let is_update = name.starts_with("update--");
    let lifecycle = owner_of(name) == Some(Owner::P92_23);
    let folder_name = if app == IMPORT_APP {
        IMPORT_FOLDER
    } else if app == WINDOWS_APP {
        WINDOWS_TITLE
    } else if is_update || lifecycle {
        MAC_FOLDER
    } else {
        TITLE
    };
    let install_record = installed_before.first().cloned();
    let mut entry = json!({
        "runner": "gog",
        "app_name": app,
        "title": title,
        "art_cover": "",
        "art_square": "",
        "folder_name": folder_name,
        "install": install_record.clone().unwrap_or_else(|| json!({})),
        "is_installed": install_record.is_some(),
        "canRunOffline": false
    });
    // The cloud-save templates the library entry holds (`keep-saves-template`).
    if let Some(templates) = case["input"]["saveLocations"].as_array() {
        entry["gog_save_location"] = Value::Array(templates.clone());
    }
    if lifecycle && name.starts_with("uninstall--") {
        // What the oracle seeded before the uninstall, which the recording's `disk.install` (the files after) does not hold.
        for (relative, text) in uninstall_files(name, case, &roots)? {
            write(&games_root.join(MAC_FOLDER).join(relative), &text);
        }
        for file in layout_of(case, "before")? {
            let base = match file["root"].as_str() {
                Some("install") => games_root.join(MAC_FOLDER),
                _ => ctx.paths.gogdl_config_path.clone(),
            };
            let relative = file["path"].as_str().ok_or("a layout path")?;
            write(&base.join(relative), "x");
        }
        if let Some(unreadable) = case["input"]["unreadable"].as_str() {
            set_mode(&games_root.join(MAC_FOLDER).join(unreadable), 0o100);
        }
    } else {
        for file in case["disk"]["install"].as_array().into_iter().flatten() {
            let path = games_root.join(file["path"].as_str().ok_or("a disk path")?);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(
                &path,
                vec![0u8; file["bytes"].as_u64().unwrap_or(0) as usize],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    // The prefix an uninstaller runs in.
    let wine_prefix = (name.contains("unins000-")).then(|| home.join("prefix"));
    if let Some(prefix) = &wine_prefix {
        std::fs::create_dir_all(prefix).map_err(|e| e.to_string())?;
    }
    // An import imports a folder that is there (its files are gogdl's to read, which the scripted runner stands in for).
    if name.starts_with("import--") {
        std::fs::create_dir_all(
            roots.expand(case["input"]["folderPath"].as_str().unwrap_or_default()),
        )
        .map_err(|e| e.to_string())?;
    }
    // The game's own stored settings: its prefix, and the save folders an uninstall keeps (`<INSTALL>` is the install folder).
    let mut game_settings = json!({});
    if let Some(prefix) = &wine_prefix {
        game_settings["winePrefix"] = json!(prefix.to_string_lossy());
    }
    if let Some(saves) = case["input"]["gogSaves"].as_array() {
        let install = games_root.join(MAC_FOLDER).to_string_lossy().into_owned();
        game_settings["gogSaves"] = Value::Array(
            saves
                .iter()
                .map(|save| {
                    json!({
                        "name": save["name"],
                        "location": save["location"].as_str().unwrap_or_default().replace("<INSTALL>", &install),
                    })
                })
                .collect(),
        );
    }
    if case["disk"]["gogdlConfig"]
        .as_array()
        .is_some_and(|f| !f.is_empty())
    {
        seed_setup(&ctx, app);
    }
    if case["input"]["user"] != json!(false) {
        let config = store(&ctx, GogStore::Config).map_err(|_| "the config store")?;
        config
            .set("isLoggedIn", Json::Bool(true))
            .map_err(|e| e.to_string())?;
    }
    if case["input"]["branchPassword"].is_string() {
        store(&ctx, GogStore::PrivateBranches)
            .map_err(|_| "the private branches store")?
            .set(app, Json::Str(BRANCH_SENTINEL.to_string()))
            .map_err(|e| e.to_string())?;
    }
    cache(&ctx, GogCache::Library)
        .map_err(|_| "the library cache")?
        .set("games", Json::from(Value::Array(vec![entry])))
        .map_err(|e| e.to_string())?;
    if !installed_before.is_empty() {
        store(&ctx, GogStore::Installed)
            .map_err(|_| "the installed store")?
            .set("installed", Json::from(Value::Array(installed_before)))
            .map_err(|e| e.to_string())?;
    }
    refresh_installed(&ctx);
    // What the seed logged is not the case's.
    recorder.lines.lock().unwrap().clear();
    recorder.frames.lock().unwrap().clear();
    recorder.sidecar.lock().unwrap().clear();
    recorder.timeline.lock().unwrap().clear();

    let mut codes: Vec<Value> = case["input"]["spawnCodes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if codes.is_empty() && lifecycle {
        // A move's setup launch (and the elevated runs of an uninstall) answer what the oracle's `spawnAsync` answered.
        codes = case["spawns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["command"] == "powershell")
            .map(|s| s["code"].clone())
            .collect();
    }
    // `Elevated step exited with code <c> stderrLength=<n>`: a declined launch printed n characters.
    let declined_stderr = case["logs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line["text"].as_str())
        .find_map(|text| text.split_once("stderrLength=")?.1.parse::<usize>().ok())
        .map_or_else(|| "x".to_string(), |n| "x".repeat(n));
    let spawn = Arc::new(ScriptedSpawn {
        recorder: recorder.clone(),
        codes: Mutex::new(codes.into()),
        calls: Mutex::new(Vec::new()),
        declined_stderr,
    });
    let winepaths: VecDeque<String> = case["wine"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|call| call["call"] == "getWinePath")
        .filter_map(|call| call["answer"].as_str().map(|a| roots.expand(a)))
        .collect();
    let steps = Arc::new(ScriptedSteps {
        wine: Mutex::new(Vec::new()),
        settings: game_settings,
        lifecycle,
        recorder: recorder.clone(),
        wine_calls: Mutex::new(Vec::new()),
        winepaths: Mutex::new(winepaths),
    });
    let mover = Arc::new(mover_of(&recorder, &roots.root, case)?);
    Ok(World {
        ctx,
        recorder,
        runner,
        replay,
        dialogs,
        spawn,
        steps,
        mover,
        roots,
        platform,
        app,
        title,
        replies: reply_facts,
        _tmp: tmp,
    })
}
