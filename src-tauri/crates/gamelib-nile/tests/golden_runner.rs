//! `golden/runner` replayed through `run_nile` (92.2-15, D-02, D-13): every request the TypeScript sends nile is what
//! the crate hands `call_runner`, and every result the recording delivers is what the caller is handed back.
//!
//! `golden/runner` (42 cases, recorded in 92.2-04 from the TypeScript `runRunnerCommand`, 14 commands on three
//! platforms) records, per call, what `callRunner` was handed. Each case here rebuilds its [`NileCommand`] from the
//! recorded `entry` and `input` (the rule `golden_argv.rs` proves), hands the caller-chosen fields (the log writers and
//! the caller's env) to `run_nile` as [`RunOptions`], and a recording [`NileRunner`] checks every field it was handed
//! against the recording: the argv, the env pairs, the runner's name, binary, directory and log prefix, the log
//! writers, the log message prefix, the log sanitizer, the abort id, the observe flag and its stream id, and the spawn
//! class. Roots map to the placeholders the TS harness wrote (`<HOME>`, `<CONFIG>`, `<BIN>`, `<BIN>/<ARCH>`).
//!
//! The recorded reply is scripted into the runner: a `result` reply is the `ExecResult` it holds, and a `transcript`
//! reply prints the case's `delivered` chunks and exits with the transcript's code the way `callRunner` builds a result
//! (the trimmed texts of a clean exit, the fixed `Process exited with code N` of a failed one). `delivered` (what the
//! observer saw) and the `ExecResult` the call returns are compared with the recording. The `getNileVersion` case runs
//! once more through the `nile_version` op, whose answer is the recorded `result.returned`.
//!
//! A tempdir copy of a case with one field edited fails naming the case and the field. The floor
//! (`RUNNER_REPLAY_FLOOR`) equals the MANIFEST's.
#![cfg(feature = "harness")]

use std::cmp::Reverse;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_log::format::is_js_space;
use gamelib_nile::command::{NileCommand, Secret};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::runner::{run_nile, NileRunner, RunOptions, SeamFuture};
use gamelib_nile::testing::{
    assert_floor, delivered_pieces, golden_cases, golden_dir, host_form_value, manifest_of,
    HOST_WINDOWS,
};
use serde_json::{json, Value};

#[allow(dead_code)]
mod common;

/// The cases of `golden/runner`; the committed `MANIFEST.json` must equal it.
const RUNNER_REPLAY_FLOOR: usize = 42;

/// The path tokens the `runner` goldens write where a real root stood in the recording.
const PATH_PLACEHOLDERS: &[&str] = &["<HOME>", "<CONFIG>", "<BIN>", "<ARCH>"];

// ---------------------------------------------------------------------------------------------------------
// The recording runner
// ---------------------------------------------------------------------------------------------------------

/// One scripted reply: what the child prints and how the run ends.
enum Reply {
    /// The `ExecResult` the recording holds, handed back as it is. The run prints nothing.
    Result(ExecResult),
    /// A run that prints `chunks` and exits with `code`.
    Transcript {
        chunks: Vec<(Pipe, String)>,
        code: Option<i64>,
    },
}

/// A [`NileRunner`] that records every call it is handed and answers the scripted reply for that call, the way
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

impl NileRunner for ReplayRunner {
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
            let (chunks, code) = match reply {
                Reply::Result(result) => return result,
                Reply::Transcript { chunks, code } => (chunks, code),
            };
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
            match code {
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

/// What an observer is handed, in order, with the pipe it came on.
#[derive(Default)]
struct Collector {
    pieces: Mutex<Vec<Value>>,
}

impl OutputSink for Collector {
    fn chunk(&self, pipe: Pipe, text: &str) {
        let pipe = match pipe {
            Pipe::Stdout => "stdout",
            Pipe::Stderr => "stderr",
        };
        self.pieces
            .lock()
            .unwrap()
            .push(json!({ "pipe": pipe, "text": text }));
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
        let out = host_form_value(
            &Value::String(out),
            &["<CONFIG>", "<BIN>", "<HOME>"],
            HOST_WINDOWS,
        );
        out.as_str()
            .unwrap_or_default()
            .replace(&format!("<BIN>/{}", node_arch()), "<BIN>/<ARCH>")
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
// The command a case names
// ---------------------------------------------------------------------------------------------------------

fn text(value: &Value, key: &str, name: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{name}: input.{key} is missing or not text"))
}

/// The folder the replayed updates name.
const UPDATE_FOLDER: &str = "/games/Oracle";

/// The recording with the one word pair the TS left out: `update` names the game's folder (`--path`), because nile otherwise
/// updates its default folder (quick 261228-8i2). Every other recorded word is compared as it is.
fn with_update_folder(case: &Value) -> Value {
    let mut case = case.clone();
    if case["entry"] == "NileGame.update" {
        let words = case["runnerCalls"][0]["commandParts"]
            .as_array_mut()
            .expect("commandParts");
        assert_eq!(words[0], "update");
        words.splice(1..1, [json!("--path"), json!(UPDATE_FOLDER)]);
    }
    case
}

/// The command a case's `entry` and `input` name. `recorded` is the recorded argv, read only for `verify`'s path (the
/// one value an input does not carry: it is read from the seeded install state).
fn command_of(name: &str, case: &Value, recorded: &[String]) -> Result<NileCommand, String> {
    let input = &case["input"];
    let workers = input["maxWorkers"].as_u64().map(|n| n as u32);
    let app = || text(input, "appName", name);
    Ok(match case["entry"].as_str().unwrap_or("") {
        "getNileVersion" => NileCommand::Version,
        "NileLibraryManager.refresh" => NileCommand::LibrarySync,
        "NileLibraryManager.listUpdateableGames" => NileCommand::ListUpdates,
        "NileLibraryManager.getInstallInfo" => NileCommand::InstallInfo { app: app()? },
        "NileGame.install" => NileCommand::Install {
            base_path: text(input, "path", name)?,
            max_workers: workers,
            app: app()?,
        },
        "NileGame.importGame" => NileCommand::Import {
            path: text(input, "folderPath", name)?,
            app: app()?,
        },
        "NileGame.repair" => NileCommand::Verify {
            path: recorded
                .get(2)
                .ok_or_else(|| format!("{name}: verify records no path"))?
                .clone(),
            app: app()?,
        },
        "NileGame.uninstall" => NileCommand::Uninstall { app: app()? },
        "NileGame.update" => NileCommand::Update {
            path: UPDATE_FOLDER.to_string(),
            max_workers: workers,
            app: app()?,
        },
        "NileUser.getLoginData" => NileCommand::LoginData,
        "NileUser.login" => NileCommand::Register {
            code: Secret::new(text(input, "code", name)?),
            code_verifier: Secret::new(text(input, "code_verifier", name)?),
            serial: Secret::new(text(input, "serial", name)?),
            client_id: Secret::new(text(input, "client_id", name)?),
        },
        "NileUser.logout" => NileCommand::Logout,
        other => return Err(format!("{name}: no NileCommand for entry `{other}`")),
    })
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

// ---------------------------------------------------------------------------------------------------------
// golden/runner
// ---------------------------------------------------------------------------------------------------------

/// Both sides go through `host_form_value` first (D-13): the recordings are darwin and linux runs, replayed on every
/// host, and on a Windows host the crate joins with `\` where the recording has `/`. On macOS and Linux
/// `host_form_value` is the identity, so those legs stay byte-exact.
fn same(name: &str, at: usize, field: &str, got: Value, recorded: Value) -> Result<(), String> {
    let got = host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS);
    let recorded = host_form_value(&recorded, PATH_PLACEHOLDERS, HOST_WINDOWS);
    if got == recorded {
        Ok(())
    } else {
        Err(format!(
            "{name}: call {at}: {field}: the crate handed {got}, the recording has {recorded}"
        ))
    }
}

/// The `ExecResult` a recorded `result` reply holds.
fn exec_of(result: &Value) -> ExecResult {
    ExecResult {
        stdout: result["stdout"].as_str().unwrap_or("").to_string(),
        stderr: result["stderr"].as_str().unwrap_or("").to_string(),
        full_command: String::new(),
        error: result["error"].as_str().map(str::to_string),
        abort: result["abort"].as_bool(),
    }
}

/// The scripted replies of a case. A transcript reply prints the case's `delivered` list for its call (the pieces the
/// recording's observer saw).
fn replies_of(name: &str, case: &Value) -> Result<Vec<Reply>, String> {
    case["reply"]
        .as_array()
        .ok_or_else(|| format!("{name}: no reply"))?
        .iter()
        .enumerate()
        .map(|(at, reply)| {
            if reply["result"].is_object() {
                return Ok(Reply::Result(exec_of(&reply["result"])));
            }
            let exit = &reply["transcript"]["meta"]["exit"];
            if !exit.is_object() {
                return Err(format!(
                    "{name}: reply {at} has neither result nor transcript"
                ));
            }
            let delivered = case["delivered"]
                .get(at)
                .ok_or_else(|| format!("{name}: no delivered list for call {at}"))?;
            let chunks = delivered_pieces(delivered)
                .into_iter()
                .map(|piece| (piece.pipe, piece.text))
                .collect();
            Ok(Reply::Transcript {
                chunks,
                code: exit["code"].as_i64(),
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
        Some(LogSanitizer::NileAuth) => json!("nileAuth"),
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
    // The stream id names the output frames of a call that observes: the recording has one exactly then.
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
    // The log writers are the caller's (the sidecar's hand-off): the `nile_version` op hands none and is not asked.
    if with_log_targets {
        let recorded_targets: Vec<LogHandOff> =
            serde_json::from_value(recorded.get("logTargets").cloned().unwrap_or(json!([])))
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

/// One replay context: the temp roots, the recording runner and the context over them.
struct Replay {
    _root: tempfile::TempDir,
    roots: Roots,
    runner: Arc<ReplayRunner>,
    ctx: NileCtx,
}

fn replay_ctx(name: &str, case: &Value) -> Result<Replay, String> {
    let platform = platform_of(case).map_err(|e| format!("{name}: {e}"))?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let home = root.path().join("home");
    let app = root.path().join("app");
    let public = root.path().join("public");
    for dir in [&home, &app, &public] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_bundled_nile(&public, platform);
    let paths = NilePaths::derive(&app, &home, &root.path().join("tools"));
    let roots = Roots {
        home: home.clone(),
        config: paths.config_dir.clone(),
        bin: public.join("bin"),
    };
    let runner = ReplayRunner::new(replies_of(name, case)?);
    let launch = common::launch_ctx_at(&app, &home, Shutdown::new(), None, Some(public));
    let ctx = NileCtx::new(launch, paths, platform).with_runner(runner.clone());
    Ok(Replay {
        _root: root,
        roots,
        runner,
        ctx,
    })
}

/// Replays one case. `Ok` is a compared case.
async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let case = &with_update_folder(case);
    let calls = case["runnerCalls"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or_else(|| format!("{name}: records no runner call"))?;
    let replay = replay_ctx(name, case)?;

    let mut delivered: Vec<Value> = Vec::new();
    let mut exec: Vec<ExecResult> = Vec::new();
    for (at, call) in calls.iter().enumerate() {
        let words = recorded_words(name, at, call)?;
        let command = command_of(name, case, &words)?;
        let env: Vec<(String, String)> = call["env"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| {
                let (k, v) = (pair[0].as_str()?, pair[1].as_str()?);
                (k != "NILE_CONFIG_PATH").then(|| (k.to_string(), v.to_string()))
            })
            .collect();
        let log_targets: Vec<LogHandOff> =
            serde_json::from_value(call.get("logTargets").cloned().unwrap_or(json!([])))
                .map_err(|e| format!("{name}: call {at}: logTargets: {e}"))?;
        let options = RunOptions {
            log_targets,
            env,
            ..RunOptions::default()
        };
        let collector = Arc::new(Collector::default());
        let sink: Arc<dyn OutputSink> = collector.clone();
        let result = run_nile(&replay.ctx, &command, options, &RunnerHost::default(), sink)
            .await
            .map_err(|e| format!("{name}: call {at}: refused: {}", e.text()))?;
        delivered.push(Value::Array(collector.pieces.lock().unwrap().clone()));
        exec.push(result);
    }

    let seen = replay.runner.calls();
    if seen.len() != calls.len() {
        return Err(format!(
            "{name}: the crate ran {} calls, the recording has {}",
            seen.len(),
            calls.len()
        ));
    }
    for (at, (args, recorded)) in seen.iter().zip(calls).enumerate() {
        check_call(name, at, args, recorded, &replay.roots, true)?;
    }
    same(
        name,
        0,
        "delivered",
        json!(delivered),
        case["delivered"].clone(),
    )?;
    for (at, (result, reply)) in exec
        .iter()
        .zip(case["reply"].as_array().unwrap())
        .enumerate()
    {
        // A `result` reply is the recorded `ExecResult`: the call hands it back as it is. A `transcript` reply is built
        // by the runner from the exit code, which the error text proves.
        let (want_stdout, want_stderr, want_error, want_abort) = if reply["result"].is_object() {
            // The recording's own `returned` is the independent source when it is an `ExecResult` (it was built by the
            // TS from the same run); else the reply is what the call must hand back unchanged.
            let returned = &case["result"]["returned"];
            let recorded = if returned["stdout"].is_string() && returned["stderr"].is_string() {
                exec_of(returned)
            } else {
                exec_of(&reply["result"])
            };
            (
                recorded.stdout,
                recorded.stderr,
                recorded.error,
                recorded.abort,
            )
        } else {
            let derived = derived_result(case, reply, at);
            // The golden is the expectation (WR-09); the result derived from the transcript only proves the golden is
            // consistent with it, so a golden and a Rust runner that agreed with each other but not with the recording
            // would fail here.
            let returned = &case["result"]["returned"];
            let entry = case["entry"].as_str().unwrap_or_default();
            if RETURNS_THE_RUN.contains(&entry) {
                let recorded = exec_of(returned);
                let recorded = (
                    recorded.stdout,
                    recorded.stderr,
                    recorded.error,
                    recorded.abort,
                );
                same(
                    name,
                    at,
                    "the golden's result, against its transcript",
                    json!(derived),
                    json!(recorded),
                )?;
                recorded
            } else {
                // A flow's own answer (`{ status, error }`) carries the run's error text as the recording saw it. A flow
                // whose answer carries nothing of the run (`refresh` answers its own constant) leaves the derived result
                // as the only record of it.
                if let Some(error) = returned["error"].as_str() {
                    same(
                        name,
                        at,
                        "the golden's error, against its transcript",
                        json!(derived.2),
                        json!(error),
                    )?;
                }
                derived
            }
        };
        same(
            name,
            at,
            "result.stdout",
            json!(result.stdout),
            json!(want_stdout),
        )?;
        same(
            name,
            at,
            "result.stderr",
            json!(result.stderr),
            json!(want_stderr),
        )?;
        same(
            name,
            at,
            "result.error",
            json!(result.error),
            json!(want_error),
        )?;
        same(
            name,
            at,
            "result.abort",
            json!(result.abort),
            json!(want_abort),
        )?;
    }
    // `getNileVersion` is the `nile_version` op: its answer is the recorded `result.returned`.
    if case["entry"] == "getNileVersion" {
        let again = replay_ctx(name, case)?;
        let returned = gamelib_nile::dispatch(
            "nile_version",
            &[json!({ "env": {}, "path": "" })],
            &again.ctx,
        )
        .await
        .map_err(|e| format!("{name}: nile_version failed: {e}"))?;
        same(
            name,
            0,
            "result.returned",
            returned,
            case["result"]["returned"].clone(),
        )?;
        let seen = again.runner.calls();
        let [args] = seen.as_slice() else {
            return Err(format!("{name}: the op ran {} calls", seen.len()));
        };
        // The op hands no log writers (the shell does, in 92.3), so they are not asked.
        check_call(name, 0, args, &calls[0], &again.roots, false)?;
    }
    Ok(())
}

/// The entries whose recorded answer is the run's own `ExecResult`, so the golden holds what the call must hand back.
const RETURNS_THE_RUN: [&str; 3] = [
    "NileGame.importGame",
    "NileGame.uninstall",
    "NileGame.repair",
];

/// The result a transcript reply derives: the runner's failure for a non-zero exit, else the trimmed pipes it delivered.
fn derived_result(
    case: &Value,
    reply: &Value,
    at: usize,
) -> (String, String, Option<String>, Option<bool>) {
    match reply["transcript"]["meta"]["exit"]["code"].as_i64() {
        Some(code) if code != 0 => {
            let message = format!("Process exited with code {code}");
            (String::new(), message.clone(), Some(message), None)
        }
        _ => {
            let (mut out, mut err) = (String::new(), String::new());
            for piece in delivered_pieces(&case["delivered"][at]) {
                match piece.pipe {
                    Pipe::Stdout => out.push_str(&piece.text),
                    Pipe::Stderr => err.push_str(&piece.text),
                }
            }
            (trimmed(&out), trimmed(&err), None, None)
        }
    }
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

/// Every case of a directory (a test builds its own), sorted by name.
fn cases_in(dir: &Path) -> Vec<(String, Value)> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let case =
                serde_json::from_str(&std::fs::read_to_string(dir.join(&name)).unwrap()).unwrap();
            (name.trim_end_matches(".json").to_string(), case)
        })
        .collect()
}

/// The comparison is proved able to fail (82 D-05): a tempdir copy of a case with one field edited fails naming the
/// case and the field, for each field the crate adds or a command chooses. (The log writers and the caller's env of a
/// `run_nile` call are read from the recording and passed through; the rest follow the command.)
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
    let edits: [(&str, &str, Edit); 12] = [
        ("install--darwin", "env", |c| {
            c["runnerCalls"][0]["env"][0][1] = json!("<HOME>/elsewhere");
        }),
        ("login-data--darwin", "logSanitizer", |c| {
            c["runnerCalls"][0]["logSanitizer"] = json!("gogAuth");
        }),
        ("install--darwin", "runner", |c| {
            c["runnerCalls"][0]["runner"]["logPrefix"] = json!("Legendary");
        }),
        ("install--darwin", "commandParts", |c| {
            c["runnerCalls"][0]["commandParts"][1] = json!("--other");
        }),
        ("install--darwin", "observe", |c| {
            c["runnerCalls"][0]["observe"] = json!(false);
        }),
        ("install--darwin", "streamId", |c| {
            c["runnerCalls"][0]
                .as_object_mut()
                .unwrap()
                .remove("streamId");
        }),
        ("version--darwin", "delivered", |c| {
            c["delivered"][0] = json!([{ "pipe": "stdout", "text": "other text\n" }]);
        }),
        ("install--darwin", "logMessagePrefix", |c| {
            c["runnerCalls"][0]["logMessagePrefix"] = json!("Updating oracle-app-0001");
        }),
        ("version--darwin", "abortId", |c| {
            c["runnerCalls"][0]["abortId"] = json!("another-id");
        }),
        ("version--win32", "runner", |c| {
            c["runnerCalls"][0]["runner"]["bin"] = json!("nile");
        }),
        ("uninstall--darwin", "result.error", |c| {
            c["result"]["returned"]["error"] = json!("Process exited with code 2");
        }),
        ("import--darwin", "result.abort", |c| {
            c["result"]["returned"]["abort"] = json!(false);
        }),
    ];
    for (name, field, edit) in edits {
        let dir = tempfile::tempdir().expect("tempdir");
        let original = find(name);
        // The unedited copy replays.
        write_case(dir.path(), name, &original);
        assert_eq!(replay_cases(&cases_in(dir.path())).await, Ok(1), "{name}");
        let mut copy = original;
        edit(&mut copy);
        write_case(dir.path(), name, &copy);
        let err = replay_cases(&cases_in(dir.path())).await.expect_err(field);
        assert!(err.contains(name) && err.contains(field), "{field}: {err}");
    }
}
