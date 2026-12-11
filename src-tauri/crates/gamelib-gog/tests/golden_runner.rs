//! `golden/runner` replayed through `run_gogdl` (92-14, D-10, D-13), and every real gogdl transcript through the
//! production seam over the stub.
//!
//! `golden/runner` (33 cases, recorded in 92-06 from the TypeScript `runRunnerCommand`) records, per call, what
//! `callRunner` was handed. The crate-added half of that call is the crate's alone: the two words it prepends
//! (`--auth-config-path <auth.json>`), `GOGDL_CONFIG_PATH` last in the env, the runner's name, binary, directory and
//! log prefix, the log sanitizer and the spawn class. Each case here decodes its recorded argv back into a
//! [`GogdlCommand`] (the decoder `golden_argv.rs` shares), hands the caller-chosen fields (abort id, log message
//! prefix, observe, skip-error-handler, the caller's env, the log writers) to `run_gogdl` as [`RunOptions`], and a
//! recording [`GogRunner`] checks every field it was handed against the recording. Roots map to the placeholders the
//! TS harness wrote (`<HOME>`, `<CONFIG>`, `<BIN>`, `<BIN>/<ARCH>`). `delivered` (what the observer saw) and the
//! result of the `version--*` cases are checked too.
//!
//! A tempdir copy of a case with one field edited fails naming the case and the field. The floor
//! (`RUNNER_REPLAY_FLOOR`) equals the MANIFEST's.
//!
//! The second half replays every `source: real` transcript except `launch-*` (92-24's) through the stub and the
//! production `CallRunnerSeam`: the run's stdout and stderr equal the trimmed pipes (or, for a failed run, the
//! seam's fixed `Process exited with code N`). `REAL_TRANSCRIPT_FLOOR` is the measured count.
#![cfg(feature = "harness")]

mod argv_decode;
#[allow(dead_code)]
mod common;

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use argv_decode::decode;
use common::*;
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_gog::command::GogdlCommand;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::runner::{run_gogdl, GogRunner, RunOptions, SeamFuture};
use gamelib_gog::testing::{
    assert_floor, golden_cases, golden_cases_in, golden_dir, list_transcript_ids,
    load_transcript_named, manifest_of,
};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LogHandOff, NullSink, OutputSink};
use gamelib_log::format::is_js_space;
use serde_json::{json, Value};

/// The cases of `golden/runner`; the committed `MANIFEST.json` must equal it.
const RUNNER_REPLAY_FLOOR: usize = 33;
/// The real, non-`launch` gogdl transcripts, measured.
const REAL_TRANSCRIPT_FLOOR: usize = 16;

/// Real transcripts that are not gogdl runs, each with the reason.
const NOT_GOGDL: &[(&str, &str)] = &[(
    "comet-session",
    "a comet argv (--access-token ...), not gogdl: the comet run is a later plan's",
)];

// ---------------------------------------------------------------------------------------------------------
// The recording runner
// ---------------------------------------------------------------------------------------------------------

/// One scripted reply: the chunks the child prints and how it exits.
struct Reply {
    chunks: Vec<(Pipe, String)>,
    code: Option<i64>,
}

/// A [`GogRunner`] that records every call it is handed and answers the scripted reply for that call, the way
/// `callRunner` builds a result: the trimmed texts of a clean exit, the fixed `Process exited with code N` of a failed
/// one. A reply's chunks go to the sink only for a call that observes (the TS `onOutput`).
struct ReplayRunner {
    replies: Mutex<VecDeque<Reply>>,
    calls: Mutex<Vec<RunnerCallArgs>>,
}

impl ReplayRunner {
    fn new(replies: Vec<Reply>) -> Arc<ReplayRunner> {
        Arc::new(ReplayRunner {
            replies: Mutex::new(replies.into()),
            calls: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> Vec<RunnerCallArgs> {
        self.calls.lock().unwrap().clone()
    }
}

fn trimmed(text: &str) -> String {
    text.trim_matches(is_js_space).to_string()
}

impl GogRunner for ReplayRunner {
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
            let (mut stdout, mut stderr) = (String::new(), String::new());
            for (pipe, text) in &reply.chunks {
                if observe {
                    sink.chunk(*pipe, text);
                }
                match pipe {
                    Pipe::Stdout => stdout.push_str(text),
                    Pipe::Stderr => stderr.push_str(text),
                }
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

/// What an observer is handed, in order.
#[derive(Default)]
struct Collector {
    texts: Mutex<Vec<String>>,
}

impl OutputSink for Collector {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.texts.lock().unwrap().push(text.to_string());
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

/// `text` with every path that follows one of `placeholders` spelled with `/` only (a golden writes
/// `<CONFIG>/x`; on Windows the crate joins with `\`).
fn slash_after_placeholders(text: &str, placeholders: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, placeholder)) = placeholders
        .iter()
        .filter_map(|p| rest.find(p).map(|at| (at, *p)))
        .min_by_key(|(at, _)| *at)
    {
        let tail_from = at + placeholder.len();
        out.push_str(&rest[..tail_from]);
        let tail = &rest[tail_from..];
        let end = tail
            .find(|c: char| c == '"' || c == '\'' || c.is_whitespace())
            .unwrap_or(tail.len());
        out.push_str(&tail[..end].replace("\\\\", "/").replace('\\', "/"));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// The real roots of one replayed case and the swap back to the recording's placeholders.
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
        pairs.sort_by_key(|(real, _)| Reverse(real.len()));
        let mut out = text.to_string();
        for (real, placeholder) in &pairs {
            out = out.replace(real.as_str(), placeholder);
        }
        let out = slash_after_placeholders(&out, &["<CONFIG>", "<BIN>", "<HOME>"]);
        out.replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
    }
}

/// The platform a case records.
fn platform_of(case: &Value) -> Result<Platform, String> {
    match case["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("linux") => Ok(Platform::Linux),
        Some("win32") => Ok(Platform::Windows),
        other => Err(format!("a platform of {other:?}")),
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

// ---------------------------------------------------------------------------------------------------------
// golden/runner
// ---------------------------------------------------------------------------------------------------------

fn same(name: &str, at: usize, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: call {at}: {field}: the crate handed {got}, the recording has {recorded}"
        ))
    }
}

/// The words of a recorded call.
fn recorded_words(name: &str, at: usize, call: &Value) -> Result<Vec<String>, String> {
    call["commandParts"]
        .as_array()
        .ok_or_else(|| format!("{name}: call {at}: no commandParts"))?
        .iter()
        .map(|w| {
            w.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{name}: call {at}: a word is not text"))
        })
        .collect()
}

/// The scripted replies of a case.
fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .ok_or_else(|| format!("{name}: no reply"))?
        .iter()
        .map(|reply| {
            let chunks = reply["chunks"]
                .as_array()
                .ok_or_else(|| format!("{name}: a reply with no chunks"))?
                .iter()
                .map(|c| {
                    let pipe = match c["pipe"].as_str() {
                        Some("stdout") => Pipe::Stdout,
                        Some("stderr") => Pipe::Stderr,
                        other => return Err(format!("{name}: a chunk's pipe is {other:?}")),
                    };
                    Ok((pipe, c["text"].as_str().unwrap_or("").to_string()))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Reply {
                chunks,
                code: reply["exit"]["code"].as_i64(),
            })
        })
        .collect()
}

/// What the crate was handed for one call, against what the recording has.
fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    roots: &Roots,
    with_log_targets: bool,
) -> Result<(), String> {
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    same(
        name,
        at,
        "commandParts",
        json!(words),
        recorded["commandParts"].clone(),
    )?;
    let runner = &args.runner;
    let got_runner = json!({
        "name": runner.name.as_str(),
        "bin": runner.bin,
        "dir": runner.dir.as_deref().map(|d| roots.normalise(d)),
        "logPrefix": runner.log_prefix,
    });
    same(name, at, "runner", got_runner, recorded["runner"].clone())?;
    let env: Vec<Value> = args
        .env
        .0
        .iter()
        .map(|(k, v)| json!([k, roots.normalise(v)]))
        .collect();
    same(name, at, "env", Value::Array(env), recorded["env"].clone())?;
    let sanitizer = match args.log_sanitizer {
        Some(LogSanitizer::GogAuth) => json!("gogAuth"),
        None => Value::Null,
        Some(_) => json!("another sanitizer"),
    };
    same(
        name,
        at,
        "logSanitizer",
        sanitizer,
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        at,
        "abortId",
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        at,
        "logMessagePrefix",
        json!(args.log_message_prefix),
        recorded
            .get("logMessagePrefix")
            .cloned()
            .unwrap_or(Value::Null),
    )?;
    same(
        name,
        at,
        "observe",
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    same(
        name,
        at,
        "streamId",
        json!(args.observe),
        json!(recorded.get("streamId").is_some()),
    )?;
    same(
        name,
        at,
        "skipErrorHandler",
        json!(args.skip_error_handler),
        json!(recorded["skipErrorHandler"].as_bool().unwrap_or(false)),
    )?;
    // The log writers are the caller's (the sidecar's hand-off): an op that hands none (`gog_version`) is not asked.
    if with_log_targets {
        let recorded_targets: Vec<LogHandOff> =
            serde_json::from_value(recorded["logTargets"].clone())
                .map_err(|e| format!("{name}: call {at}: logTargets: {e}"))?;
        same(
            name,
            at,
            "logTargets",
            serde_json::to_value(&args.log_targets).map_err(|e| format!("{name}: {e}"))?,
            serde_json::to_value(&recorded_targets).map_err(|e| format!("{name}: {e}"))?,
        )?;
    }
    if args.spawn_class != SpawnClassArg::Helper {
        return Err(format!("{name}: call {at}: spawnClass: not a helper"));
    }
    Ok(())
}

/// Replays one case. `Ok` is a compared case.
async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let platform = platform_of(case).map_err(|e| format!("{name}: {e}"))?;
    let calls = case["runnerCalls"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or_else(|| format!("{name}: records no runner call"))?;
    let first = recorded_words(name, 0, &calls[0])?;
    // `<HOME>/<rel>/gog_store/auth.json`: the user-data folder is `<HOME>/<rel>`.
    let rel = first
        .get(1)
        .and_then(|p| p.strip_prefix("<HOME>/"))
        .and_then(|p| p.strip_suffix("/gog_store/auth.json"))
        .ok_or_else(|| {
            format!(
                "{name}: the auth path {:?} is not <HOME>/.../gog_store/auth.json",
                first.get(1)
            )
        })?
        .to_string();

    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    let user_data = home.join(&rel);
    for dir in [&home, &app, &public, &user_data] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let settings = &case["input"]["seed"]["settings"];
    if settings.is_object() {
        std::fs::write(
            app.join("config.json"),
            json!({ "version": "v0", "defaultSettings": settings }).to_string(),
        )
        .map_err(|e| e.to_string())?;
    }
    if settings["altGogdlBin"].as_str().is_none() {
        write_bundled_gogdl(&public, platform);
    }
    let paths = GogPaths::derive(&app, &user_data, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.gogdl_config_root.clone(),
        bin: public.join("bin"),
    };
    let runner = ReplayRunner::new(replies_of(name, case)?);
    let launch = launch_ctx_at(&app, &user_data, Shutdown::new(), None, Some(public));
    let ctx = GogCtx::new(launch, paths, platform).with_runner(runner.clone());

    let mut delivered: Vec<Vec<String>> = Vec::new();
    let mut exec: Vec<Option<ExecResult>> = Vec::new();
    if case["entry"] == "getGogdlVersion" {
        // The op: `getGogdlVersion` is `gog_version`.
        let host = json!({ "env": {}, "path": "" });
        let returned = gamelib_gog::dispatch("gog_version", &[host], &ctx)
            .await
            .map_err(|e| format!("{name}: gog_version failed: {e}"))?;
        same(
            name,
            0,
            "result.returned",
            returned,
            case["result"]["returned"].clone(),
        )?;
        delivered.push(Vec::new());
        exec.push(None);
    } else {
        for (at, call) in calls.iter().enumerate() {
            let words = recorded_words(name, at, call)?;
            let tail = words
                .get(2..)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| format!("{name}: call {at}: no words after the prefix"))?;
            let command = decode(name, tail)?;
            let env: Vec<(String, String)> = call["env"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|pair| {
                    let (k, v) = (pair[0].as_str()?, pair[1].as_str()?);
                    (k != "GOGDL_CONFIG_PATH").then(|| (k.to_string(), v.to_string()))
                })
                .collect();
            let log_targets: Vec<LogHandOff> =
                serde_json::from_value(call["logTargets"].clone())
                    .map_err(|e| format!("{name}: call {at}: logTargets: {e}"))?;
            let options = RunOptions {
                abort_id: call["abortId"].as_str().map(str::to_string),
                log_message_prefix: call["logMessagePrefix"].as_str().map(str::to_string),
                log_targets,
                observe: call["observe"].as_bool().unwrap_or(false),
                skip_error_handler: call["skipErrorHandler"].as_bool().unwrap_or(false),
                env,
                ..RunOptions::default()
            };
            let collector = Arc::new(Collector::default());
            let sink: Arc<dyn OutputSink> = collector.clone();
            let result = run_gogdl(&ctx, &command, options, &RunnerHost::default(), sink)
                .await
                .map_err(|e| format!("{name}: call {at}: refused: {}", e.text()))?;
            delivered.push(collector.texts.lock().unwrap().clone());
            exec.push(Some(result));
        }
    }

    let seen = runner.calls();
    if seen.len() != calls.len() {
        return Err(format!(
            "{name}: the crate ran {} calls, the recording has {}",
            seen.len(),
            calls.len()
        ));
    }
    for (at, (args, recorded)) in seen.iter().zip(calls).enumerate() {
        check_call(
            name,
            at,
            args,
            recorded,
            &roots,
            case["entry"] != "getGogdlVersion",
        )?;
    }
    same(
        name,
        0,
        "delivered",
        json!(delivered),
        case["delivered"].clone(),
    )?;
    let results = case["result"]["execResults"].as_array();
    for (at, result) in exec.iter().enumerate() {
        let (Some(result), Some(recorded)) = (result, results.and_then(|r| r.get(at))) else {
            continue;
        };
        same(
            name,
            at,
            "result.stdout",
            json!(result.stdout),
            recorded["stdout"].clone(),
        )?;
        same(
            name,
            at,
            "result.stderr",
            json!(result.stderr),
            recorded["stderr"].clone(),
        )?;
        same(
            name,
            at,
            "result.error",
            json!(result.error),
            recorded.get("error").cloned().unwrap_or(Value::Null),
        )?;
    }
    Ok(())
}

/// Replays `cases`; `Ok` carries the number compared.
async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        replay_case(name, case).await?;
        compared += 1;
    }
    Ok(compared)
}

#[tokio::test]
async fn golden_runner_calls_are_what_the_crate_hands_call_runner() {
    let cases = golden_cases("runner");
    let (count, floor) = manifest_of(&golden_dir("runner"));
    assert_eq!(
        cases.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        floor, RUNNER_REPLAY_FLOOR,
        "the manifest floor equals the floor this file carries"
    );
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/runner replay", compared, RUNNER_REPLAY_FLOOR);
}

/// Writes `case` as `<dir>/<name>.json`.
fn write_case(dir: &Path, name: &str, case: &Value) {
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec(case).expect("case serialises"),
    )
    .expect("case writes");
}

/// 82 D-05: the comparison is proved able to fail. A tempdir copy of a case with one field edited fails naming the
/// case and the field, for each field the crate adds or an op chooses. (The caller-chosen fields of a `run_gogdl`
/// call are read from the recording and passed through, so only an op that picks its own, `gog_version`, can be wrong
/// about its abort id.)
#[tokio::test]
async fn a_tempdir_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("runner");
    let find = |wanted: &str| {
        cases
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("{wanted}"))
    };

    type Edit = fn(&mut Value);
    let edits: [(&str, &str, Edit); 8] = [
        ("download--darwin", "env", |c| {
            c["runnerCalls"][1]["env"][0][1] = json!("<HOME>/elsewhere");
        }),
        ("download--darwin", "logSanitizer", |c| {
            c["runnerCalls"][1]["logSanitizer"] = json!("gogAuth");
        }),
        ("download--darwin", "runner", |c| {
            c["runnerCalls"][1]["runner"]["logPrefix"] = json!("Legendary");
        }),
        ("download--darwin", "commandParts", |c| {
            c["runnerCalls"][1]["commandParts"][1] = json!("<HOME>/somewhere/auth.json");
        }),
        ("download--darwin", "streamId", |c| {
            c["runnerCalls"][1]["observe"] = json!(false);
        }),
        ("download--darwin", "delivered", |c| {
            c["delivered"][1] = json!(["other text\n"]);
        }),
        ("version--darwin", "abortId", |c| {
            c["runnerCalls"][0]["abortId"] = json!("another-id");
        }),
        ("version--win32", "runner", |c| {
            c["runnerCalls"][0]["runner"]["bin"] = json!("gogdl");
        }),
    ];
    for (name, field, edit) in edits {
        let dir = tempfile::tempdir().expect("tempdir");
        let original = find(name);
        // The unedited copy replays.
        write_case(dir.path(), name, &original);
        assert_eq!(
            replay_cases(&golden_cases_in(dir.path())).await,
            Ok(1),
            "{name}"
        );
        let mut copy = original;
        edit(&mut copy);
        write_case(dir.path(), name, &copy);
        let err = replay_cases(&golden_cases_in(dir.path()))
            .await
            .expect_err(field);
        assert!(err.contains(name) && err.contains(field), "{field}: {err}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// Real transcripts through the production seam
// ---------------------------------------------------------------------------------------------------------

/// The real, non-`launch` gogdl transcripts through `run_gogdl`, the production seam and the stub. `Ok` carries the
/// number compared.
async fn replay_real_transcripts(ids: &[String]) -> Result<usize, String> {
    let mut compared = 0;
    for id in ids {
        let transcript = load_transcript_named(id);
        if transcript.meta["source"] != "real" || id.starts_with("launch-") {
            continue;
        }
        if NOT_GOGDL.iter().any(|(name, _)| name == id) {
            continue;
        }
        let words: Vec<String> = transcript.meta["argv"]
            .as_array()
            .ok_or_else(|| format!("{id}: no argv"))?
            .iter()
            .filter_map(|w| w.as_str().map(str::to_string))
            .collect();
        let tail = words
            .get(2..)
            .filter(|_| words.first().map(String::as_str) == Some("--auth-config-path"))
            .ok_or_else(|| format!("{id}: argv is not --auth-config-path <path> <words>"))?;
        let command: GogdlCommand = decode(id, tail)?;

        let rig = Rig::new();
        let case = common::transcript(id);
        let host: RunnerHost =
            serde_json::from_value(rig.host(&case)).map_err(|e| format!("{id}: {e}"))?;
        let result = run_gogdl(
            &rig.ctx,
            &command,
            RunOptions::default(),
            &host,
            Arc::new(NullSink),
        )
        .await
        .map_err(|e| format!("{id}: refused: {}", e.text()))?;
        if rig.spawn_count() != 1 {
            return Err(format!(
                "{id}: the stub was spawned {} times",
                rig.spawn_count()
            ));
        }
        let exit = &transcript.meta["exit"];
        match (exit["code"].as_i64(), exit["signal"].as_str()) {
            (Some(0), None) => {
                let stdout = trimmed(&transcript.pipe_text(gamelib_gog::testing::Pipe::Stdout));
                let stderr = trimmed(&transcript.pipe_text(gamelib_gog::testing::Pipe::Stderr));
                if result.error.is_some() || result.stdout != stdout || result.stderr != stderr {
                    return Err(format!(
                        "{id}: the seam answered stdout {:?} stderr {:?} error {:?}, the transcript printed stdout {stdout:?} stderr {stderr:?}",
                        result.stdout, result.stderr, result.error
                    ));
                }
            }
            (Some(code), None) => {
                let want = format!("Process exited with code {code}");
                if result.error.as_deref() != Some(want.as_str()) {
                    return Err(format!("{id}: error {:?}, wanted {want:?}", result.error));
                }
            }
            _ => return Err(format!("{id}: an exit of {exit}")),
        }
        compared += 1;
    }
    Ok(compared)
}

#[tokio::test]
async fn every_real_gogdl_transcript_runs_through_the_seam() {
    let ids = list_transcript_ids();
    let compared = replay_real_transcripts(&ids)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_floor(
        "real transcripts through run_gogdl",
        compared,
        REAL_TRANSCRIPT_FLOOR,
    );
    assert_eq!(
        compared, REAL_TRANSCRIPT_FLOOR,
        "the floor is the measured count"
    );
}

#[test]
fn the_exempt_transcripts_are_real_and_named() {
    for (id, reason) in NOT_GOGDL {
        assert!(!reason.is_empty());
        let transcript = load_transcript_named(id);
        assert_eq!(transcript.meta["source"], "real", "{id}");
        assert_ne!(
            transcript.meta["argv"][0], "--auth-config-path",
            "{id} is a gogdl run after all"
        );
    }
}
