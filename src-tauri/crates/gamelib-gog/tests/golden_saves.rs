//! The Rust replay of `golden/saves` (92-12 recorded it from the real `getDefaultSavePath` and `GOGGame.syncSaves`, D-13, D-15),
//! through `gamelib_gog::saves::{save_path, sync_saves}`: every `path--` and `sync--` case, in one family count at the MANIFEST
//! floor.
//!
//! **What a case compares**, each against the recording and named in the failure: the answer (`result`) and whether it `threw`;
//! the requests (a `Replay` pins each one and fails on a left-over exchange); the gogdl calls (argv, runner, environment,
//! sanitizer, abort id, message prefix); the `winepath` questions a title run through Wine asked; the `[level, prefix, text]` log
//! lines; and the `saveTimestamps.json` the case left (`stores.before` and `stores.after`).
//!
//! **The seed.** A recording does not hold what the oracle seeded, so the world reads it back from `input.seed`: the installed
//! record (`game.platform` or `installPlatform`), its `goggame-<id>.info` (`game.info`) and gogdl manifest (`game.manifest`), the
//! folders of the save locations, a symbolic link, the cached credentials, the stored timestamps, and the recorded exchanges and
//! gogdl replies. The profile sits on a canonicalized temp root, so a path that exists resolves to itself.
//!
//! **Deltas** (`golden/saves/deltas.json`, each held to its cases below in [`DELTAS`]): the recordings of the win32 path cases hold
//! the shell-folder read and `reg.exe` query the TS made for the Documents folder; Rust takes the folder as an argument, so those
//! two facets are not Rust's ([`case_documents`] answers what the caller would). A manifest that does not parse logs without
//! V8's excerpt (92-18's code; the same kind of key as `gog-install-info-parse-failure-logs-length-only`). The credentials failure
//! line says the length of the stdout it parsed (92-15's `gog-credentials-parse-failure-logs-length-only`, `golden/auth`).
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.
#![cfg(feature = "harness")]

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::Pipe as CorePipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::FixedClock;
use gamelib_gog::auth::credentials;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::Replay;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::parse::output::{login, Login};
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::saves::save_path::{default_gog_save_paths, expand_path_variables, SaveWine};
use gamelib_gog::saves::sync_saves::{is_sync_flag, sync_saves};
use gamelib_gog::saves::{PathFlavor, SaveLocation, SavePorts};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{
    assert_floor, fragment, golden_cases, golden_cases_in, golden_dir, host_form_value,
    load_transcript_named, manifest_of, Fragmentation, Pipe, HOST_WINDOWS, PATH_PLACEHOLDERS,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const FAMILY: &str = "saves";
const APP: &str = "1313144493";
const TITLE: &str = "Capture Title";
const CLIENT_ID: &str = "10000000000000001";
const TIMESTAMPS_FILE: &str = "gog_store/saveTimestamps.json";

/// The case files each delta key names. `deltas.json` holds exactly these keys, and a key names only cases that exist.
const DELTAS: &[(&str, &[&str])] = &[
    (
        "gog-save-path-documents-read-by-the-caller",
        &[
            "path--win32--default",
            "path--win32--documents-bad-native-answer",
            "path--win32--documents-expand-sz",
            "path--win32--documents-native",
            "path--win32--documents-native-throws",
            "path--win32--documents-reg-exe",
            "path--win32--documents-unexpandable",
            "path--win32--documents-unreadable",
            "path--win32--every-variable",
            "path--win32--two-locations",
        ],
    ),
    (
        "gog-sync-saves-arg-is-a-closed-set",
        &[
            "sync--darwin--any-arg",
            "sync--darwin--conflict",
            "sync--darwin--empty-arg",
        ],
    ),
    (
        "gog-linux-native-builds-have-no-save-locations",
        &["path--linux--native"],
    ),
    (
        "gog-save-path-logs-no-path",
        &[
            "path--darwin--disabled",
            "path--darwin--manifest-v1",
            "path--darwin--no-client-id",
            "path--darwin--no-install-path",
            "path--darwin--remote-config-failure",
        ],
    ),
    (
        "gog-save-path-manifest-parse-failure-logs-no-excerpt",
        &["path--darwin--default-malformed-manifest"],
    ),
    (
        "gog-save-path-remote-config-failure-line-names-the-axios-category",
        &["path--darwin--remote-config-failure"],
    ),
    (
        "gog-save-path-empty-wine-path-leaves-the-location-out",
        &[EMPTY_WINE_CASE],
    ),
    (
        "gog-save-path-unread-remote-config-is-an-error",
        &["path--darwin--remote-config-failure"],
    ),
];

/// The one case no recording holds (92.2-21, HANDOFF [92-22] LaunchSaveWine): `winepath` answers `""`. The oracle never seeded
/// that answer, so the case is derived in memory by [`synthetic_cases`] from [`EMPTY_WINE_BASE`] with its one answer changed,
/// which is what the TypeScript would have recorded (it pushed the location with `""`). Its expectation is that recording plus the
/// delta, like every other case.
const EMPTY_WINE_CASE: &str = "path--darwin--wine-empty-answer";
/// The recorded case [`EMPTY_WINE_CASE`] is derived from: one title run through Wine, one location.
const EMPTY_WINE_BASE: &str = "path--darwin--wine-default";

fn in_delta(key: &str, name: &str) -> bool {
    DELTAS
        .iter()
        .any(|(k, cases)| *k == key && cases.contains(&name))
}

// ---------------------------------------------------------------------------------------------------------
// The expected case
// ---------------------------------------------------------------------------------------------------------

/// One delta's change to the expected case.
type Transform = fn(&mut Value);

/// Each delta key and the one transform that applies it to a case it names.
const TRANSFORMS: &[(&str, Transform)] = &[
    (
        "gog-save-path-documents-read-by-the-caller",
        documents_read_by_the_caller,
    ),
    ("gog-sync-saves-arg-is-a-closed-set", closed_set),
    (
        "gog-linux-native-builds-have-no-save-locations",
        linux_has_no_locations,
    ),
    ("gog-save-path-logs-no-path", logs_no_path),
    (
        "gog-save-path-manifest-parse-failure-logs-no-excerpt",
        manifest_excerpt,
    ),
    (
        "gog-save-path-remote-config-failure-line-names-the-axios-category",
        axios_category,
    ),
    (
        "gog-save-path-empty-wine-path-leaves-the-location-out",
        empty_wine_path_left_out,
    ),
    (
        "gog-save-path-unread-remote-config-is-an-error",
        unread_remote_config_is_an_error,
    ),
];

/// The two calls the caller makes (the shell-folder read and `reg.exe`) are not Rust's.
fn documents_read_by_the_caller(case: &mut Value) {
    for facet in ["rust", "regExe"] {
        if case[facet]
            .as_array()
            .is_some_and(|calls| !calls.is_empty())
        {
            case[facet] = json!([]);
        }
    }
}

/// A direction outside the four is refused before anything runs (credentials included), where the TS passed it to gogdl.
fn closed_set(case: &mut Value) {
    // Only a sync with a direction outside the four (a path case has none).
    if !case["input"]["args"]["arg"]
        .as_str()
        .is_some_and(|arg| !is_sync_flag(arg))
    {
        return;
    }
    case["result"] = Value::Null;
    case["threw"] = json!("gog_sync_saves:bad-args");
    case["runnerCalls"] = json!([]);
    case["log"] = json!([]);
    case["stores"] = json!({ "before": {}, "after": {} });
}

/// A build installed for Linux answers no locations with one fixed Info line, and asks remote config for nothing.
fn linux_has_no_locations(case: &mut Value) {
    if case["input"]["seed"]["game"]["platform"] != json!("linux") {
        return;
    }
    case["result"] = json!([]);
    case["http"] = json!([]);
    case["log"] = json!([[
        "info",
        "Gog",
        "GOG has no Linux client, so 1313144493 has no cloud-save locations"
    ]]);
}

/// The fixed text of the line a title with no remote locations or no install folder logs: what is missing, never a value.
fn missing_line(remote_missing: bool, path_missing: bool) -> &'static str {
    match (remote_missing, path_missing) {
        (true, true) => "Cannot resolve the save paths of 1313144493: the save locations and the install path are undefined",
        (true, false) => "Cannot resolve the save paths of 1313144493: the save locations are undefined",
        _ => "Cannot resolve the save paths of 1313144493: the install path is undefined",
    }
}

/// The missing-locations line carries what is missing and not the install folder or the locations.
fn logs_no_path(case: &mut Value) {
    for line in case["log"].as_array_mut().expect("log").iter_mut() {
        let text = line[2].as_str().unwrap_or_default().to_string();
        if text.starts_with("gog_save_location/install_path undefined.") {
            let remote_missing = text.contains("gog_save_location =  undefined ");
            let path_missing = text.ends_with("install_path =  undefined");
            line[2] = json!(missing_line(remote_missing, path_missing));
        }
    }
}

/// 92.2-21: a location whose resolved path is `""` is left out, with one warning that names the location and no path.
fn empty_wine_path_left_out(case: &mut Value) {
    let mut left_out: Vec<String> = Vec::new();
    if let Some(list) = case["result"].as_array_mut() {
        list.retain(|location| {
            let empty = location["location"] == json!("");
            if empty {
                left_out.push(location["name"].as_str().unwrap_or_default().to_string());
            }
            !empty
        });
    }
    for name in left_out {
        case["log"].as_array_mut().expect("log").push(json!([
            "warning",
            "Gog",
            format!(
                "Leaving out save location \"{name}\": its path resolved to nothing, so it was not synced"
            )
        ]));
    }
}

/// The parse failure of a manifest is logged without V8's excerpt.
fn manifest_excerpt(case: &mut Value) {
    for line in case["log"].as_array_mut().expect("log").iter_mut() {
        let text = line[2].as_str().unwrap_or_default().to_string();
        if let Some((head, _)) = text.split_once("falling back to info file: ") {
            line[2] = json!(format!("{head}falling back to info file"));
        }
    }
}

/// The failed remote-config request is logged with axios's class name in front of its message.
fn axios_category(case: &mut Value) {
    for line in case["log"].as_array_mut().expect("log").iter_mut() {
        let text = line[2].as_str().unwrap_or_default().to_string();
        if text.starts_with("Failed to get remote config information for ") {
            line[2] = json!(text.replace(
                " : Request failed with",
                " : AxiosError: Request failed with"
            ));
        }
    }
}

/// A remote config that could not be read is the op's failure, not an answer of no locations (WR-14). It acts on a case whose
/// log holds the request-failure line, and drops the missing-locations line in either spelling, so it gives the same outcome on
/// the raw recording and after the other transforms.
fn unread_remote_config_is_an_error(case: &mut Value) {
    let lines = case["log"].as_array_mut().expect("log");
    let request_failed = lines.iter().any(|line| {
        line[2]
            .as_str()
            .is_some_and(|text| text.starts_with("Failed to get remote config information for "))
    });
    if !request_failed {
        return;
    }
    lines.retain(|line| {
        let text = line[2].as_str().unwrap_or_default();
        !text.starts_with("gog_save_location/install_path undefined.")
            && !text.starts_with("Cannot resolve the save paths of ")
    });
    case["result"] = Value::Null;
    case["threw"] = json!("gog_default_save_paths:failed");
}

/// The cases no recording holds: derived in memory from a recorded one, as the TypeScript would have recorded them.
fn synthetic_cases() -> Vec<(String, Value)> {
    let base = golden_cases(FAMILY)
        .into_iter()
        .find(|(name, _)| name == EMPTY_WINE_BASE)
        .unwrap_or_else(|| panic!("{EMPTY_WINE_BASE} is recorded"))
        .1;
    let mut case = base;
    case["case"] = json!(EMPTY_WINE_CASE);
    // The TS pushed the location with the empty answer: `winepath` answers the case's own result locations, in order, and the seed says this one answers `""`.
    case["result"][0]["location"] = json!("");
    case["input"]["seed"]["winepath"] = json!("empty");
    vec![(EMPTY_WINE_CASE.to_string(), case)]
}

/// Every case the deltas can name: the recorded ones and the derived ones.
fn all_cases() -> Vec<(String, Value)> {
    let mut cases = golden_cases(FAMILY);
    cases.extend(synthetic_cases());
    cases
}

/// The recording with the deltas applied.
fn expected_case(name: &str, golden: &Value) -> Value {
    let mut case = golden.clone();
    for (key, transform) in TRANSFORMS {
        if in_delta(key, name) {
            transform(&mut case);
        }
    }
    // 92-15 `gog-credentials-parse-failure-logs-length-only` (`golden/auth`): the scripted failing `gogdl auth` printed nothing.
    for line in case["log"].as_array_mut().expect("log").iter_mut() {
        if line[2] == json!("Error getting GOG credentials: Unexpected end of JSON input") {
            line[2] = json!("Error getting GOG credentials: stdoutLength: 0");
        }
    }
    case
}

/// Both sides go through `host_form_value` first (D-15, windows-latest run 49049417490): the recordings are darwin runs,
/// replayed on every host, and on a Windows host the crate joins with `\` where the recording has `/` after a placeholder
/// (`<HOME>\Games\Capture Title/saves` against `<HOME>/Games/Capture Title/saves`). Text that is not after a placeholder,
/// `%APPDATA%\..\LocalLow/Oracle` for one, keeps its recorded separators. On macOS and Linux `host_form_value` is the
/// identity, so those legs stay byte-exact; the failure text prints the raw values.
fn same(case: &str, facet: &str, got: Value, want: Value) -> Result<(), String> {
    if host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(&want, PATH_PLACEHOLDERS, HOST_WINDOWS)
    {
        Ok(())
    } else {
        Err(format!("{case}: {facet}: got {got}, recorded {want}"))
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
struct Roots {
    home: PathBuf,
    config: PathBuf,
    bin: PathBuf,
}

impl Roots {
    fn normalise(&self, text: &str) -> String {
        let mut pairs = [
            (self.config.to_string_lossy().into_owned(), "<CONFIG>"),
            (self.bin.to_string_lossy().into_owned(), "<BIN>"),
            (self.home.to_string_lossy().into_owned(), "<HOME>"),
        ];
        pairs.sort_by_key(|(real, _)| std::cmp::Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        // A runner folder built with Windows separators names the same folder (`host_form` settles the rest).
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
            .replace(&format!("<BIN>\\{}", node_arch()), "<BIN>/<ARCH>")
    }

    fn expand(&self, text: &str) -> String {
        text.replace("<CONFIG>", &self.config.to_string_lossy())
            .replace("<HOME>", &self.home.to_string_lossy())
    }
}

// ---------------------------------------------------------------------------------------------------------
// The log sink and the scripted runner and `winepath`
// ---------------------------------------------------------------------------------------------------------

/// `(level, prefix, text)`, as the recording writes a line (the level in lower case).
type LogEntry = (String, String, String);

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<LogEntry>>,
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

/// One scripted reply: the chunks the child prints and how it exits, or an abort.
struct Reply {
    chunks: Vec<(CorePipe, String)>,
    code: Option<i64>,
    abort: bool,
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

/// A [`GogRunner`] that records every call it is handed and answers the scripted reply, the way `callRunner` settles one: a
/// failed run answers no stdout.
struct ScriptRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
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

/// A [`SaveWine`] that answers from a script and records what it was asked.
struct ScriptWine {
    answers: Mutex<VecDeque<Result<String, ()>>>,
    asked: Mutex<Vec<String>>,
}

impl SaveWine for ScriptWine {
    fn wine_path<'a>(
        &'a self,
        _app_name: &'a str,
        path: &'a str,
        _host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<String, ()>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push(path.to_string());
            self.answers.lock().unwrap().pop_front().unwrap_or(Err(()))
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The Documents folder the caller reads
// ---------------------------------------------------------------------------------------------------------

/// What the caller would hand the op as `documents` for a Windows case: the shell-folder read's typed answer is final (a
/// `REG_SZ` is the folder, a `REG_EXPAND_SZ` is expanded and, when a variable is left over, unreadable), and any other answer, a
/// throw or no answer falls back to the `reg.exe` query's text. A case that seeds none reads none.
fn case_documents(seed: &Value, env: &BTreeMap<String, String>, home: &str) -> Option<String> {
    let documents = seed.get("documents")?;
    let from_reg_exe = || documents["regExe"].as_str().map(str::to_string);
    let native = &documents["native"];
    let (Some(kind), Some(data)) = (native["type"].as_str(), native["data"].as_str()) else {
        return from_reg_exe();
    };
    match kind {
        "REG_SZ" => Some(data.to_string()),
        "REG_EXPAND_SZ" => {
            let expanded = expand_path_variables(data, true, env, home);
            let left_over = expanded
                .find('%')
                .is_some_and(|at| expanded[at + 1..].contains('%'));
            (!left_over).then_some(expanded)
        }
        _ => from_reg_exe(),
    }
}

#[test]
fn case_documents_follows_the_shell_folder_read_then_reg_exe() {
    let env: BTreeMap<String, String> = [("USERPROFILE".to_string(), "C:\\Users\\a".to_string())]
        .into_iter()
        .collect();
    let docs = |seed: Value| case_documents(&json!({ "documents": seed }), &env, "H");
    assert_eq!(
        docs(json!({ "native": { "type": "REG_SZ", "data": "D:\\X" } })),
        Some("D:\\X".into())
    );
    assert_eq!(
        docs(json!({ "native": { "type": "REG_EXPAND_SZ", "data": "%USERPROFILE%\\Documents" } })),
        Some("C:\\Users\\a\\Documents".into())
    );
    assert_eq!(
        docs(
            json!({ "native": { "type": "REG_EXPAND_SZ", "data": "%NOPE%\\Documents" }, "regExe": "D:\\Not asked" })
        ),
        None,
        "a typed answer is final"
    );
    assert_eq!(
        docs(json!({ "native": { "type": "REG_DWORD", "data": "1" }, "regExe": "D:\\Fallback" })),
        Some("D:\\Fallback".into())
    );
    assert_eq!(
        docs(json!({ "native": "throws", "regExe": "D:\\Fallback" })),
        Some("D:\\Fallback".into())
    );
    assert_eq!(
        docs(json!({ "native": null, "regExe": "D:\\Fallback" })),
        Some("D:\\Fallback".into())
    );
    assert_eq!(docs(json!({ "native": null, "regExe": null })), None);
    assert_eq!(
        case_documents(&json!({}), &env, "H"),
        None,
        "no seed reads nothing"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------------------

struct World {
    ctx: GogCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptRunner>,
    replay: Arc<Replay>,
    wine: Arc<ScriptWine>,
    roots: Roots,
    platform: Platform,
    env: BTreeMap<String, String>,
    user_data: PathBuf,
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

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The HTTP a case recorded, as a `Replay`: each recorded body in a file beside the list.
fn replay_of(name: &str, case: &Value, dir: &Path) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"]
        .as_array()
        .ok_or_else(|| format!("{name}: http"))?
    {
        let mut item = exchange.clone();
        let id = exchange["id"].as_str().ok_or("an exchange id")?;
        if let Some(body) = exchange["response"]["body"].as_str() {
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

/// The oracle's cached credentials: sentinel tokens.
fn seed_credentials(ctx: &GogCtx) -> Result<(), String> {
    let Login::Accepted(data) = login(
        r#"{"access_token": "gamelib-oracle-access-token", "refresh_token": "gamelib-oracle-refresh-token", "user_id": "<USER_ID>", "expires_in": 3600}"#,
    ) else {
        return Err("the credentials text is accepted".to_string());
    };
    credentials::seed_from_login(ctx, &data);
    Ok(())
}

/// The world of one case, seeded.
fn build_world(name: &str, case: &Value) -> Result<World, String> {
    let platform = match case["platform"].as_str() {
        Some("darwin") => Platform::Mac,
        Some("win32") => Platform::Windows,
        Some("linux") => Platform::Linux,
        other => return Err(format!("{name}: a platform of {other:?}")),
    };
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut root = std::fs::canonicalize(tmp.path()).map_err(|e| e.to_string())?;
    // A recorded darwin case replays a posix path flavour (`$HOME/Library/...`, joined with `/`) on every host. On a Windows host
    // `canonicalize` hands back a verbatim `\\?\` root, and a verbatim path does not read `/` as a separator, so the link a case
    // seeds under it is never found by the posix-joined path the op builds (round 4: exists() false, an empty log, the unresolved
    // answer). A host that replays a case with a link takes the root without the prefix; production never mixes the two.
    if HOST_WINDOWS && case["input"]["seed"]["symlink"].is_string() {
        root = PathBuf::from(gamelib_safety::safe_path::strip_verbatim_prefix(
            &root.to_string_lossy(),
        ));
    }
    let home = root.join("home");
    let app_folder = root.join("app");
    let public = root.join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    for dir in [&home, &app_folder, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_gogdl(&public, platform);
    let paths = GogPaths::derive(&app_folder, &user_data, &root.join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        bin: public.join("bin"),
    };

    let recorder = Arc::new(Recorder::default());
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(FixedClock::new(1_796_990_400_000)),
            engine_platform(platform),
            EnginePaths {
                app_folder: app_folder.clone(),
                user_data: user_data.clone(),
                tools_path: root.join("tools"),
                user_home: home.clone(),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true),
    );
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
    let launch =
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder.clone()));

    let replies = replies_of(name, case)?;
    let runner = Arc::new(ScriptRunner {
        replies: Mutex::new(replies.into()),
        calls: Mutex::new(Vec::new()),
    });
    let http_dir = root.join("http");
    std::fs::create_dir_all(&http_dir).map_err(|e| e.to_string())?;
    let replay = replay_of(name, case, &http_dir)?;
    let ctx = GogCtx::new(launch, paths, platform)
        .with_runner(runner.clone())
        .with_http(replay.clone());

    // --- the seeds ---------------------------------------------------------------------------------------
    let seed = &case["input"]["seed"];
    let game = &seed["game"];
    // The installed platform: a path case names it under `game`, a sync case as `installPlatform` (`none` is no platform).
    let installed_platform = game["platform"]
        .as_str()
        .or_else(|| seed["installPlatform"].as_str())
        .filter(|p| *p != "none");
    let install = home.join("Games").join(TITLE);
    std::fs::create_dir_all(&install).map_err(|e| e.to_string())?;
    let mut record = json!({
        "executable": "",
        "install_size": "1 GB",
        "is_dlc": false,
        "version": "1.0.12",
        "appName": APP,
        "installedDLCs": [],
        "language": "en-US",
        "buildId": "59717408887793011",
        "pinnedVersion": false
    });
    if let Some(platform) = installed_platform {
        record["platform"] = json!(platform);
    }
    if game["installPath"] != json!(false) {
        record["install_path"] = json!(install.to_string_lossy());
    }
    let entry = json!({
        "runner": "gog",
        "app_name": APP,
        "title": TITLE,
        "art_cover": "",
        "art_square": "",
        "folder_name": TITLE,
        "install": {},
        "is_installed": false,
        "canRunOffline": false
    });
    cache(&ctx, GogCache::Library)
        .map_err(|_| "the library cache")?
        .set("games", Json::from(Value::Array(vec![entry])))
        .map_err(|e| e.to_string())?;
    store(&ctx, GogStore::Installed)
        .map_err(|_| "the installed store")?
        .set("installed", Json::from(Value::Array(vec![record])))
        .map_err(|e| e.to_string())?;
    refresh_installed(&ctx);

    // The title's `goggame-<id>.info`, and the gogdl manifest (`none` writes nothing).
    let info_dir = if installed_platform == Some("osx") {
        install.join("Contents/Resources")
    } else {
        install.clone()
    };
    match game["info"].as_str().unwrap_or("client-id") {
        "client-id" if game.get("platform").is_some() => write(
            &info_dir.join(format!("goggame-{APP}.info")),
            &json!({ "clientId": CLIENT_ID, "name": TITLE, "gameId": APP }).to_string(),
        ),
        "no-client-id" => write(
            &info_dir.join(format!("goggame-{APP}.info")),
            &json!({ "name": TITLE, "gameId": APP }).to_string(),
        ),
        _ => {}
    }
    match game["manifest"].as_str().unwrap_or("none") {
        "v2" => write(
            &ctx.paths.manifests_dir.join(APP),
            &json!({ "version": 2, "clientId": CLIENT_ID }).to_string(),
        ),
        "v1" => write(
            &ctx.paths.manifests_dir.join(APP),
            &json!({ "version": 1 }).to_string(),
        ),
        "malformed" => write(&ctx.paths.manifests_dir.join(APP), "{ this is not json"),
        _ => {}
    }
    for folder in seed["folders"].as_array().into_iter().flatten() {
        std::fs::create_dir_all(home.join(folder.as_str().ok_or("a folder")?))
            .map_err(|e| e.to_string())?;
    }
    if let Some(link) = seed["symlink"].as_str() {
        let (at, to) = link.split_once(" -> ").ok_or("a symlink seed")?;
        std::fs::create_dir_all(home.join(at).parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(home.join(to)).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.join(to), home.join(at)).map_err(|e| e.to_string())?;
        // The CI runner's account may create links; the case is the realpath of a link, so a Windows host needs one too.
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(home.join(to), home.join(at))
                .map_err(|e| e.to_string())?;
            // What Windows made of the link, for the CI log (the case still fails there while this is unexplained).
            use std::io::Write as _;
            let link = home.join(at);
            let _ = writeln!(
                std::io::stderr(),
                "golden_saves: link exists={} is_symlink={} canonicalize={:?}",
                link.exists(),
                std::fs::symlink_metadata(&link)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false),
                std::fs::canonicalize(&link).map(|p| p
                    .display()
                    .to_string()
                    .replace(&home.to_string_lossy().into_owned(), "<HOME>"))
            );
        }
    }
    if seed["credentials"] == json!("cached") {
        seed_credentials(&ctx)?;
    }
    if let Some(stored) = seed["stored"].as_object() {
        for (key, value) in stored {
            store(&ctx, GogStore::SaveTimestamps)
                .map_err(|_| "the timestamps store")?
                .set(
                    key,
                    Json::Str(value.as_str().unwrap_or_default().to_string()),
                )
                .map_err(|e| e.to_string())?;
        }
    }
    // What the seed logged is not the case's.
    recorder.lines.lock().unwrap().clear();

    // The `winepath` answers: the case's own result locations, in order; a title whose `winepath` rejects answers nothing.
    let answers: VecDeque<Result<String, ()>> = if seed["winepath"] == json!("rejects") {
        VecDeque::from([Err(())])
    } else if seed["winepath"] == json!("empty") {
        // 92.2-21: the derived case's one answer is `""` (its expected result no longer lists the location).
        VecDeque::from([Ok(String::new())])
    } else {
        case["result"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                Ok(l["location"]
                    .as_str()
                    .unwrap_or_default()
                    .replace("<HOME>", &home.to_string_lossy()))
            })
            .collect()
    };
    let wine = Arc::new(ScriptWine {
        answers: Mutex::new(answers),
        asked: Mutex::new(Vec::new()),
    });

    // The runner host: what the oracle's `process.env` held for the variables the expansion reads.
    let home_text = home.to_string_lossy().into_owned();
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    env.insert("HOME".to_string(), home_text.clone());
    if platform == Platform::Windows {
        env.insert("USERPROFILE".to_string(), home_text.clone());
        env.insert(
            "LOCALAPPDATA".to_string(),
            format!("{home_text}/AppData/Local"),
        );
        env.insert(
            "APPDATA".to_string(),
            format!("{home_text}/AppData/Roaming"),
        );
    }
    Ok(World {
        ctx,
        recorder,
        runner,
        replay,
        wine,
        roots,
        platform,
        env,
        user_data,
        _tmp: tmp,
    })
}

// ---------------------------------------------------------------------------------------------------------
// The call
// ---------------------------------------------------------------------------------------------------------

/// What an entry answered: its result as the recording writes it, and whether it threw.
struct Driven {
    result: Value,
    threw: bool,
}

fn locations_of(world: &World, list: &Value) -> Vec<SaveLocation> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|l| SaveLocation {
            name: l["name"].as_str().unwrap_or_default().to_string(),
            location: world
                .roots
                .expand(l["location"].as_str().unwrap_or_default()),
        })
        .collect()
}

async fn drive(world: &World, name: &str, case: &Value) -> Result<Driven, String> {
    let args = &case["input"]["args"];
    let host = RunnerHost {
        env: world.env.clone(),
        path: String::new(),
    };
    let app = args["appName"].as_str().ok_or("appName")?;
    match case["entry"].as_str() {
        Some("getDefaultSavePath") => {
            let seed = &case["input"]["seed"];
            let windows = world.platform == Platform::Windows;
            let home = world.roots.home.to_string_lossy().into_owned();
            let documents = if windows {
                case_documents(seed, &world.env, &home)
            } else {
                Some(format!("{home}/Documents"))
            };
            let ports = SavePorts {
                wine: world.wine.clone(),
                documents,
                // `hostPath: 'posix'`: the oracle ran a Windows platform with POSIX paths.
                flavor: PathFlavor {
                    windows,
                    windows_paths: windows && case["input"]["hostPath"] != json!("posix"),
                },
            };
            let already = locations_of(world, &args["alreadyDefined"]);
            match default_gog_save_paths(&world.ctx, &host, app, &already, &ports).await {
                Ok(list) => Ok(Driven {
                    result: Value::Array(
                        list.iter()
                            .map(|l| json!({ "name": l.name, "location": world.roots.normalise(&l.location) }))
                            .collect(),
                    ),
                    threw: false,
                }),
                Err(_) => Ok(Driven {
                    result: Value::Null,
                    threw: true,
                }),
            }
        }
        Some("GOGGame.syncSaves") => {
            let locations =
                (!args["gogSaves"].is_null()).then(|| locations_of(world, &args["gogSaves"]));
            let arg = args["arg"].as_str().ok_or("arg")?;
            match sync_saves(&world.ctx, &host, app, arg, locations.as_deref()).await {
                Ok(text) => Ok(Driven {
                    result: Value::String(world.roots.normalise(&text)),
                    threw: false,
                }),
                Err(_) => Ok(Driven {
                    result: Value::Null,
                    threw: true,
                }),
            }
        }
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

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
    same(
        name,
        &field("logSanitizer"),
        match args.log_sanitizer {
            Some(LogSanitizer::GogAuth) => json!("gogAuth"),
            None => Value::Null,
            Some(_) => json!("another sanitizer"),
        },
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("abortId"),
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("logMessagePrefix"),
        json!(args.log_message_prefix),
        recorded
            .get("logMessagePrefix")
            .cloned()
            .unwrap_or(Value::Null),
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
    // The caller's own log writers: the runner's is the call's, and the saves flows name none.
    let own = args
        .log_targets
        .iter()
        .filter(|t| serde_json::to_value(t).unwrap()["target"]["kind"] != json!("runner"))
        .count();
    let recorded_own = recorded["logTargets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["target"]["kind"] != json!("runner"))
        .count();
    same(name, &field("logTargets"), json!(own), json!(recorded_own))
}

/// The recorded log, as Rust writes a line: no prefix is the empty text.
fn recorded_logs(case: &Value) -> Result<Vec<LogEntry>, String> {
    case["log"]
        .as_array()
        .ok_or("log")?
        .iter()
        .map(|line| {
            let text = |i: usize| line[i].as_str().unwrap_or_default().to_string();
            Ok((text(0), text(1), text(2)))
        })
        .collect()
}

/// The `saveTimestamps.json` the world holds now, `null` when there is none.
fn timestamps_of(world: &World) -> Value {
    std::fs::read(world.user_data.join("gog_store/saveTimestamps.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null)
}

/// What a Windows host makes of the link a case seeds, for a result that differs: the path as the op forms it (`$HOME` joined
/// to the link with `/`), whether it exists as written and with `\\`, what `canonicalize` makes of it, the home's prefix and the
/// path flavour the case runs. Empty for a case with no link.
fn link_facts(world: &World, case: &Value) -> String {
    let Some(link) = case["input"]["seed"]["symlink"].as_str() else {
        return String::new();
    };
    let Some((at, _)) = link.split_once(" -> ") else {
        return String::new();
    };
    let home = world.roots.home.to_string_lossy().into_owned();
    let as_formed = format!("{home}/{at}");
    let backslashed = format!("{home}\\{}", at.replace('/', "\\"));
    let windows = world.platform == Platform::Windows;
    format!(
        " link-facts: flavor windows={windows} windows_paths={} home_verbatim={} as_formed exists={} backslashed exists={} \
         as_formed canonicalize={:?} as_formed is_symlink={}",
        windows && case["input"]["hostPath"] != json!("posix"),
        home.starts_with("\\\\?\\"),
        Path::new(&as_formed).exists(),
        Path::new(&backslashed).exists(),
        std::fs::canonicalize(&as_formed).map(|p| p.display().to_string()),
        std::fs::symlink_metadata(&as_formed)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false),
    )
}

/// One case.
async fn replay_case(name: &str, golden: &Value) -> Result<(), String> {
    let case = &expected_case(name, golden);
    let world = build_world(name, case)?;
    let before = timestamps_of(&world);
    let driven = drive(&world, name, case).await?;

    same(
        name,
        "result",
        driven.result.clone(),
        case["result"].clone(),
    )
    .map_err(|e| {
        // A result that differs on a Windows host: the log the run wrote says what it made of the path.
        let lines = world.recorder.lines.lock().unwrap().clone();
        let known = if HOST_WINDOWS {
            format!(" log {lines:?}{}", link_facts(&world, case))
        } else {
            String::new()
        };
        format!("{e}{}", world.roots.normalise(&known))
    })?;
    same(
        name,
        "threw",
        json!(driven.threw),
        json!(!case["threw"].is_null()),
    )?;
    world
        .replay
        .finish()
        .map_err(|e| format!("{name}: http: {e}"))?;
    let calls = world.runner.calls.lock().unwrap().clone();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls (count)",
        json!(calls.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (call, recorded)) in calls.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, call, recorded, &world.roots)?;
    }
    let asked: Vec<String> = world
        .wine
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|p| world.roots.normalise(p))
        .collect();
    let recorded_asked: Vec<String> = case["winepath"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|q| q["path"].as_str().unwrap_or_default().to_string())
        .collect();
    same(name, "winepath", json!(asked), json!(recorded_asked))?;
    let lines: Vec<LogEntry> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, prefix, text)| (level.clone(), prefix.clone(), world.roots.normalise(text)))
        .collect();
    same(name, "log", json!(lines), json!(recorded_logs(case)?))?;
    // A recording lists the files a case changed: one it does not name is the file the case left as it found it.
    let after = timestamps_of(&world);
    match case["stores"]["after"].get(TIMESTAMPS_FILE) {
        None => same(name, "stores (unchanged)", after, before)?,
        Some(recorded_after) => {
            same(
                name,
                "stores.before",
                before,
                case["stores"]["before"][TIMESTAMPS_FILE].clone(),
            )?;
            same(name, "stores.after", after, recorded_after.clone())?;
        }
    }
    Ok(())
}

async fn replay_all(cases: &[(String, Value)]) -> Result<Vec<String>, String> {
    let mut replayed = Vec::new();
    for (name, case) in cases {
        replay_case(name, case).await?;
        replayed.push(name.clone());
    }
    Ok(replayed)
}

#[tokio::test(start_paused = true)]
async fn golden_saves_replays_every_path_and_sync_case_to_the_floor() {
    let cases = golden_cases(FAMILY);
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert_eq!(cases.len(), count, "MANIFEST count");
    let replayed = replay_all(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("saves", replayed.len(), floor);
    assert_eq!(replayed.len(), count, "every case is compared");
}

/// 92.2-21 (HANDOFF [92-22]): `winepath` answered `""` for the only location, so the location is left out (the TS kept it and
/// `gogdl save-sync ""` ran), with the fixed warning, and the run still asked `winepath` exactly once. The derived case differs
/// from its recording (the answer the TS got) in the result and the log only.
#[tokio::test(start_paused = true)]
async fn an_empty_wine_path_leaves_the_location_out_and_no_empty_location_is_synced() {
    let (name, golden) = synthetic_cases().remove(0);
    assert_eq!(golden["result"][0]["location"], json!(""), "the TS kept it");
    let expected = expected_case(&name, &golden);
    assert_eq!(expected["result"], json!([]), "Rust leaves it out");
    assert_eq!(
        expected["log"],
        json!([[
            "warning",
            "Gog",
            "Leaving out save location \"__default\": its path resolved to nothing, so it was not synced"
        ]])
    );
    assert_eq!(
        expected["winepath"], golden["winepath"],
        "the question is still asked once"
    );
    replay_case(&name, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

/// WR-14: a 200 whose body is not JSON was not read either, so the lookup fails with the op's fixed word and one line that
/// names the title and no content. The case is derived in memory from the recorded 500, with only the response changed.
#[tokio::test(start_paused = true)]
async fn a_remote_config_body_that_is_not_json_is_an_error() {
    let name = "path--darwin--remote-config-failure";
    let mut case = golden_cases(FAMILY)
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the remote-config failure case")
        .1;
    case["http"][0]["response"]["status"] = json!(200);
    case["http"][0]["response"]["body"] = json!("<html>not json</html>");
    let world = build_world(name, &case).unwrap();
    let home = world.roots.home.to_string_lossy().into_owned();
    let ports = SavePorts {
        wine: world.wine.clone(),
        documents: Some(format!("{home}/Documents")),
        flavor: PathFlavor {
            windows: false,
            windows_paths: false,
        },
    };
    let host = RunnerHost {
        env: world.env.clone(),
        path: String::new(),
    };

    let answer = default_gog_save_paths(&world.ctx, &host, APP, &[], &ports).await;

    assert_eq!(
        answer.err().as_deref(),
        Some("gog_default_save_paths:failed")
    );
    world.replay.finish().unwrap();
    assert_eq!(
        world.recorder.lines.lock().unwrap().clone(),
        vec![(
            "error".to_string(),
            "Gog".to_string(),
            format!("Failed to get remote config information for {APP} : the answer is not JSON")
        )]
    );
}

/// Every case file is a `path--` or a `sync--` one and is replayed exactly once.
#[tokio::test(start_paused = true)]
async fn golden_saves_partition_replays_each_case_once() {
    let cases = golden_cases(FAMILY);
    for (name, _) in &cases {
        assert!(
            name.starts_with("path--") || name.starts_with("sync--"),
            "{name}: neither a path-- nor a sync-- case"
        );
    }
    let mut replayed = replay_all(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    let mut names: Vec<String> = cases.iter().map(|(n, _)| n.clone()).collect();
    replayed.sort();
    names.sort();
    assert_eq!(replayed, names);
    names.dedup();
    assert_eq!(names.len(), cases.len(), "no case is listed twice");
}

#[test]
fn deltas_json_names_exactly_the_deltas_this_file_names() {
    let deltas: Value = serde_json::from_str(
        &std::fs::read_to_string(golden_dir(FAMILY).join("deltas.json")).unwrap(),
    )
    .unwrap();
    let mut in_file: Vec<&String> = deltas.as_object().unwrap().keys().collect();
    in_file.sort();
    let mut named: Vec<&str> = DELTAS.iter().map(|(k, _)| *k).collect();
    named.sort_unstable();
    assert_eq!(in_file, named);
    let cases: Vec<String> = all_cases().into_iter().map(|(n, _)| n).collect();
    for (key, names) in DELTAS {
        assert!(!names.is_empty(), "{key} names no case");
        for case in *names {
            assert!(
                cases.iter().any(|c| c == case),
                "{key} names {case}, which is no case"
            );
        }
    }
}

/// A tempdir copy of a case with one field edited fails naming the case and the field.
#[tokio::test(start_paused = true)]
async fn golden_saves_replay_of_an_edited_copy_fails_naming_the_case_and_the_field() {
    let dir = tempfile::tempdir().unwrap();
    for (case, file) in [
        (
            "path--darwin--app-support",
            "path--darwin--app-support.json",
        ),
        ("sync--darwin--download", "sync--darwin--download.json"),
    ] {
        std::fs::copy(golden_dir(FAMILY).join(file), dir.path().join(file)).unwrap();
        let mut edited = golden_cases_in(dir.path())
            .into_iter()
            .find(|(name, _)| name == case)
            .unwrap()
            .1;
        replay_case(case, &edited).await.expect("the copy replays");
        edited["result"] = json!("a different answer");
        let failure = replay_case(case, &edited)
            .await
            .expect_err("an edited result fails");
        assert!(
            failure.contains(case) && failure.contains("result"),
            "{failure}"
        );
    }
}

/// A corrupt `saveTimestamps.json` (92-14): the store opens read-only, so the timestamp write is refused, where the TS reset the
/// file and wrote on. The sync is survived, answers what gogdl printed, says so in one fixed line that names no path, and the
/// corrupt bytes stay where they were. Recorded as a difference the store layer owns (no recording can hold a corrupt file, so it
/// has no key): the next sync starts from `0` until the file is readable again.
#[tokio::test(start_paused = true)]
async fn a_corrupt_timestamps_file_is_survived_and_never_overwritten() {
    let name = "sync--darwin--download";
    let case = golden_cases(FAMILY)
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the download case")
        .1;
    let world = build_world(name, &case).unwrap();
    let dir = world.user_data.join("gog_store");
    std::fs::create_dir_all(&dir).unwrap();
    let corrupt = "{ this is not json";
    std::fs::write(dir.join("saveTimestamps.json"), corrupt).unwrap();

    let driven = drive(&world, name, &case).await.unwrap();

    assert!(!driven.threw);
    assert_eq!(
        driven.result, case["result"],
        "the answer is what gogdl printed"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("saveTimestamps.json")).unwrap(),
        corrupt,
        "the corrupt bytes stay where they were"
    );
    let lines = world.recorder.lines.lock().unwrap().clone();
    assert_eq!(
        lines,
        vec![
            (
                "info".to_string(),
                "Gog".to_string(),
                "Syncing saves for Capture Title".to_string()
            ),
            (
                "warning".to_string(),
                "Gog".to_string(),
                format!("Could not store the save timestamp of {APP}")
            ),
        ]
    );
}

/// `gog-sync-saves-arg-is-a-closed-set`: the refusal comes before the credentials, so a title with none asks gogdl for nothing.
#[tokio::test(start_paused = true)]
async fn a_direction_outside_the_four_is_refused_before_credentials_and_before_a_run() {
    let name = "sync--darwin--no-credentials";
    let mut case = golden_cases(FAMILY)
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the no-credentials case")
        .1;
    for arg in [
        "",
        "--anything-at-all",
        "--skip-upload --force-upload",
        "--accept-path",
    ] {
        case["input"]["args"]["arg"] = json!(arg);
        let world = build_world(name, &case).unwrap();
        let driven = drive(&world, name, &case).await.unwrap();
        assert!(driven.threw, "{arg:?} is refused");
        assert!(
            world.runner.calls.lock().unwrap().is_empty(),
            "{arg:?}: not even `gogdl auth` runs"
        );
        assert!(
            world.recorder.lines.lock().unwrap().is_empty(),
            "{arg:?}: nothing is logged"
        );
        assert_eq!(
            timestamps_of(&world),
            Value::Null,
            "{arg:?}: nothing is stored"
        );
    }
}

/// Every delta key is applied by exactly one transform, to exactly the cases it names.
#[test]
fn each_delta_key_is_applied_by_one_transform_to_the_cases_it_names() {
    let cases = all_cases();
    assert_eq!(TRANSFORMS.len(), DELTAS.len(), "one transform per key");
    for (key, names) in DELTAS {
        let transforms: Vec<&Transform> = TRANSFORMS
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, f)| f)
            .collect();
        assert_eq!(transforms.len(), 1, "{key}: exactly one transform");
        let mut changed: Vec<&str> = cases
            .iter()
            .filter(|(_, golden)| {
                let mut edited = golden.clone();
                transforms[0](&mut edited);
                edited != *golden
            })
            .map(|(name, _)| name.as_str())
            .collect();
        changed.sort_unstable();
        let mut named: Vec<&str> = names.to_vec();
        named.sort_unstable();
        assert_eq!(
            changed, named,
            "{key}: the transform changes the cases it names, and only them"
        );
    }
}

/// Quirk (b): no log line of a save-path or sync run holds the profile, the install folder, a resolved location or a `winepath`
/// answer (T-92-117; the runner's own command line is 92-14's sanitizer's).
#[tokio::test(start_paused = true)]
async fn no_save_log_line_carries_a_path() {
    let mut checked = 0;
    for (name, golden) in all_cases() {
        let case = expected_case(&name, &golden);
        let world = build_world(&name, &case).unwrap();
        let driven = drive(&world, &name, &case).await.unwrap();
        let home = world.roots.home.to_string_lossy().into_owned();
        let mut secrets = vec![home.clone(), format!("{home}/Games")];
        for location in driven.result.as_array().into_iter().flatten() {
            let text = location["location"].as_str().unwrap_or_default();
            if !text.is_empty() {
                secrets.push(world.roots.expand(text));
            }
        }
        for line in world.recorder.lines.lock().unwrap().iter() {
            for secret in &secrets {
                assert!(
                    !line.2.contains(secret.as_str()),
                    "{name}: a log line carries a path: {line:?}"
                );
            }
            checked += 1;
        }
    }
    assert!(
        checked >= 20,
        "the lines of every case were read: {checked}"
    );
}
