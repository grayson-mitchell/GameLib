//! The Rust replay of `golden/user` (91.1-04 recorded it from the real `LegendaryUser.login`, `getUserInfo`, `isLoggedIn`
//! and `probeLegendarySession` over a scripted runner, D-11): every case, through `gamelib_legendary::auth`.
//!
//! A case names the runner script (`auth --code`, or `status --json`), the content of legendary's `user.json` when it
//! starts and an abort id fired while the run is going. The replay builds a context over a disposable profile with a
//! `ScriptedRunner` (it spawns nothing) and a recording log sink, seeds what a sign-in changes (the stored account, the
//! expiry flag), runs the flow, and compares what the TS recorded: the runner calls (argv, runner, env, abort id, message
//! prefix, log writers, observes, skip-error-handler), the order of runner calls, the log lines, the answer, and what is
//! left in the stores and on disk.
//!
//! The golden's `signIn` field is not compared: `noteSignInSucceeded('legendary')` stays in the TS handler (D-25, 91.1-12).
//! Its `storeCalls` are compared through their effect (`after`), which the seeds make observable: the stored account and
//! the expiry flag start set, so a missing or extra write shows.
//!
//! The exchange code is the placeholder `<EXCHANGE_CODE>` in every golden string; the replay substitutes the constant the
//! oracle used, and the golden's `argv` line is compared against the argv the runner really received.
//!
//! `golden/user/deltas.json` names the one difference (Prohibition 2): an empty code, which the TS rejected, is answered
//! `failed` here after one log line.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_legendary::auth::login::{login, LOGIN_ABORT_ID};
use gamelib_legendary::auth::probe::probe;
use gamelib_legendary::auth::user_info::get_user_info;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::disk::user::is_logged_in;
use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::{
    golden_cases, golden_dir, manifest_of, Chunk, Fragmentation, Pipe, RunnerScriptStep,
    ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "user";
/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 1] = ["legendary-login-empty-code-answers-failed"];
/// The cases `MANIFEST.json` counts (91.1-04's floor).
const CASE_FLOOR: usize = 16;
const TRACER: &str = "user--login--done";
/// The exchange code the oracle used, and the placeholder every golden string carries instead.
const CODE: &str = "oracle-exchange-code-91-1";
const PLACEHOLDER: &str = "<EXCHANGE_CODE>";
/// The OS user name the replay hands the crate; the goldens record it as `<OS_USER>`.
const OS_USER: &str = "oracle-os-user";
/// What a successful `auth --code` leaves in legendary's `user.json` (the oracle's `USER_JSON`).
const ACCOUNT_JSON: &str =
    "{\n  \"account_id\": \"oracle-account-id\",\n  \"displayName\": \"Oracle Player\"\n}\n";

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Level, Prefix, String)>>,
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
            .push((level, prefix, msg.to_string()));
    }
}

/// Wraps the scripted runner: notes each call on the timeline when it is made, and does what legendary's own run does to
/// its files (`auth --code` that signed in leaves the account in `user.json`, as the oracle's hook did).
struct TimelineRunner {
    inner: Arc<ScriptedRunner>,
    timeline: Arc<Mutex<Vec<String>>>,
    user_json: PathBuf,
}

impl LegendaryRunner for TimelineRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        self.timeline
            .lock()
            .unwrap()
            .push(format!("runner {}", args.command_parts.join(" ")));
        let signs_in = args
            .command_parts
            .starts_with(&["auth".into(), "--code".into()]);
        let run = self.inner.run(args, host, sink);
        Box::pin(async move {
            let result = run.await;
            if signs_in
                && result.error.is_none()
                && result.abort.is_none()
                && !result.stderr.contains("ERROR")
            {
                if let Some(dir) = self.user_json.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&self.user_json, ACCOUNT_JSON);
            }
            result
        })
    }

    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }
}

fn launch_ctx(root: &Path, recorder: Arc<Recorder>, shutdown: Shutdown) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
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
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        shutdown,
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

struct Rig {
    home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    /// `None` for a rig over the production runner.
    runner: Option<Arc<ScriptedRunner>>,
    timeline: Arc<Mutex<Vec<String>>>,
    shutdown: Shutdown,
}

/// A rig over `script`. `user_json` is what legendary's `user.json` holds when the case starts. The scripted runner never
/// runs the binary, but the crate resolves it as it does the real one; `alt_bin` is the binary `altLegendaryBin` names
/// (`None` for the scripted rigs: a path that is never run).
fn build_rig(
    script: Option<Vec<RunnerScriptStep>>,
    user_json: Option<&str>,
    alt_bin: Option<&str>,
) -> Rig {
    let home = FakeHome::new("legendary-login-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({
            "version": "v0",
            "defaultSettings": { "altLegendaryBin": alt_bin.unwrap_or("/opt/legendary/legendary") }
        })
        .to_string(),
    )
    .unwrap();
    let recorder = Arc::new(Recorder::default());
    let shutdown = Shutdown::new();
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let timeline = Arc::new(Mutex::new(Vec::new()));
    let mut ctx = LegendaryCtx::new(
        launch_ctx(&root, recorder.clone(), shutdown.clone()),
        paths.clone(),
        Platform::Mac,
        false,
    );
    let runner = script.map(|script| {
        let scripted = ScriptedRunner::new(
            script,
            vec![(
                paths.config_dir.to_string_lossy().into_owned(),
                "<CONFIG>".to_string(),
            )],
        );
        ctx = ctx.clone().with_runner(Arc::new(TimelineRunner {
            inner: scripted.clone(),
            timeline: timeline.clone(),
            user_json: paths.user_json.clone(),
        }));
        scripted
    });
    // What a sign-in changes: the stored account and the expiry flag start set.
    for (row_key, dir, key, value) in [
        ("store/config", "store", "userInfo", seeded_account()),
        (
            "legendary_store/config",
            "legendary_store",
            "expired",
            Json::Bool(true),
        ),
    ] {
        config_store(&ctx, row_key, dir).set(key, value).unwrap();
    }
    if let Some(text) = user_json {
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, text).unwrap();
    }
    Rig {
        home,
        root,
        ctx,
        recorder,
        runner,
        timeline,
        shutdown,
    }
}

fn seeded_account() -> Json {
    Json::from(json!({
        "account_id": "oracle-account-id",
        "displayName": "Oracle Player",
        "user": "oracle-seeded-user"
    }))
}

fn config_store(ctx: &LegendaryCtx, row_key: &str, dir: &str) -> Arc<gamelib_store::host::Store> {
    let engine = &ctx.launch.engine;
    engine
        .host
        .open_row(
            row_for_key(row_key).expect("a row of the store table"),
            engine.paths.user_data.join(dir).join("config.json"),
        )
        .unwrap()
}

fn host() -> RunnerHost {
    serde_json::from_value(json!({ "env": {}, "path": "" })).unwrap()
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan
// ---------------------------------------------------------------------------------------------------------

fn step_of(step: &Value, hold: bool) -> RunnerScriptStep {
    let subcommand = step["argv"][0].as_str().expect("a step's subcommand");
    let base = match &step["transcript"] {
        Value::String(name) => RunnerScriptStep::for_subcommand(subcommand, name),
        Value::Object(inline) => {
            let chunks = inline["chunks"]
                .as_array()
                .map(|chunks| {
                    chunks
                        .iter()
                        .map(|c| Chunk {
                            pipe: match c["pipe"].as_str() {
                                Some("stdout") => Pipe::Stdout,
                                _ => Pipe::Stderr,
                            },
                            text: c["text"].as_str().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            RunnerScriptStep::for_subcommand(subcommand, "inline").with_inline(Transcript {
                case_id: inline["caseId"].as_str().unwrap_or("inline").to_string(),
                chunks,
                meta: json!({ "source": inline["source"], "exit": inline["exit"] }),
            })
        }
        other => panic!("a transcript of {other}"),
    };
    let base = base.fragmented(Fragmentation::Recorded);
    if hold {
        base.held_after_first_piece()
    } else {
        base
    }
}

/// The runner script of a case. A run to be aborted is held after its first piece, so the abort lands mid-run.
fn runner_script(input: &Value) -> Vec<RunnerScriptStep> {
    let aborted = !input["abortId"].is_null();
    input["runnerScript"]
        .as_array()
        .expect("runnerScript")
        .iter()
        .map(|step| step_of(step, aborted))
        .collect()
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// `value` with every string run through `map`.
fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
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

/// A golden with its exchange-code placeholder replaced by the code the replay really passes.
fn with_code(value: &Value) -> Value {
    map_strings(value, &|text| text.replace(PLACEHOLDER, CODE))
}

/// Rust's answer in the golden's words: the OS user is a placeholder, and a `null` member (the TS `undefined`) is absent.
fn golden_words(answer: &Value) -> Value {
    match answer {
        Value::Object(members) => Value::Object(
            members
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), golden_words(v)))
                .collect(),
        ),
        Value::String(text) if text == OS_USER => Value::String("<OS_USER>".to_string()),
        other => other.clone(),
    }
}

/// The text of a Rust log line in the golden's words: the config directory is `<CONFIG>`, and the engine's own parse
/// message (which JavaScript words differently) is the placeholder the oracle recorded.
fn golden_log_text(text: &str, config_dir: &str) -> String {
    let text =
        common::slash_after_placeholders(&text.replace(config_dir, "<CONFIG>"), &["<CONFIG>"]);
    match text.find(". Error: SyntaxError: ") {
        Some(at) if text.starts_with("User info file corrupted") => {
            format!("{}. Error: SyntaxError: <JSON parse error>", &text[..at])
        }
        _ => text,
    }
}

async fn run_flow(
    rig: &Rig,
    flow: &str,
    code: &str,
    abort_id: Option<&str>,
) -> Result<Value, String> {
    let host = host();
    let run = async {
        match flow {
            "login" => serde_json::to_value(login(&rig.ctx, &host, code, OS_USER).await)
                .map_err(|e| e.to_string()),
            "user-info" => {
                Ok(get_user_info(&rig.ctx, OS_USER).map_or(Value::Null, |i| i.to_value()))
            }
            "is-logged-in" => Ok(Value::Bool(is_logged_in(&rig.ctx.paths))),
            "probe" => {
                serde_json::to_value(probe(&rig.ctx, &host).await).map_err(|e| e.to_string())
            }
            other => Err(format!("a flow this replay does not know: {other}")),
        }
    };
    let Some(abort_id) = abort_id else {
        return run.await;
    };
    let runner = rig.runner.clone().expect("a scripted runner");
    let driver = async {
        let started = Instant::now();
        while runner.held_runs() == 0 {
            if started.elapsed() > Duration::from_secs(30) {
                return Err("the run never started".to_string());
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        runner.abort(abort_id);
        Ok(())
    };
    let (answer, driven) = tokio::join!(run, driver);
    driven?;
    answer
}

/// One golden case against the Rust flow.
async fn replay_case(id: &str, golden: &Value) -> Result<(), String> {
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 13] = [
        "case",
        "flow",
        "platform",
        "input",
        "answer",
        "threw",
        "timeline",
        "runnerCalls",
        "logs",
        "storeCalls",
        "signIn",
        "after",
        "argv",
    ];
    for key in golden
        .as_object()
        .ok_or("the case is not an object")?
        .keys()
    {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }
    let input = &golden["input"];
    let flow = golden["flow"].as_str().ok_or("flow")?;
    let code = match input["exchangeCode"].as_str() {
        Some(PLACEHOLDER) => CODE,
        Some(other) => other,
        None => "",
    };
    let abort_id = input["abortId"].as_str();
    let rig = build_rig(Some(runner_script(input)), input["userJson"].as_str(), None);
    let answer = run_flow(&rig, flow, code, abort_id).await?;
    let config_dir = rig.ctx.paths.config_dir.to_string_lossy().into_owned();

    // The one difference: the TS rejected an empty code, Rust answers `failed` after one log line.
    let empty_code = flow == "login" && code.is_empty();
    check(golden["threw"].is_null() != empty_code, || {
        format!("the golden threw {} for the code {code:?}", golden["threw"])
    })?;

    // The answer.
    let want_answer = if empty_code {
        json!({ "status": "failed" })
    } else {
        golden.get("answer").cloned().unwrap_or(Value::Null)
    };
    let got_answer = golden_words(&answer);
    check(got_answer == want_answer, || {
        format!("the answer is {got_answer}, golden {want_answer}")
    })?;

    // Every call the runner saw, in the shape the TS recorded, and the code only in the argv.
    let runner = rig.runner.as_ref().expect("a scripted runner");
    check(runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", runner.misses())
    })?;
    let got_calls = Value::Array(runner.calls());
    let want_calls = with_code(&golden["runnerCalls"]);
    check(got_calls == want_calls, || {
        format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
    })?;
    if let Some(argv) = golden["argv"].as_str() {
        let got_argv = got_calls[0]["commandParts"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        check(got_argv == argv, || {
            format!("the runner received {got_argv:?}, golden {argv:?}")
        })?;
    }
    let got_order: Vec<String> = rig.timeline.lock().unwrap().clone();
    let want_order: Vec<String> = golden["timeline"]
        .as_array()
        .ok_or("timeline")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|entry| entry.starts_with("runner "))
        .map(|entry| entry.replace(PLACEHOLDER, CODE))
        .collect();
    check(got_order == want_order, || {
        format!("call order differs.\nRust:   {got_order:?}\ngolden: {want_order:?}")
    })?;

    // The log lines, in order.
    let want_logs: Vec<(String, String, String)> = if empty_code {
        vec![(
            "error".into(),
            "Legendary".into(),
            "Failed to login with Legendary: empty authorization code".into(),
        )]
    } else {
        golden["logs"]
            .as_array()
            .ok_or("logs")?
            .iter()
            .map(|log| {
                (
                    log["level"].as_str().unwrap_or("").to_string(),
                    log["prefix"].as_str().unwrap_or("").to_string(),
                    log["text"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    };
    let got_logs: Vec<(String, String, String)> = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(level, prefix, text)| {
            (
                level_name(*level).to_string(),
                prefix.as_str().to_string(),
                golden_log_text(text, &config_dir),
            )
        })
        .collect();
    check(got_logs == want_logs, || {
        format!("log lines differ.\nRust:   {got_logs:?}\ngolden: {want_logs:?}")
    })?;
    // T-91.1-19: the exchange code is in no log line.
    if !code.is_empty() {
        check(
            got_logs.iter().all(|(_, _, text)| !text.contains(code)),
            || "a log line carries the exchange code".to_string(),
        )?;
    }

    // What is left in the stores and on disk.
    let after = &golden["after"];
    let user_info = config_store(&rig.ctx, "store/config", "store")
        .get("userInfo")
        .map_or(Value::Null, |v| golden_words(&v.to_value()));
    let expired = config_store(&rig.ctx, "legendary_store/config", "legendary_store")
        .get("expired")
        .is_some();
    let user_json = rig.ctx.paths.user_json.exists();
    check(
        user_info == after["userInfo"]
            && expired == after["expiredPresent"]
            && user_json == after["userJsonPresent"],
        || {
            format!(
                "after the run: userInfo {user_info}, expired {expired}, user.json {user_json}; golden {after}"
            )
        },
    )?;

    check(runner.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", runner.unconsumed())
    })?;
    // Nothing is left holding the exit.
    check(
        rig.shutdown.drain(Duration::from_millis(100)).is_empty(),
        || "a registrant is still held after the flow".to_string(),
    )?;
    let _ = (&rig.home, &rig.root);
    Ok(())
}

/// Every case of the slice (`deltas.json` is the list of differences, not a case).
fn cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(id, _)| id != "deltas")
        .collect()
}

/// The cases of the login, user-info and is-logged-in flows.
fn user_cases() -> Vec<(String, Value)> {
    cases()
        .into_iter()
        .filter(|(_, golden)| golden["flow"] != "probe")
        .collect()
}

/// The cases of the sign-in probe.
fn probe_cases() -> Vec<(String, Value)> {
    cases()
        .into_iter()
        .filter(|(_, golden)| golden["flow"] == "probe")
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_replays_the_login_done_golden_end_to_end() {
    let (id, golden) = cases()
        .into_iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case");
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_login_and_user_info_golden_replays() {
    let mut failures = Vec::new();
    let all = user_cases();
    for (id, golden) in &all {
        if let Err(error) = replay_case(id, golden).await {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // 5 login, 3 user-info and 2 is-logged-in cases.
    assert_eq!(all.len(), 10, "the login, user-info and is-logged-in cases");
}

/// Every `probe--*` case: the same output, classified as `classifyLegendaryStatus` did.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_probe_golden_replays() {
    let mut failures = Vec::new();
    let all = probe_cases();
    for (id, golden) in &all {
        if let Err(error) = replay_case(id, golden).await {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // signed-in, expired-token, signed-out, runner-error, abort and unparseable-output.
    assert_eq!(all.len(), 6, "the probe cases");
    // The verdicts the cases pin are all three outcomes.
    let mut verdicts: Vec<&str> = all
        .iter()
        .filter_map(|(_, g)| g["answer"].as_str())
        .collect();
    verdicts.sort_unstable();
    verdicts.dedup();
    assert_eq!(verdicts, ["expired", "healthy", "unknown"]);
}

/// The vacuous-pass guard: the manifest counts the files on disk and the floor is the one 91.1-04 recorded.
#[test]
fn the_manifest_counts_the_case_files_and_the_floor_holds() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, cases().len(), "MANIFEST count");
    assert_eq!(floor, CASE_FLOOR, "MANIFEST floor");
    assert!(count >= CASE_FLOOR);
}

/// A named edit of a golden case.
type Edit<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// Each comparison can fail: the tracer, edited, is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_case_fails_each_comparison() {
    let (id, golden) = cases().into_iter().find(|(id, _)| id == TRACER).unwrap();
    let edits: [Edit; 8] = [
        ("runner abort id", &|g| {
            g["runnerCalls"][0]["abortId"] = json!("other")
        }),
        ("runner message prefix", &|g| {
            g["runnerCalls"][0]["logMessagePrefix"] = json!("Other")
        }),
        ("runner argv", &|g| {
            g["runnerCalls"][0]["commandParts"][1] = json!("--delete")
        }),
        ("argv line", &|g| g["argv"] = json!("auth --code other")),
        ("call order", &|g| {
            g["timeline"]
                .as_array_mut()
                .unwrap()
                .insert(0, json!("runner status"))
        }),
        ("answer", &|g| g["answer"]["status"] = json!("failed")),
        ("stored account", &|g| {
            g["after"]["userInfo"]["displayName"] = json!("Someone Else")
        }),
        ("expiry flag", &|g| {
            g["after"]["expiredPresent"] = json!(true)
        }),
    ];
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        assert!(
            replay_case(&id, &edited).await.is_err(),
            "an edited {what} still replayed"
        );
    }
    // A log line the TS never wrote is refused.
    let mut logged = golden.clone();
    logged["logs"] = json!([{ "level": "error", "prefix": "Legendary", "text": "extra" }]);
    assert!(
        replay_case(&id, &logged).await.is_err(),
        "an extra log line passed"
    );
}

#[test]
fn deltas_json_names_exactly_the_difference_this_replay_knows() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, DELTAS);
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key} has no reason"
        );
    }
    // The one case the delta covers is the one the TS rejected.
    let rejected: Vec<String> = cases()
        .into_iter()
        .filter(|(_, golden)| !golden["threw"].is_null())
        .map(|(id, _)| id)
        .collect();
    assert_eq!(rejected, ["user--login--empty-code"]);
}

// ---------------------------------------------------------------------------------------------------------
// The exchange code stays in the argv (D-11, T-91.1-19)
// ---------------------------------------------------------------------------------------------------------

/// A scripted login of `code` over `stderr`/`exit`, answering what the run left behind: the log lines, the answer, and the
/// recorded runner calls with their argv removed.
async fn scripted_login(
    code: &str,
    transcript: Transcript,
    abort: bool,
) -> (Vec<String>, Value, Vec<Value>, Value) {
    let mut step = RunnerScriptStep::for_subcommand("auth", "inline")
        .with_inline(transcript)
        .fragmented(Fragmentation::Recorded);
    if abort {
        step = step.held_after_first_piece();
    }
    let rig = build_rig(Some(vec![step]), None, None);
    let answer = run_flow(&rig, "login", code, abort.then_some(LOGIN_ABORT_ID))
        .await
        .unwrap();
    let logs = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, text)| text.clone())
        .collect();
    let calls = rig.runner.as_ref().unwrap().calls();
    let argv = calls[0]["commandParts"].clone();
    let without_argv = calls
        .into_iter()
        .map(|mut call| {
            call.as_object_mut().unwrap().remove("commandParts");
            call
        })
        .collect();
    (logs, answer, without_argv, argv)
}

fn inline(case_id: &str, exit_code: i64, chunks: &[(Pipe, &str)]) -> Transcript {
    Transcript {
        case_id: case_id.to_string(),
        chunks: chunks
            .iter()
            .map(|(pipe, text)| Chunk {
                pipe: *pipe,
                text: (*text).to_string(),
            })
            .collect(),
        meta: json!({ "source": "synthetic", "exit": { "code": exit_code, "signal": null } }),
    }
}

/// The code appears nowhere but the argv the runner received: not in a log line, not in the answer, not in any other
/// field of a runner call, whichever way the run ends, and even when legendary's own failure text echoes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_exchange_code_appears_only_in_the_runner_argv() {
    let code = "never-logged-exchange-code-91-1-10";
    let echoing = format!("[cli] ERROR: Logging in failed: {code} was not accepted\n");
    let scenarios = [
        (
            "done",
            inline(
                "done",
                0,
                &[(Pipe::Stderr, "[cli] INFO: Successfully logged in\n")],
            ),
            false,
        ),
        (
            "error in stderr, echoing the code",
            inline("echo", 0, &[(Pipe::Stderr, &echoing)]),
            false,
        ),
        (
            "runner error",
            inline("err", 1, &[(Pipe::Stderr, "[cli] ERROR: stopped\n")]),
            false,
        ),
        (
            "abort",
            inline("abort", 0, &[(Pipe::Stderr, "[Core] INFO: waiting\n")]),
            true,
        ),
    ];
    for (what, transcript, abort) in scenarios {
        let (logs, answer, calls, argv) = scripted_login(code, transcript, abort).await;
        assert_eq!(argv, json!(["auth", "--code", code]), "{what}: the argv");
        let seen = json!({ "logs": logs, "answer": answer, "calls": calls }).to_string();
        assert!(!seen.contains(code), "{what}: the code leaked into {seen}");
    }
}

/// A failure text that echoes the code is logged with the code replaced, not dropped: the line stays useful.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_text_that_echoes_the_code_is_logged_with_it_replaced() {
    let code = "echoed-exchange-code-91-1-10";
    let echoing = format!("[cli] ERROR: Logging in failed: {code} was not accepted\n");
    let (logs, _, _, _) =
        scripted_login(code, inline("echo", 0, &[(Pipe::Stderr, &echoing)]), false).await;
    assert_eq!(
        logs,
        ["Failed to login with Legendary: [cli] ERROR: Logging in failed: <code> was not accepted"]
    );
}

/// The refusal never echoes its input and never calls the runner.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_code_is_refused_before_any_runner_call() {
    let rig = build_rig(Some(Vec::new()), None, None);
    let answer = run_flow(&rig, "login", "", None).await.unwrap();
    assert_eq!(answer, json!({ "status": "failed", "data": null }));
    assert!(rig.runner.as_ref().unwrap().calls().is_empty());
    assert!(rig.runner.as_ref().unwrap().misses().is_empty());
}

/// Through the production runner seam (a real child, `gamelib-legendary-stub`), the runner's own `Running command` line
/// shows the value of `--code` as `<redacted>`, and the stub did receive the code as its one argv element.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_production_runners_command_line_redacts_the_code() {
    let code = "production-exchange-code-91-1-10";
    let rig = build_rig(None, None, Some(common::STUB));
    let tmp = tempfile::tempdir().unwrap();
    let record = tmp.path().join("record.json");
    let mut env: serde_json::Map<String, Value> = rig
        .home
        .env()
        .into_iter()
        .map(|(k, v)| (k.to_string(), json!(v.to_string_lossy())))
        .collect();
    for key in ["PATH", "SystemRoot"] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_string(), json!(value));
        }
    }
    env.insert(
        "GAMELIB_LEGENDARY_STUB_CASE".into(),
        json!(common::transcript("auth-delete").to_string_lossy()),
    );
    env.insert(
        "GAMELIB_LEGENDARY_STUB_RECORD".into(),
        json!(record.to_string_lossy()),
    );
    let host: RunnerHost = serde_json::from_value(json!({ "env": env, "path": "" })).unwrap();

    let outcome = login(&rig.ctx, &host, code, OS_USER).await;
    assert_eq!(
        serde_json::to_value(&outcome).unwrap(),
        json!({ "status": "done", "data": null }),
        "no user.json was written, so there is no account to answer"
    );
    let recorded: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(recorded["argv"], json!(["auth", "--code", code]));

    let logs: Vec<String> = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, text)| text.clone())
        .collect();
    let command_line = logs
        .iter()
        .find(|line| line.starts_with("Logging in:"))
        .unwrap_or_else(|| panic!("no Running command line in {logs:?}"));
    assert!(command_line.contains("--code <redacted>"), "{command_line}");
    assert!(
        logs.iter().all(|line| !line.contains(code)),
        "the code leaked into {logs:?}"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The expiry flag (twins of expiryProbe.test.ts)
// ---------------------------------------------------------------------------------------------------------

fn expired_set(rig: &Rig) -> bool {
    config_store(&rig.ctx, "legendary_store/config", "legendary_store")
        .get("expired")
        .is_some()
}

/// `login success deletes expired`, `a failed login leaves the flag and the outcome alone`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_login_success_clears_expired_and_a_failure_leaves_it() {
    let done = inline(
        "done",
        0,
        &[(Pipe::Stderr, "[cli] INFO: Successfully logged in\n")],
    );
    let step = |t: Transcript| {
        RunnerScriptStep::for_subcommand("auth", "inline")
            .with_inline(t)
            .fragmented(Fragmentation::Recorded)
    };
    let rig = build_rig(Some(vec![step(done)]), None, None);
    assert!(expired_set(&rig), "the rig starts expired");
    run_flow(&rig, "login", CODE, None).await.unwrap();
    assert!(!expired_set(&rig), "a completed sign-in clears the flag");

    for failing in [
        inline("err", 1, &[(Pipe::Stderr, "[cli] ERROR: stopped\n")]),
        inline(
            "marker",
            0,
            &[(Pipe::Stderr, "[cli] ERROR: Logging in failed\n")],
        ),
    ] {
        let rig = build_rig(Some(vec![step(failing)]), None, None);
        let answer = run_flow(&rig, "login", CODE, None).await.unwrap();
        assert_eq!(answer["status"], "failed");
        assert!(expired_set(&rig), "a failed sign-in leaves the flag");
        // And the stored account is untouched too: a failed login writes no store.
        let info = config_store(&rig.ctx, "store/config", "store").get("userInfo");
        assert_eq!(info, Some(seeded_account()));
    }
}

/// `legendary/user.ts never writes set("expired", true)`: nothing under `src/auth` that signs in, reads the account or
/// probes the session ever sets the flag (only the TS handler's `applySignInVerdict` does).
#[test]
fn the_sign_in_modules_never_set_the_expiry_flag() {
    for (name, source) in [
        ("login.rs", include_str!("../src/auth/login.rs")),
        ("user_info.rs", include_str!("../src/auth/user_info.rs")),
    ] {
        assert!(
            !source.contains("Json::Bool(true)"),
            "{name} writes a true flag"
        );
        assert!(
            !source.contains("\"expired\", Json"),
            "{name} writes the expiry flag"
        );
    }
}
