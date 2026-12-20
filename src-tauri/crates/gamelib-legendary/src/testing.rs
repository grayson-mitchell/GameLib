//! Test seams behind the `testing` feature: the committed transcript and golden loaders and the
//! fragmentation the TypeScript oracle harness (`legendaryOracle/harness.ts`) uses, so a Rust replay cuts a
//! transcript exactly as the recording did. Never part of a shipped build.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::login_window::{
    CookieRead, LoginCookie, LoginFuture, LoginWindow, LoginWindowError, NavEvent,
    StorageClearReport, StorageCount,
};
use gamelib_core::process::Pipe as CorePipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_store::json::{Json, Obj};
use serde_json::{json, Value};

use crate::ctx::{
    GameSettingsSource, GameWineSettings, LegendaryCtx, MacArchProbe, MacArchVerdict,
    ThirdPartyInstaller,
};
use crate::runner::{EpicStatus, LegendaryRunner, SeamFuture};

/// The committed fixtures: `tests/fixtures` of this crate.
pub fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Which pipe a chunk arrived on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pipe {
    Stdout,
    Stderr,
}

/// One piece of output as a parser is handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub pipe: Pipe,
    pub text: String,
}

/// A committed transcript case: the chunks as captured and its `meta.json`.
#[derive(Debug, Clone)]
pub struct Transcript {
    pub case_id: String,
    pub chunks: Vec<Chunk>,
    pub meta: Value,
}

impl Transcript {
    /// Every chunk's text joined in arrival order (both pipes, as the TS `loadTranscript` does).
    pub fn text(&self) -> String {
        self.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    /// The text of one pipe, in arrival order (the unit `parserMatchCounts` counts over).
    pub fn pipe_text(&self, pipe: Pipe) -> String {
        self.chunks
            .iter()
            .filter(|c| c.pipe == pipe)
            .map(|c| c.text.as_str())
            .collect()
    }

    /// The recorded exit: a non-zero code or a signal is an errored run.
    pub fn errored(&self) -> bool {
        let exit = &self.meta["exit"];
        exit["code"].as_i64().is_some_and(|code| code != 0) || exit["signal"].is_string()
    }
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

/// Reads a transcript case directory (`chunks.json` and `meta.json`). Panics, naming the path, when a file is
/// missing or malformed: a test seam, not a runtime path.
pub fn load_transcript(case_dir: &Path) -> Transcript {
    let chunks = read_json(&case_dir.join("chunks.json"));
    let chunks = chunks
        .as_array()
        .unwrap_or_else(|| panic!("{}: chunks.json is not an array", case_dir.display()))
        .iter()
        .map(|chunk| Chunk {
            pipe: match chunk["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => panic!("{}: a chunk's pipe is {other:?}", case_dir.display()),
            },
            text: chunk["text"].as_str().unwrap_or("").to_string(),
        })
        .collect();
    Transcript {
        case_id: case_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        chunks,
        meta: read_json(&case_dir.join("meta.json")),
    }
}

/// A committed transcript by case id.
pub fn load_transcript_named(case_id: &str) -> Transcript {
    let dir = fixtures_root().join("transcripts").join(case_id);
    assert!(
        dir.is_dir(),
        "no transcript case {case_id} at {}",
        dir.display()
    );
    load_transcript(&dir)
}

/// Every committed transcript case id, sorted.
pub fn list_transcript_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(fixtures_root().join("transcripts"))
        .unwrap_or_else(|e| panic!("cannot list the transcripts: {e}"))
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    ids
}

/// A slice's `MANIFEST.json`: `(count, floor)` for `fixtures/<dir>/<slice>/MANIFEST.json`.
pub fn manifest_of(dir: &Path) -> (usize, usize) {
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let number = |key: &str| {
        manifest[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{}: MANIFEST.{key} is not a number", dir.display()))
            as usize
    };
    (number("count"), number("floor"))
}

/// A golden slice's directory: `fixtures/golden/<slice>`.
pub fn golden_dir(slice: &str) -> PathBuf {
    fixtures_root().join("golden").join(slice)
}

/// Every case file of a golden slice, sorted by name (the `MANIFEST.json` and a slice's `deltas.json` are not cases).
pub fn golden_cases(slice: &str) -> Vec<(String, Value)> {
    let dir = golden_dir(slice);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json" && name != "deltas.json")
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let case = read_json(&dir.join(&name));
            (name.trim_end_matches(".json").to_string(), case)
        })
        .collect()
}

/// A JSON object read with its entries in file order. `serde_json::Value` objects sort their keys here (the
/// `preserve_order` feature is off), and the argv builder's parameters follow the TS object's insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderedObject(pub Vec<(String, Value)>);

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

/// The `input` object of a golden case file with its keys in file order.
pub fn golden_case_input_in_order(slice: &str, case: &str) -> Vec<(String, Value)> {
    #[derive(serde::Deserialize)]
    struct WithInput {
        input: OrderedObject,
    }
    let path = golden_dir(slice).join(format!("{case}.json"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let parsed: WithInput = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} has no input object: {e}", path.display()));
    parsed.input.0
}

/// How a transcript is cut into the pieces a parser is handed (the TS `FragmentMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fragmentation {
    /// The chunks as captured.
    Recorded,
    /// Whole lines, one piece per line; the last partial line of a pipe at the end.
    Line,
    /// One piece per pipe, in the order the pipes first appeared.
    Whole,
    /// `Line`, with each line of two or more characters cut in half before its terminator.
    SplitMidLine,
}

impl Fragmentation {
    /// All four, in the order the oracle records them.
    pub const ALL: [Fragmentation; 4] = [
        Fragmentation::Recorded,
        Fragmentation::Line,
        Fragmentation::Whole,
        Fragmentation::SplitMidLine,
    ];
}

/// `text.replace(/\r?\n/g, '\r\n')`.
fn to_crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

/// Re-cuts `chunks` the way a pipe could have delivered them (`harness.ts` `fragment`). The text of each pipe,
/// joined, is the same in every mode; with `crlf` every `\n` is `\r\n`.
pub fn fragment(chunks: &[Chunk], mode: Fragmentation, crlf: bool) -> Vec<Chunk> {
    let source: Vec<Chunk> = chunks
        .iter()
        .map(|chunk| Chunk {
            pipe: chunk.pipe,
            text: if crlf {
                to_crlf(&chunk.text)
            } else {
                chunk.text.clone()
            },
        })
        .collect();
    match mode {
        Fragmentation::Recorded => source.into_iter().filter(|c| !c.text.is_empty()).collect(),
        Fragmentation::Whole => {
            let mut order: Vec<Pipe> = Vec::new();
            for chunk in &source {
                if !order.contains(&chunk.pipe) {
                    order.push(chunk.pipe);
                }
            }
            order
                .into_iter()
                .filter_map(|pipe| {
                    let text: String = source
                        .iter()
                        .filter(|c| c.pipe == pipe)
                        .map(|c| c.text.as_str())
                        .collect();
                    (!text.is_empty()).then_some(Chunk { pipe, text })
                })
                .collect()
        }
        Fragmentation::Line | Fragmentation::SplitMidLine => {
            let lines = split_lines(&source);
            if mode == Fragmentation::Line {
                return lines;
            }
            let mut out = Vec::new();
            for line in lines {
                let content = line
                    .text
                    .strip_suffix("\r\n")
                    .or_else(|| line.text.strip_suffix('\n'))
                    .unwrap_or(&line.text);
                let units = content.encode_utf16().count();
                if units < 2 {
                    out.push(line);
                    continue;
                }
                let cut = char_boundary_at_unit(&line.text, units / 2);
                out.push(Chunk {
                    pipe: line.pipe,
                    text: line.text[..cut].to_string(),
                });
                out.push(Chunk {
                    pipe: line.pipe,
                    text: line.text[cut..].to_string(),
                });
            }
            out
        }
    }
}

/// Lines per pipe (a line a recorded chunk cut is rejoined), the unterminated tail of a pipe at the end,
/// stdout before stderr.
fn split_lines(source: &[Chunk]) -> Vec<Chunk> {
    let mut lines = Vec::new();
    let mut held = [String::new(), String::new()];
    let slot = |pipe: Pipe| usize::from(pipe == Pipe::Stderr);
    for chunk in source {
        let held = &mut held[slot(chunk.pipe)];
        held.push_str(&chunk.text);
        while let Some(newline) = held.find('\n') {
            let rest = held.split_off(newline + 1);
            lines.push(Chunk {
                pipe: chunk.pipe,
                text: std::mem::replace(held, rest),
            });
        }
    }
    for pipe in [Pipe::Stdout, Pipe::Stderr] {
        let tail = std::mem::take(&mut held[slot(pipe)]);
        if !tail.is_empty() {
            lines.push(Chunk { pipe, text: tail });
        }
    }
    lines
}

/// The byte offset of the first character boundary at or after UTF-16 unit `unit` of `text` (the TS cut is in
/// code units; a transcript with a character outside the BMP cannot be cut inside its pair here).
fn char_boundary_at_unit(text: &str, unit: usize) -> usize {
    let mut seen = 0;
    for (offset, c) in text.char_indices() {
        if seen >= unit {
            return offset;
        }
        seen += c.len_utf16();
    }
    text.len()
}

// ---------------------------------------------------------------------------------------------------------
// The scripted runner (91-13, D-13): a LegendaryRunner that spawns nothing
// ---------------------------------------------------------------------------------------------------------

/// One answer of the scripted runner: the transcript case that replies to a call with this argv.
#[derive(Debug, Clone)]
pub struct RunnerScriptStep {
    /// The argv the call must carry, exactly. `None` matches any call.
    pub argv: Option<Vec<String>>,
    /// The subcommand the call must start with (the TS oracle's `match(parts) => parts[0] === sub`), checked
    /// alongside `argv` when both are set.
    pub subcommand: Option<String>,
    /// The committed transcript case that answers (the label of an inline one).
    pub transcript: String,
    /// A transcript the test built (a labelled synthetic one), which answers instead of the committed case.
    pub inline: Option<Transcript>,
    pub fragment: Fragmentation,
    /// A used step does not match again unless it repeats.
    pub repeat: bool,
    /// The run delivers its first piece and then waits until it is aborted (the oracle's aborted-run case aborts a
    /// run that is delivering; a hold makes the moment of the abort deterministic).
    pub hold_after_first_piece: bool,
}

impl RunnerScriptStep {
    /// The step answering `argv` with `transcript`, delivered as recorded.
    pub fn new(argv: &[&str], transcript: &str) -> RunnerScriptStep {
        RunnerScriptStep {
            argv: Some(argv.iter().map(|a| (*a).to_string()).collect()),
            subcommand: None,
            transcript: transcript.to_string(),
            inline: None,
            fragment: Fragmentation::Recorded,
            repeat: false,
            hold_after_first_piece: false,
        }
    }

    /// A step that answers the next call of `subcommand` with `transcript`, whatever its other words.
    pub fn for_subcommand(subcommand: &str, transcript: &str) -> RunnerScriptStep {
        RunnerScriptStep {
            argv: None,
            subcommand: Some(subcommand.to_string()),
            ..RunnerScriptStep::new(&[], transcript)
        }
    }

    /// Answers with a transcript the test built instead of a committed case.
    pub fn with_inline(mut self, transcript: Transcript) -> RunnerScriptStep {
        self.transcript = transcript.case_id.clone();
        self.inline = Some(transcript);
        self
    }

    pub fn repeating(mut self) -> RunnerScriptStep {
        self.repeat = true;
        self
    }

    pub fn fragmented(mut self, fragment: Fragmentation) -> RunnerScriptStep {
        self.fragment = fragment;
        self
    }

    pub fn held_after_first_piece(mut self) -> RunnerScriptStep {
        self.hold_after_first_piece = true;
        self
    }
}

/// The runner a flow replay is given in place of `call_runner` (the TS `createScriptedRunner` of 91-06). Each call
/// is recorded in the normalised shape the TS oracle recorded (`RecordedRunnerCall`: the argv, the runner with the
/// binary and directory as placeholders, the sorted env with paths normalised, the abort id, the log message
/// prefix, the log writers' targets and whether the caller observes) and answered from a named transcript: its
/// chunks go to the observer at the step's fragmentation, then the result is built the way the Rust runner builds
/// it (each pipe's raw text trimmed once; a non-zero exit is `Process exited with code N`, a signal `Process
/// terminated with signal S`).
///
/// An unscripted call is answered with an error and noted in [`ScriptedRunner::misses`]: a default answer would
/// hide a missing script.
pub struct ScriptedRunner {
    steps: Mutex<Vec<(RunnerScriptStep, bool)>>,
    calls: Mutex<Vec<Value>>,
    live: Mutex<HashMap<String, Vec<Arc<AtomicBool>>>>,
    aborted: Mutex<Vec<String>>,
    misses: Mutex<Vec<Vec<String>>>,
    /// How many runs have delivered their first piece and are held for an abort.
    held: AtomicUsize,
    /// Real text to its placeholder, applied to every env value and the working directory.
    normalise: Vec<(String, String)>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ScriptedRunner {
    pub fn new(
        script: Vec<RunnerScriptStep>,
        normalise: Vec<(String, String)>,
    ) -> Arc<ScriptedRunner> {
        Arc::new(ScriptedRunner {
            steps: Mutex::new(script.into_iter().map(|s| (s, false)).collect()),
            calls: Mutex::new(Vec::new()),
            live: Mutex::new(HashMap::new()),
            aborted: Mutex::new(Vec::new()),
            misses: Mutex::new(Vec::new()),
            held: AtomicUsize::new(0),
            normalise,
        })
    }

    /// Every call so far, in the recorded shape.
    pub fn calls(&self) -> Vec<Value> {
        locked(&self.calls).clone()
    }

    /// Every id [`ScriptedRunner::abort`] was given, in order.
    pub fn aborted_ids(&self) -> Vec<String> {
        locked(&self.aborted).clone()
    }

    /// How many runs have delivered their first piece and wait to be aborted (a step held with
    /// [`RunnerScriptStep::held_after_first_piece`]): an abort that must land mid-delivery waits for this.
    pub fn held_runs(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }

    /// The argv of every call no step answered.
    pub fn misses(&self) -> Vec<Vec<String>> {
        locked(&self.misses).clone()
    }

    /// The transcript of every step that was never used and does not repeat.
    pub fn unconsumed(&self) -> Vec<String> {
        locked(&self.steps)
            .iter()
            .filter(|(step, used)| !used && !step.repeat)
            .map(|(step, _)| step.transcript.clone())
            .collect()
    }

    /// The TS abort registry's `call(id)`: noted, and it ends every run delivering under that id.
    pub fn abort(&self, id: &str) {
        locked(&self.aborted).push(id.to_string());
        for flag in locked(&self.live).get(id).into_iter().flatten() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    fn text(&self, value: &str) -> String {
        self.normalise
            .iter()
            .fold(value.to_string(), |text, (real, placeholder)| {
                text.replace(real.as_str(), placeholder)
            })
    }

    fn recorded(&self, args: &RunnerCallArgs) -> Value {
        let mut env = serde_json::Map::new();
        let mut pairs: Vec<&(String, String)> = args.env.0.iter().collect();
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, value) in pairs {
            env.insert(key.clone(), Value::String(self.text(value)));
        }
        let mut call = serde_json::Map::new();
        call.insert("commandParts".into(), json!(args.command_parts));
        call.insert(
            "runner".into(),
            json!({
                "name": args.runner.name.as_str(),
                "logPrefix": args.runner.log_prefix,
                "bin": "<RUNNER_BIN>",
                "dir": args.runner.dir.as_ref().map(|_| "<RUNNER_DIR>"),
            }),
        );
        call.insert("env".into(), Value::Object(env));
        call.insert("abortId".into(), json!(args.abort_id));
        call.insert("logMessagePrefix".into(), json!(args.log_message_prefix));
        call.insert(
            "logWriters".into(),
            Value::Array(
                args.log_targets
                    .iter()
                    .map(|writer| serde_json::to_value(&writer.target).unwrap_or(Value::Null))
                    .collect(),
            ),
        );
        call.insert("observes".into(), json!(args.observe));
        // Only what the caller set, as the TS records it. A game launch always passes its wrapper list (an empty
        // array is still "set"); the store CLIs pass none.
        let is_game = args.spawn_class == gamelib_launch::runner::call_runner::SpawnClassArg::Game;
        if is_game || !args.wrappers.is_empty() {
            call.insert("wrappers".into(), json!(args.wrappers));
        }
        if is_game {
            call.insert("spawnClass".into(), json!("game"));
        }
        if args.skip_error_handler {
            call.insert("skipErrorHandler".into(), json!(true));
        }
        if let Some(track_key) = &args.track_key {
            call.insert("trackKey".into(), json!(track_key));
        }
        if let Some(cwd) = &args.cwd {
            call.insert("cwd".into(), json!(self.text(cwd)));
        }
        Value::Object(call)
    }

    fn take(&self, argv: &[String]) -> Option<RunnerScriptStep> {
        let mut steps = locked(&self.steps);
        for (step, used) in steps.iter_mut() {
            if *used && !step.repeat {
                continue;
            }
            if step.argv.as_deref().is_some_and(|want| want != argv) {
                continue;
            }
            if step
                .subcommand
                .as_deref()
                .is_some_and(|want| argv.first().map(String::as_str) != Some(want))
            {
                continue;
            }
            *used = true;
            return Some(step.clone());
        }
        None
    }
}

/// `trim()` of the pipe's raw text, the result's stream.
fn trimmed(pipe: Pipe, pieces: &[Chunk]) -> String {
    pieces
        .iter()
        .filter(|c| c.pipe == pipe)
        .map(|c| c.text.as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

impl LegendaryRunner for ScriptedRunner {
    /// An abort from an output handler ends the run that is delivering under `abort_id`: delivery stops at the next
    /// piece and the run answers `abort: true`, as the TS harness's abort hook does. `false` when no run is live under
    /// the id (the abort is still noted).
    fn abort_run(&self, _launch: &LaunchCtx, abort_id: &str) -> bool {
        let live = locked(&self.live).contains_key(abort_id);
        self.abort(abort_id);
        live
    }

    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            // The abort flag is registered before the call is visible, so an abort made the moment the call is
            // seen always reaches this run.
            let flag = Arc::new(AtomicBool::new(false));
            if let Some(id) = &args.abort_id {
                locked(&self.live)
                    .entry(id.clone())
                    .or_default()
                    .push(flag.clone());
            }
            let deregister = || {
                if let Some(id) = &args.abort_id {
                    let mut live = locked(&self.live);
                    if let Some(flags) = live.get_mut(id) {
                        flags.retain(|other| !Arc::ptr_eq(other, &flag));
                        if flags.is_empty() {
                            live.remove(id);
                        }
                    }
                }
            };
            locked(&self.calls).push(self.recorded(&args));
            let Some(step) = self.take(&args.command_parts) else {
                locked(&self.misses).push(args.command_parts.clone());
                deregister();
                let text = "unscripted legendary runner call".to_string();
                return ExecResult {
                    stdout: String::new(),
                    stderr: text.clone(),
                    full_command: String::new(),
                    error: Some(text),
                    abort: None,
                };
            };
            let transcript = match &step.inline {
                Some(inline) => inline.clone(),
                None => load_transcript_named(&step.transcript),
            };
            let pieces = fragment(&transcript.chunks, step.fragment, false);

            let mut delivered = 0;
            for piece in &pieces {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                sink.chunk(
                    match piece.pipe {
                        Pipe::Stdout => CorePipe::Stdout,
                        Pipe::Stderr => CorePipe::Stderr,
                    },
                    &piece.text,
                );
                delivered += 1;
                if step.hold_after_first_piece && delivered == 1 {
                    self.held.fetch_add(1, Ordering::SeqCst);
                    // A hold nobody ends would hang the test: give up after a bound, and the run then finishes
                    // as an ordinary one, which the comparison refuses.
                    let held = std::time::Instant::now();
                    while !flag.load(Ordering::SeqCst) && held.elapsed() < Duration::from_secs(20) {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                }
                // One turn between pieces, as a pipe read is its own task.
                tokio::task::yield_now().await;
            }
            deregister();
            let got = &pieces[..delivered];
            let stdout = trimmed(Pipe::Stdout, got);
            let stderr = trimmed(Pipe::Stderr, got);
            if flag.load(Ordering::SeqCst) {
                return ExecResult {
                    stdout,
                    stderr,
                    full_command: String::new(),
                    error: None,
                    abort: Some(true),
                };
            }
            let exit = &transcript.meta["exit"];
            let outcome = match (exit["signal"].as_str(), exit["code"].as_i64()) {
                (Some(signal), _) => Some(format!("Process terminated with signal {signal}")),
                (None, Some(code)) if code != 0 => Some(format!("Process exited with code {code}")),
                _ => None,
            };
            match outcome {
                Some(text) => ExecResult {
                    stdout,
                    stderr: text.clone(),
                    full_command: String::new(),
                    error: Some(text),
                    abort: None,
                },
                None => ExecResult {
                    stdout,
                    stderr,
                    full_command: String::new(),
                    error: None,
                    abort: None,
                },
            }
        })
    }
}

/// The Epic status check answered by a fixed value, counting how often it was asked (the TS oracle recorded each
/// `launch_epic_service_offline` ask).
pub struct ScriptedEpicStatus {
    offline: bool,
    asks: AtomicUsize,
}

impl ScriptedEpicStatus {
    pub fn new(offline: bool) -> Arc<ScriptedEpicStatus> {
        Arc::new(ScriptedEpicStatus {
            offline,
            asks: AtomicUsize::new(0),
        })
    }

    /// How many times the check was asked.
    pub fn asks(&self) -> usize {
        self.asks.load(Ordering::SeqCst)
    }
}

impl EpicStatus for ScriptedEpicStatus {
    fn offline(&self) -> SeamFuture<'_, bool> {
        self.asks.fetch_add(1, Ordering::SeqCst);
        let answer = self.offline;
        Box::pin(async move { answer })
    }
}

/// The EA and Ubisoft installer seam (91-14) answered by a script: a download that succeeds (it writes a stand-in
/// file, so the installer exists afterwards) or fails with a category, one signer answer for every check, and one
/// installer run per scripted exit code. Every download, check and run is recorded; a run with no matching step is
/// answered with an error and noted in [`ScriptedInstaller::misses`], because a default answer would hide a missing
/// script. A check with no scripted signer fails the same way (`unscripted`).
pub struct ScriptedInstaller {
    download_failure: Option<String>,
    signer_answer: Result<String, String>,
    signature_checks: Mutex<Vec<PathBuf>>,
    runs_script: Mutex<VecDeque<(Vec<String>, Option<i32>)>>,
    downloads: Mutex<Vec<(String, PathBuf)>>,
    runs: Mutex<Vec<(PathBuf, Vec<String>)>>,
    misses: Mutex<Vec<(PathBuf, Vec<String>)>>,
}

impl ScriptedInstaller {
    /// A seam whose downloads succeed and that has no installer run scripted.
    pub fn new() -> ScriptedInstaller {
        ScriptedInstaller {
            download_failure: None,
            signer_answer: Err("unscripted".to_string()),
            signature_checks: Mutex::new(Vec::new()),
            runs_script: Mutex::new(VecDeque::new()),
            downloads: Mutex::new(Vec::new()),
            runs: Mutex::new(Vec::new()),
            misses: Mutex::new(Vec::new()),
        }
    }

    /// Every download fails with `category` (the engine's `FetchError` text, `failed-to-get-headers`).
    pub fn failing_download(mut self, category: &str) -> ScriptedInstaller {
        self.download_failure = Some(category.to_string());
        self
    }

    /// Every signer check answers that `name` signed the file.
    pub fn signed_by(mut self, name: &str) -> ScriptedInstaller {
        self.signer_answer = Ok(name.to_string());
        self
    }

    /// Every signer check fails with `category` (`unsigned`, `unchecked`).
    pub fn failing_signature(mut self, category: &str) -> ScriptedInstaller {
        self.signer_answer = Err(category.to_string());
        self
    }

    /// Every file whose signer was asked for, in order.
    pub fn signature_checks(&self) -> Vec<PathBuf> {
        locked(&self.signature_checks).clone()
    }

    /// The next installer run, with exactly `argv`, exits with `code` (`None`: a run no exit code ended).
    pub fn answering(self, argv: &[&str], code: Option<i32>) -> ScriptedInstaller {
        locked(&self.runs_script)
            .push_back((argv.iter().map(|a| (*a).to_string()).collect(), code));
        self
    }

    /// Every `(url, destination)` asked for, in order.
    pub fn downloads(&self) -> Vec<(String, PathBuf)> {
        locked(&self.downloads).clone()
    }

    /// Every `(program, argv)` run, in order.
    pub fn runs(&self) -> Vec<(PathBuf, Vec<String>)> {
        locked(&self.runs).clone()
    }

    /// The runs no scripted step answered.
    pub fn misses(&self) -> Vec<(PathBuf, Vec<String>)> {
        locked(&self.misses).clone()
    }

    /// The scripted runs that never happened.
    pub fn unconsumed(&self) -> usize {
        locked(&self.runs_script).len()
    }
}

impl Default for ScriptedInstaller {
    fn default() -> Self {
        ScriptedInstaller::new()
    }
}

impl ThirdPartyInstaller for ScriptedInstaller {
    fn download<'a>(&'a self, url: &'a str, dest: &'a Path) -> SeamFuture<'a, Result<(), String>> {
        locked(&self.downloads).push((url.to_string(), dest.to_path_buf()));
        let answer = match &self.download_failure {
            Some(category) => Err(category.clone()),
            None => std::fs::write(dest, "a stand-in for a downloaded installer\n")
                .map_err(|_| "io".to_string()),
        };
        Box::pin(async move { answer })
    }

    fn signer<'a>(&'a self, program: &'a Path) -> SeamFuture<'a, Result<String, String>> {
        locked(&self.signature_checks).push(program.to_path_buf());
        let answer = self.signer_answer.clone();
        Box::pin(async move { answer })
    }

    fn run<'a>(
        &'a self,
        program: &'a Path,
        args: &'a [String],
    ) -> SeamFuture<'a, Result<Option<i32>, String>> {
        locked(&self.runs).push((program.to_path_buf(), args.to_vec()));
        let step = {
            let mut script = locked(&self.runs_script);
            match script.front() {
                Some((argv, _)) if argv.as_slice() == args => script.pop_front(),
                _ => None,
            }
        };
        let answer = match step {
            Some((_, code)) => Ok(code),
            None => {
                locked(&self.misses).push((program.to_path_buf(), args.to_vec()));
                Err("unscripted".to_string())
            }
        };
        Box::pin(async move { answer })
    }
}

/// The per-game settings seam answered by a script: `app name -> the wine facts`. An app with no entry is unavailable.
#[derive(Default)]
pub struct ScriptedGameSettings {
    entries: Mutex<HashMap<String, GameWineSettings>>,
}

impl ScriptedGameSettings {
    pub fn new() -> ScriptedGameSettings {
        ScriptedGameSettings::default()
    }

    /// Answers `settings` for `app_name`.
    pub fn with(self, app_name: &str, settings: GameWineSettings) -> ScriptedGameSettings {
        locked(&self.entries).insert(app_name.to_string(), settings);
        self
    }
}

impl GameSettingsSource for ScriptedGameSettings {
    fn wine_settings(&self, app_name: &str) -> Option<GameWineSettings> {
        locked(&self.entries).get(app_name).cloned()
    }
}

/// The Mac arch probe seam answered by a script: `app name -> verdict`. An app with no entry is inconclusive (`None`).
/// Every ask is recorded `(app, install path, executable)`, in order.
#[derive(Default)]
pub struct ScriptedMacArchProbe {
    verdicts: Mutex<HashMap<String, MacArchVerdict>>,
    asked: Mutex<Vec<(String, String, Option<String>)>>,
}

impl ScriptedMacArchProbe {
    pub fn new() -> ScriptedMacArchProbe {
        ScriptedMacArchProbe::default()
    }

    /// Answers `verdict` for `app_name`.
    pub fn with(self, app_name: &str, verdict: MacArchVerdict) -> ScriptedMacArchProbe {
        locked(&self.verdicts).insert(app_name.to_string(), verdict);
        self
    }

    /// What the sweep asked, in order.
    pub fn asked(&self) -> Vec<(String, String, Option<String>)> {
        locked(&self.asked).clone()
    }
}

impl MacArchProbe for ScriptedMacArchProbe {
    fn verdict<'a>(
        &'a self,
        app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        locked(&self.asked).push((
            app_name.to_string(),
            install_path.to_string(),
            executable.map(str::to_string),
        ));
        let verdict = locked(&self.verdicts).get(app_name).copied();
        Box::pin(async move { verdict })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The recording login window (91.1-09): the Rust twin of the oracle's `createRecordingLoginWindowSeam`
// ---------------------------------------------------------------------------------------------------------

/// A scripted, call-recording [`LoginWindow`], answering from the `input.seam` of a `golden/logout` case:
/// `{ open?, reads?, clears?, storage?, close? }` (see `loginWindowRig.ts`). Each call is recorded when it is MADE, in the
/// shape the TS rig recorded (`{ op, label, domain, nth, answer, ... }`), with names and domains only: a cookie value never
/// leaves the fake. A scripted rejection answers `Err(LoginWindowError("failed"))`, the seam's fixed word (the JS message
/// is only recorded). A call the script has no answer for answers `failed` too, as the rig rejected it.
pub struct RecordingLoginWindow {
    script: Value,
    calls: Mutex<Vec<Value>>,
    reads: Mutex<HashMap<String, usize>>,
    clears: Mutex<HashMap<String, usize>>,
    timeline: Mutex<Option<Arc<Mutex<Vec<String>>>>>,
    hang: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

fn rejection_of(scripted: &Value) -> Option<String> {
    scripted
        .get("rejects")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// The n-th answer of a sequence (a list, or one value), the last one repeating.
fn nth_of(scripted: Option<&Value>, nth: usize) -> Option<Value> {
    match scripted? {
        Value::Array(list) if list.is_empty() => None,
        Value::Array(list) => Some(list[nth.min(list.len()) - 1].clone()),
        one => Some(one.clone()),
    }
}

impl RecordingLoginWindow {
    pub fn from_script(script: &Value) -> RecordingLoginWindow {
        RecordingLoginWindow {
            script: script.clone(),
            calls: Mutex::new(Vec::new()),
            reads: Mutex::new(HashMap::new()),
            clears: Mutex::new(HashMap::new()),
            timeline: Mutex::new(None),
            hang: Mutex::new(None),
        }
    }

    /// Also notes each call (`seam.<op>` and the host of a cookie op) on a timeline shared with another recorder, so the order
    /// of window and runner calls can be compared.
    pub fn with_timeline(self, timeline: Arc<Mutex<Vec<String>>>) -> RecordingLoginWindow {
        *locked(&self.timeline) = Some(timeline);
        self
    }

    /// Makes every `cookies_for_domain` call record itself, tell `reached` and then never answer.
    pub fn hanging_on_reads(self, reached: Arc<tokio::sync::Notify>) -> RecordingLoginWindow {
        *locked(&self.hang) = Some(reached);
        self
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> Vec<Value> {
        locked(&self.calls).clone()
    }

    fn note(&self, call: Value, trace: String) {
        locked(&self.calls).push(call);
        if let Some(timeline) = locked(&self.timeline).as_ref() {
            locked(timeline).push(trace);
        }
    }

    /// Records `call` with `answer` and settles with `ok`, or with the fixed word when the script rejects or is silent.
    fn settle<T: Send + 'static>(
        &self,
        mut call: Value,
        trace: String,
        scripted: Option<Value>,
        what: &str,
        present: impl FnOnce(&Value) -> Option<(Value, T)>,
    ) -> LoginFuture<T> {
        let outcome: Result<T, LoginWindowError> = match scripted {
            None => {
                call["answer"] = json!({ "rejects": format!("unscripted seam call: {what}") });
                Err(LoginWindowError("failed"))
            }
            Some(value) => match rejection_of(&value) {
                Some(message) => {
                    call["answer"] = json!({ "rejects": message });
                    Err(LoginWindowError("failed"))
                }
                None => match present(&value) {
                    Some((answer, ok)) => {
                        call["answer"] = answer;
                        Ok(ok)
                    }
                    None => {
                        call["answer"] = json!({ "rejects": format!("malformed script: {what}") });
                        Err(LoginWindowError("failed"))
                    }
                },
            },
        };
        self.note(call, trace);
        Box::pin(async move { outcome })
    }
}

fn storage_count(value: &Value) -> Option<StorageCount> {
    match value {
        Value::String(text) if text == "unsupported" => Some(StorageCount::Unsupported),
        other => other.as_u64().map(StorageCount::Count),
    }
}

impl LoginWindow for RecordingLoginWindow {
    fn open(&self, url: String, visible: bool, user_agent: String) -> LoginFuture<String> {
        self.settle(
            json!({ "op": "open", "url": url, "visible": visible, "userAgent": user_agent }),
            "seam.open".to_string(),
            self.script.get("open").cloned(),
            "open",
            |value| {
                value
                    .as_str()
                    .map(|label| (json!(label), label.to_string()))
            },
        )
    }

    fn cookies(
        &self,
        label: String,
        _host: String,
        _names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        self.settle(
            json!({ "op": "cookies", "label": label }),
            "seam.cookies".to_string(),
            None,
            "cookies",
            |_| None,
        )
    }

    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        let nth = {
            let mut reads = locked(&self.reads);
            let count = reads.entry(domain.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let scripted = nth_of(self.script["reads"].get(&domain), nth);
        let call = json!({
            "op": "cookiesForDomain", "label": label, "domain": domain, "names": names, "nth": nth
        });
        let host = domain.clone();
        let future = self.settle(
            call,
            format!("seam.cookiesForDomain {domain}"),
            scripted,
            &format!("cookiesForDomain {domain} #{nth}"),
            move |value| {
                let total = value["total"].as_u64()?;
                let matched = value["matched"].as_u64()?;
                let cookies: Vec<LoginCookie> = (1..=matched)
                    .map(|index| LoginCookie {
                        name: format!("oracle-cookie-{index}"),
                        domain: Some(format!(".{host}")),
                        value: "oracle-fake-cookie-value".to_string(),
                    })
                    .collect();
                let listed: Vec<Value> = cookies
                    .iter()
                    .map(|c| json!({ "name": c.name, "domain": c.domain }))
                    .collect();
                Some((
                    json!({ "total": total, "matched": listed }),
                    CookieRead {
                        total,
                        matched: cookies,
                    },
                ))
            },
        );
        match locked(&self.hang).clone() {
            Some(reached) => {
                reached.notify_one();
                Box::pin(std::future::pending())
            }
            None => future,
        }
    }

    fn take_events(&self, label: String) -> LoginFuture<Vec<NavEvent>> {
        self.settle(
            json!({ "op": "takeEvents", "label": label }),
            "seam.takeEvents".to_string(),
            None,
            "takeEvents",
            |_| None,
        )
    }

    fn close(&self, label: String) -> LoginFuture<bool> {
        self.settle(
            json!({ "op": "close", "label": label }),
            "seam.close".to_string(),
            self.script.get("close").cloned(),
            "close",
            |value| value.as_bool().map(|b| (json!(b), b)),
        )
    }

    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64> {
        let nth = {
            let mut clears = locked(&self.clears);
            let count = clears.entry(domain.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let scripted = nth_of(self.script["clears"].get(&domain), nth);
        self.settle(
            json!({ "op": "clearCookies", "label": label, "domain": domain, "nth": nth }),
            format!("seam.clearCookies {domain}"),
            scripted,
            &format!("clearCookies {domain} #{nth}"),
            |value| value.as_u64().map(|n| (json!(n), n)),
        )
    }

    fn clear_storage(&self, origin: String, user_agent: String) -> LoginFuture<StorageClearReport> {
        self.settle(
            json!({ "op": "clearStorage", "originUrl": origin, "userAgent": user_agent }),
            "seam.clearStorage".to_string(),
            self.script.get("storage").cloned(),
            "clearStorage",
            |value| {
                Some((
                    value.clone(),
                    StorageClearReport {
                        local_storage: storage_count(&value["localStorage"])?,
                        session_storage: storage_count(&value["sessionStorage"])?,
                        indexed_db: storage_count(&value["indexedDB"])?,
                        caches: storage_count(&value["caches"])?,
                        service_workers: storage_count(&value["serviceWorkers"])?,
                    },
                ))
            },
        )
    }
}

/// The in-memory library as the golden `state` records it: the library entries and `allGames` sorted by app name
/// (their order follows `readdir`), `installedGames` in insertion order. The ordered JSON makes the key order of
/// every `LegendaryGameInfo` and each number's text part of a comparison.
pub fn state_snapshot(ctx: &LegendaryCtx) -> Json {
    let state = ctx.library();
    let pair = |key: &String, value: &Json| Json::Arr(vec![Json::Str(key.clone()), value.clone()]);
    let mut library: Vec<(&String, &Json)> = state.library.iter().collect();
    library.sort_by(|a, b| a.0.cmp(b.0));
    let mut all: Vec<&String> = state.all_games.iter().collect();
    all.sort();
    let mut out = Obj::new();
    out.insert_js(
        "library",
        Json::Arr(library.into_iter().map(|(k, v)| pair(k, v)).collect()),
    );
    out.insert_js(
        "installedGames",
        Json::Arr(
            state
                .installed_games
                .iter()
                .map(|(k, v)| pair(k, v))
                .collect(),
        ),
    );
    out.insert_js(
        "allGames",
        Json::Arr(all.into_iter().map(|a| Json::Str(a.clone())).collect()),
    );
    Json::Obj(out)
}

// ---------------------------------------------------------------------------------------------------------
// The scripted launcher steps (91.1-11): `LaunchSteps` answering what the TS launch oracle scripted
// ---------------------------------------------------------------------------------------------------------

/// What the rig derives for a case that the golden does not carry (the TS rig's functions): the path `getWinePath`
/// answers, and the wine commands that reject.
#[derive(Debug, Clone, Default)]
pub struct ScriptedLaunchExtras {
    /// What `commandRunner.getWinePath` answers; `None` rejects (`unscripted getWinePath call`).
    pub wine_path: Option<String>,
    /// A wine command whose first word ends with the first text rejects with the second.
    pub wine_throws: Vec<(String, String)>,
}

/// The launcher steps of one golden case. The steps the TS rig scripted (the prepare step, the env sources, the wrappers,
/// the wine prepare, `getWinePath`, the known-fix and umu channels, the engine's launch settings and the wine commands)
/// answer from the case and are recorded in the shape the TS recorded; the pure ones (the wine flags, `isUmuSupported`) run
/// for real over the context, as they did in the TS.
///
/// Every value it hands out and records is the case's, with real paths: the replay maps a placeholder to a real path on
/// the way in and back on the way out.
pub struct ScriptedLaunchSteps {
    inner: crate::launch::GamelibLaunchSteps,
    launcher: Value,
    stored_settings: Value,
    engine_overlay: Value,
    known_fix: Value,
    umu_id: Value,
    extras: ScriptedLaunchExtras,
    launcher_calls: Mutex<Vec<Value>>,
    wine_commands: Mutex<Vec<Value>>,
    rust_invocations: Mutex<Vec<Value>>,
    timeline: Arc<Mutex<Vec<String>>>,
}

fn pairs_of(value: Option<&Value>) -> Vec<(String, String)> {
    value
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn words_of(value: Option<&Value>) -> Option<Vec<String>> {
    value.and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect()
    })
}

impl ScriptedLaunchSteps {
    /// `case` is a golden case with its paths made real (`input.launcher`, `gameSettings`, `engineOverlay`, `knownFix` and
    /// `umuId`). `timeline` is the one the replay's other recorders write to, so the order across all of them is kept.
    pub fn from_case(
        case: &Value,
        ctx: LegendaryCtx,
        hosts: crate::launch::LaunchHosts,
        timeline: Arc<Mutex<Vec<String>>>,
        extras: ScriptedLaunchExtras,
    ) -> ScriptedLaunchSteps {
        let input = &case["input"];
        ScriptedLaunchSteps {
            inner: crate::launch::GamelibLaunchSteps::new(ctx, hosts),
            launcher: input["launcher"].clone(),
            stored_settings: input["gameSettings"].clone(),
            engine_overlay: input["engineOverlay"].clone(),
            known_fix: input["knownFix"].clone(),
            umu_id: input["umuId"].clone(),
            extras,
            launcher_calls: Mutex::new(Vec::new()),
            wine_commands: Mutex::new(Vec::new()),
            rust_invocations: Mutex::new(Vec::new()),
            timeline,
        }
    }

    /// The recorded `launcherCalls`.
    pub fn launcher_calls(&self) -> Vec<Value> {
        locked(&self.launcher_calls).clone()
    }

    /// The recorded `wineCommands`.
    pub fn wine_commands(&self) -> Vec<Value> {
        locked(&self.wine_commands).clone()
    }

    /// The recorded `rustInvocations`.
    pub fn rust_invocations(&self) -> Vec<Value> {
        locked(&self.rust_invocations).clone()
    }

    fn note(&self, entry: String) {
        locked(&self.timeline).push(entry);
    }

    /// One scripted launcher step: its call is recorded, then it answers or throws.
    fn step(&self, name: &str, args: Value) -> Result<(), crate::launch::LaunchError> {
        locked(&self.launcher_calls).push(json!({ "step": name, "args": args }));
        self.note(format!("launcher.{name}"));
        match self.launcher["throws"][name].as_str() {
            Some(text) => Err(crate::launch::LaunchError::new(format!("Error: {text}"))),
            None => Ok(()),
        }
    }

    fn rust(&self, channel: &str, args: Value) {
        self.note(format!("rust {channel}"));
        locked(&self.rust_invocations).push(json!([channel, [args]]));
    }
}

impl crate::launch::LaunchSteps for ScriptedLaunchSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.stored_settings.clone()
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value {
        self.rust(
            "engine_launch_settings_get",
            json!({ "key": key, "stored": stored }),
        );
        let mut merged = stored.clone();
        if let (Some(into), Some(over)) = (merged.as_object_mut(), self.engine_overlay.as_object())
        {
            for (k, v) in over {
                into.insert(k.clone(), v.clone());
            }
        }
        merged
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
        log: &'a crate::launch::GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<crate::launch::PrepareResult, crate::launch::LaunchError>> {
        Box::pin(async move {
            self.step(
                "prepareLaunch",
                json!({ "gameSettings": settings, "logWriter": log.target_value(), "gameInfo": game_info }),
            )?;
            let answer = self
                .launcher
                .get("prepareLaunch")
                .cloned()
                .unwrap_or(json!({ "success": true }));
            Ok(crate::launch::PrepareResult {
                success: answer["success"].as_bool().unwrap_or(false),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                mango_hud_command: words_of(answer.get("mangoHudCommand")),
                game_mode_bin: answer["gameModeBin"].as_str().map(str::to_string),
                game_scope_command: words_of(answer.get("gameScopeCommand")),
                offline_mode: answer["offlineMode"].as_bool().unwrap_or(false),
            })
        })
    }

    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, crate::launch::LaunchError>> {
        Box::pin(async move {
            self.step(
                "setupWrapperEnvVars",
                json!({ "wrapperEnv": { "appName": app_name, "appRunner": "legendary" } }),
            )?;
            Ok(pairs_of(self.launcher.get("setupWrapperEnvVars")))
        })
    }

    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, crate::launch::LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "gameSettings": settings });
            if let Some(path) = install_path {
                args["installPath"] = json!(path);
            }
            self.step("setupEnvVars", args)?;
            Ok(pairs_of(self.launcher.get("setupEnvVars")))
        })
    }

    fn known_fix_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, crate::launch::LaunchError>> {
        Box::pin(async move {
            self.step(
                "getKnownFixesEnvVariables",
                json!({ "appName": app_name, "runner": "legendary" }),
            )?;
            Ok(pairs_of(self.launcher.get("getKnownFixesEnvVariables")))
        })
    }

    fn wrappers<'a>(
        &'a self,
        settings: &'a Value,
        mango_hud_command: Option<&'a [String]>,
        game_mode_bin: Option<&'a str>,
        game_scope_command: Option<&'a [String]>,
    ) -> SeamFuture<'a, Result<Vec<String>, crate::launch::LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "gameSettings": settings });
            if let Some(words) = mango_hud_command {
                args["mangoHudCommand"] = json!(words);
            }
            if let Some(bin) = game_mode_bin {
                args["gameModeBin"] = json!(bin);
            }
            if let Some(words) = game_scope_command {
                args["gameScopeCommand"] = json!(words);
            }
            self.step("setupWrappers", args)?;
            Ok(words_of(self.launcher.get("setupWrappers")).unwrap_or_default())
        })
    }

    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a crate::launch::GameLogWriter,
    ) -> SeamFuture<'a, Result<crate::launch::WinePrepareResult, crate::launch::LaunchError>> {
        Box::pin(async move {
            self.step(
                "prepareWineLaunch",
                json!({
                    "game": { "appName": app_name, "runner": "legendary" },
                    "logWriter": log.target_value(),
                }),
            )?;
            let answer = self
                .launcher
                .get("prepareWineLaunch")
                .cloned()
                .unwrap_or(json!({ "success": true, "envVars": {} }));
            Ok(crate::launch::WinePrepareResult {
                success: answer["success"].as_bool().unwrap_or(false),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                env_vars: pairs_of(answer.get("envVars")),
            })
        })
    }

    fn wine_path<'a>(
        &'a self,
        win_path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, crate::launch::LaunchError>> {
        Box::pin(async move {
            locked(&self.launcher_calls).push(json!({
                "step": "commandRunner.getWinePath",
                "args": { "path": win_path, "gameSettings": settings, "variant": "unix" },
            }));
            self.note("commandRunner.getWinePath".to_string());
            self.extras.wine_path.clone().ok_or_else(|| {
                crate::launch::LaunchError::new("Error: unscripted getWinePath call")
            })
        })
    }

    fn known_fix_launch_overrides<'a>(
        &'a self,
        app_name: &'a str,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Value, crate::launch::LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "appName": app_name, "runner": "legendary" });
            if let Some(path) = install_path {
                args["installPath"] = json!(path);
            }
            self.rust("knownfix_launch_overrides", args);
            if let Some(text) = self.known_fix["rejects"].as_str() {
                return Err(crate::launch::LaunchError::new(format!("Error: {text}")));
            }
            Ok(self
                .known_fix
                .get("value")
                .cloned()
                .unwrap_or(json!({ "launchArgs": [], "exeOverride": null })))
        })
    }

    fn umu_supported(&self, settings: &Value) -> bool {
        self.inner.umu_supported(settings)
    }

    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, crate::launch::LaunchError>> {
        Box::pin(async move {
            self.rust(
                "info_umu_get",
                json!({ "appName": app_name, "runner": "legendary" }),
            );
            if let Some(text) = self.umu_id["rejects"].as_str() {
                return Err(crate::launch::LaunchError::new(format!("Error: {text}")));
            }
            Ok(self.umu_id["id"].as_str().map(str::to_string))
        })
    }

    fn wine_flags(
        &self,
        settings: &Value,
        wrapper: &str,
    ) -> Result<gamelib_launch::builders::wine_flags::WineFlags, crate::launch::LaunchError> {
        self.inner.wine_flags(settings, wrapper)
    }

    fn is_overlay_enabled<'a>(&'a self, app_name: &'a str) -> SeamFuture<'a, bool> {
        self.inner.is_overlay_enabled(app_name)
    }

    fn run_wine_command<'a>(
        &'a self,
        request: crate::launch::WineCommandRequest,
    ) -> SeamFuture<'a, Result<(), crate::launch::LaunchError>> {
        Box::pin(async move {
            let mut call = json!({
                "gameSettings": request.game_settings,
                "commandParts": request.command_parts,
                "wait": request.wait,
            });
            if let Some(path) = &request.game_install_path {
                call["gameInstallPath"] = json!(path);
            }
            if let Some(verb) = &request.proton_verb {
                call["protonVerb"] = json!(verb);
            }
            locked(&self.wine_commands).push(call);
            self.note(format!("wine {}", request.command_parts.join(" ")));
            let first = request
                .command_parts
                .first()
                .map(String::as_str)
                .unwrap_or_default();
            if let Some((_, text)) = self
                .extras
                .wine_throws
                .iter()
                .find(|(suffix, _)| first.ends_with(suffix.as_str()))
            {
                return Err(crate::launch::LaunchError::new(format!("Error: {text}")));
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(pipe: Pipe, text: &str) -> Chunk {
        Chunk {
            pipe,
            text: text.to_string(),
        }
    }

    #[test]
    fn line_rejoins_a_line_a_chunk_cut_and_keeps_the_tail() {
        let chunks = [
            chunk(Pipe::Stderr, "ab"),
            chunk(Pipe::Stdout, "x\n"),
            chunk(Pipe::Stderr, "c\nde"),
        ];
        let lines = fragment(&chunks, Fragmentation::Line, false);
        assert_eq!(
            lines,
            vec![
                chunk(Pipe::Stdout, "x\n"),
                chunk(Pipe::Stderr, "abc\n"),
                chunk(Pipe::Stderr, "de"),
            ]
        );
    }

    #[test]
    fn whole_is_one_piece_per_pipe_in_first_appearance_order() {
        let chunks = [
            chunk(Pipe::Stderr, "a\n"),
            chunk(Pipe::Stdout, "b\n"),
            chunk(Pipe::Stderr, "c\n"),
        ];
        let whole = fragment(&chunks, Fragmentation::Whole, false);
        assert_eq!(
            whole,
            vec![chunk(Pipe::Stderr, "a\nc\n"), chunk(Pipe::Stdout, "b\n")]
        );
    }

    #[test]
    fn split_mid_line_cuts_before_the_terminator_and_crlf_keeps_it_whole() {
        let chunks = [chunk(Pipe::Stderr, "abcd\nx\n")];
        let split = fragment(&chunks, Fragmentation::SplitMidLine, false);
        assert_eq!(
            split,
            vec![
                chunk(Pipe::Stderr, "ab"),
                chunk(Pipe::Stderr, "cd\n"),
                chunk(Pipe::Stderr, "x\n"),
            ]
        );
        let crlf = fragment(&chunks, Fragmentation::Whole, true);
        assert_eq!(crlf, vec![chunk(Pipe::Stderr, "abcd\r\nx\r\n")]);
    }
}
