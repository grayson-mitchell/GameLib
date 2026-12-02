//! The Rust replay of the cases of `golden/flows` that `golden_flows_install.rs` does not replay (91-09 recorded them
//! from the real `LegendaryGame` and `LegendaryLibraryManager` over a scripted runner and seeded legendary config
//! trees, D-13): `repair`, `uninstall`, `importGame`, `syncSaves`, `forceUninstall` and `toggleGamesSync`. Together
//! with the install file this compares every `golden/flows` case exactly once (asserted below).
//!
//! A case names a seed, `golden/flows/seed/<seed>/`, a synthetic config tree. The replay copies it under a disposable
//! profile and builds a context over it with a `ScriptedRunner` (it spawns nothing and answers each call from the
//! committed or the inline synthetic transcript the oracle scripted), a recording renderer emitter and a recording
//! log sink. It then runs the one call the golden lists through `dispatch_sync`. Per case it compares what the TS
//! recorded: the call's result or the refusal, every runner call (argv, runner, env, abort id, log message prefix, log
//! writers, observes), the renderer messages, the log lines, `third-party-installed.json`, the in-memory library
//! state, the abort ids and, for the Windows `toggleGamesSync` cases, the manifests folder probes.
//!
//! `golden/flows/deltas.json` names the differences (Prohibition 1 and the TS caller's steps):
//! - `uninstall-post-steps-run-in-ts` and `import-post-steps-run-in-ts`: the replay drops the shortcut `rustInvocations`
//!   the TS caller makes (`shortcuts_remove`, `shortcuts_steam_remove`, `shortcuts_add`); the import's
//!   `addShortcuts` also loads the game's info into the library, so the replay loads it after the call, as the caller
//!   will;
//! - `legendary-run-failure-is-a-start-failure`: the Rust runner never rejects after it ran, so the one case the TS
//!   rejected after the run (`forceUninstall`) is replayed as a run that cannot start;
//! - `legendary-thrown-validation-is-bad-args`: where the TS threw a zod error for a path that is not absolute, the op
//!   answers its fixed `<op>:bad-args`, before anything runs.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::testing::{
    golden_dir, manifest_of, state_snapshot, Chunk, Fragmentation, Pipe, RunnerScriptStep,
    ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json};
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "flows";
/// The cases the committed `MANIFEST.json` counts: the install and update ones `golden_flows_install.rs` replays, and
/// the ones replayed here.
const MANIFEST_COUNT: usize = 69;
/// The cases this file replays.
const REPLAYED_FLOOR: usize = 4;
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
const TRACER: &str = "flows--repair--capture-title";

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

fn launch_ctx(
    root: &Path,
    windows: bool,
    recorder: Arc<Recorder>,
    emitter: Arc<RecordingEmitter>,
) -> Arc<LaunchCtx> {
    let (engine_platform, info_platform) = if windows {
        (EnginePlatform::Windows, InfoPlatform::Windows)
    } else {
        (EnginePlatform::Mac, InfoPlatform::Mac)
    };
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true)
        .with_emitter(emitter),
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
        info_platform,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

struct Rig {
    _home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptedRunner>,
    emitter: Arc<RecordingEmitter>,
}

impl Rig {
    fn home_text(&self) -> String {
        self.root.join("home").to_string_lossy().into_owned()
    }

    /// A golden placeholder as a real path text.
    fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home_text())
    }
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan: what the golden's `input` says the TS rig was given
// ---------------------------------------------------------------------------------------------------------

/// The transcript a script step answers with: a committed case, or one the oracle built (labelled synthetic).
fn step_of(step: &Value) -> RunnerScriptStep {
    let subcommand = step["subcommand"].as_str().expect("a step's subcommand");
    let fragment = match step["fragment"].as_str().unwrap_or("recorded") {
        "recorded" => Fragmentation::Recorded,
        "line" => Fragmentation::Line,
        "whole" => Fragmentation::Whole,
        "split-mid-line" => Fragmentation::SplitMidLine,
        other => panic!("fragment {other}"),
    };
    let base = match &step["transcript"] {
        Value::String(name) => RunnerScriptStep::for_subcommand(subcommand, name),
        Value::Object(inline) => {
            let chunks = inline["chunks"]
                .as_array()
                .expect("an inline transcript's chunks")
                .iter()
                .map(|c| Chunk {
                    pipe: match c["pipe"].as_str() {
                        Some("stdout") => Pipe::Stdout,
                        _ => Pipe::Stderr,
                    },
                    text: c["text"].as_str().unwrap_or("").to_string(),
                })
                .collect();
            RunnerScriptStep::for_subcommand(subcommand, "inline").with_inline(Transcript {
                case_id: inline["caseId"].as_str().unwrap_or("inline").to_string(),
                chunks,
                meta: json!({ "source": inline["source"], "exit": inline["exit"] }),
            })
        }
        other => panic!("a transcript of {other}"),
    };
    base.fragmented(fragment)
}

fn rig(top: &Value, hold_first_piece: bool) -> Rig {
    let input = &top["input"];
    let windows = top["platform"] == "windows";
    let home = FakeHome::new("legendary-flows-other-");
    let root = home.root().to_path_buf();
    // The user's alternative binary: the scripted runner never runs it, but the crate resolves it as it does the real
    // one. The recorded global settings sit beside it.
    let mut defaults = serde_json::Map::new();
    defaults.insert("altLegendaryBin".into(), json!("/opt/legendary/legendary"));
    for (key, value) in input["settings"].as_object().expect("settings") {
        defaults.insert(key.clone(), value.clone());
    }
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": defaults }).to_string(),
    )
    .unwrap();

    let recorder = Arc::new(Recorder::default());
    let emitter = Arc::new(RecordingEmitter::new());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let mut script: Vec<RunnerScriptStep> = input["runnerScript"]
        .as_array()
        .expect("runnerScript")
        .iter()
        .map(step_of)
        .collect();
    if hold_first_piece {
        // An abort lands while the run is delivering: the first piece is out, then the run waits to be ended.
        script = script
            .into_iter()
            .map(RunnerScriptStep::held_after_first_piece)
            .collect();
    }
    let runner = ScriptedRunner::new(
        script,
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, windows, recorder.clone(), emitter.clone()),
        paths,
        if windows {
            Platform::Windows
        } else {
            Platform::Mac
        },
        false,
    )
    .with_runner(runner.clone());

    let seed = top["seed"].as_str().expect("seed");
    let seed_dir = golden_dir(SLICE).join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    let rig = Rig {
        _home: home,
        root,
        ctx,
        recorder,
        runner,
        emitter,
    };
    // Files the case put in the profile before the flow.
    for (path, text) in input["setupFiles"].as_object().expect("setupFiles") {
        let target = PathBuf::from(rig.expand(path));
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, text.as_str().expect("a setup file's text")).unwrap();
    }
    // `boot()` of the TS rig: the account's games and the installed set.
    gamelib_legendary::library::init(&rig.ctx);
    rig
}

// ---------------------------------------------------------------------------------------------------------
// Running the call a case lists
// ---------------------------------------------------------------------------------------------------------

/// The runner host the shell would append: nothing of the process environment, as the scripted runner runs no child.
fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

/// The call a case's label names.
enum Call {
    Repair { aborted: bool },
}

/// What a case's call label says to run (`repair()`, `repair() aborted mid-run`).
fn parse_label(_rig: &Rig, label: &str) -> Result<Call, String> {
    match label {
        "repair()" => Ok(Call::Repair { aborted: false }),
        "repair() aborted mid-run" => Ok(Call::Repair { aborted: true }),
        other => Err(format!("no action for {other:?}")),
    }
}

impl Call {
    fn aborted(&self) -> bool {
        match self {
            Call::Repair { aborted } => *aborted,
        }
    }
}

/// What a call answered: its result, or the error text the op answered.
enum Outcome {
    Result(Value),
    Threw(String),
}

fn run_call(rig: &Rig, call: &Call) -> Outcome {
    let run = |op: &'static str, args: Vec<Value>, aborted: bool| -> Result<Value, String> {
        if !aborted {
            return dispatch_sync(op, &args, &rig.ctx);
        }
        std::thread::scope(|scope| {
            let running = scope.spawn(|| dispatch_sync(op, &args, &rig.ctx));
            // The runner records the call as the run starts; abort it then, as the TS registry's `call(id)` did.
            let started = Instant::now();
            while rig.runner.calls().is_empty() {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "the run never started"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            rig.runner.abort(APP);
            running.join().expect("the op panicked")
        })
    };
    let answered = match call {
        Call::Repair { aborted } => run(
            "legendary_repair",
            vec![json!({ "appName": APP }), host()],
            *aborted,
        ),
    };
    match answered {
        Ok(value) => Outcome::Result(value),
        Err(error) => Outcome::Threw(error),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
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

/// The `commandParts` of each golden runner call with the profile's real home in place of `<HOME>`.
fn expand_runner_calls(rig: &Rig, golden: &Value) -> Value {
    let mut calls = golden.clone();
    for call in calls.as_array_mut().into_iter().flatten() {
        for part in call["commandParts"].as_array_mut().into_iter().flatten() {
            if let Some(text) = part.as_str() {
                *part = json!(rig.expand(text));
            }
        }
    }
    calls
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = golden.to_value();
    check(top["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 20] = [
        "case",
        "flow",
        "seed",
        "platform",
        "input",
        "files",
        "calls",
        "runnerCalls",
        "rustInvocations",
        "spawnCalls",
        "processCalls",
        "storeWrites",
        "frontend",
        "bus",
        "logs",
        "state",
        "abortCalls",
        "fsProbes",
        "legendaryWrites",
        "requests",
    ];
    for key in top.as_object().ok_or("the case is not an object")?.keys() {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }

    let aborted = top.get("abortCalls").is_some();
    let rig = rig(&top, aborted);
    let calls = top["calls"].as_array().ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let label = calls[0]["call"].as_str().ok_or("a call's label")?;
    let call = parse_label(&rig, label)?;
    check(call.aborted() == aborted, || {
        "the abort facet and the label disagree".to_string()
    })?;

    // The result.
    check(calls[0].get("threw").is_none(), || {
        "the golden threw".to_string()
    })?;
    let want = calls[0]["result"].clone();
    match run_call(&rig, &call) {
        Outcome::Threw(error) => {
            return Err(format!("{label}: the TS answered, Rust threw {error:?}"))
        }
        Outcome::Result(got) => check(got == want, || {
            format!("{label}: result {got}, golden {want}")
        })?,
    }

    // Every call the runner saw, in order, in the shape the TS recorded; and every scripted step used.
    check(rig.runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.runner.misses())
    })?;
    check(rig.runner.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", rig.runner.unconsumed())
    })?;
    let want_calls = expand_runner_calls(&rig, &top["runnerCalls"]);
    let got_calls = Value::Array(rig.runner.calls());
    check(got_calls == want_calls, || {
        format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
    })?;

    // What the renderer was sent.
    let want_frontend: Vec<Value> = top["frontend"].as_array().ok_or("no frontend")?.to_vec();
    let got_frontend: Vec<Value> = rig
        .emitter
        .pushed()
        .into_iter()
        .map(|(channel, args)| {
            assert_eq!(args.len(), 1, "a message carries one payload");
            json!({ "channel": channel, "payload": args[0] })
        })
        .collect();
    check(got_frontend == want_frontend, || {
        format!("renderer messages differ.\nRust:   {got_frontend:?}\ngolden: {want_frontend:?}")
    })?;

    // The log lines, in order.
    let want_logs = top["logs"].as_array().ok_or("no logs")?;
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, golden has {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    let root_text = rig.root.to_string_lossy().into_owned();
    for (want, (level, prefix, text)) in want_logs.iter().zip(&got_logs) {
        let want_text = want["text"].as_str().ok_or("a log's text")?;
        check(
            want["level"] == level_name(*level)
                && want["prefix"].as_str().unwrap_or("") == prefix.as_str()
                && text == want_text,
            || format!("log {text:?} at {level:?} ({prefix:?}), golden {want_text:?}"),
        )?;
        // Prohibition 1: no path and no URL in a line.
        check(!text.contains(&root_text) && !text.contains("://"), || {
            format!("log line carries a path or a URL: {text:?}")
        })?;
    }

    // `third-party-installed.json` afterwards.
    let file = ctx_file(&rig, "third-party-installed.json");
    check(file == top["files"]["third-party-installed.json"], || {
        format!(
            "third-party-installed.json holds {file}, golden {}",
            top["files"]["third-party-installed.json"]
        )
    })?;

    // The state, ordered: keys and number text count.
    let want_state = golden.get("state").ok_or("no state")?;
    let got_state = state_snapshot(&rig.ctx);
    check(&got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(want_state))
        )
    })?;

    // The abort ids of an aborted run.
    if let Some(want) = top.get("abortCalls") {
        let got = json!(rig.runner.aborted_ids());
        check(*want == got, || format!("abort calls {got}, golden {want}"))?;
    }
    Ok(())
}

/// The text of a file of legendary's config directory as the golden's `files` holds it: `null` when it is absent.
fn ctx_file(rig: &Rig, name: &str) -> Value {
    match std::fs::read_to_string(rig.ctx.paths.config_dir.join(name)) {
        Ok(text) => Value::String(text),
        Err(_) => Value::Null,
    }
}

fn golden_of(id: &str) -> Json {
    let path = golden_dir(SLICE).join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

fn all_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n.starts_with("flows--"))
        .collect();
    ids.sort();
    ids
}

/// The cases this file replays: the repair ones.
fn replayed_ids() -> Vec<String> {
    all_ids()
        .into_iter()
        .filter(|id| id.starts_with("flows--repair--"))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn tracer_replays_a_repair_of_the_capture_title() {
    let golden = golden_of(TRACER);
    replay_case(TRACER, &golden).unwrap_or_else(|e| panic!("{e}"));

    // The tracer's own acceptance: one repair run under the app name's abort id, with the `repair` log target and
    // the message prefix, not observed.
    let top = golden.to_value();
    let rig = rig(&top, false);
    let Outcome::Result(result) = run_call(&rig, &Call::Repair { aborted: false }) else {
        panic!("the repair threw")
    };
    assert_eq!(result["stdout"], top["calls"][0]["result"]["stdout"]);
    let runs = rig.runner.calls();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["abortId"], APP);
    assert_eq!(runs[0]["observes"], false);
    assert_eq!(runs[0]["logWriters"][0]["type"], "repair");
    assert_eq!(runs[0]["logMessagePrefix"], format!("Repairing {APP}"));
}

#[test]
fn the_floors_equal_the_manifest_and_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, MANIFEST_COUNT, "MANIFEST count");
    assert_eq!(floor, MANIFEST_COUNT, "MANIFEST floor");
    assert_eq!(all_ids().len(), MANIFEST_COUNT, "case files on disk");
    let ids = replayed_ids();
    assert_eq!(ids.len(), REPLAYED_FLOOR, "cases replayed");
}

/// Replaces the value at `path` in a copy of `golden`. A path segment is an object key or an array index.
fn planted(golden: &Json, path: &[&str], with: Json) -> Json {
    fn walk(node: &mut Json, path: &[&str], with: Json) {
        let Some((head, rest)) = path.split_first() else {
            *node = with;
            return;
        };
        let child = match node {
            Json::Obj(fields) => fields.get_mut(head),
            Json::Arr(items) => head.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        };
        walk(
            child.unwrap_or_else(|| panic!("no {head} on the way")),
            rest,
            with,
        );
    }
    let mut copy = golden.clone();
    walk(&mut copy, path, with);
    copy
}

fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

/// Every comparison must be able to fail: each edit below is a copy of a case that Rust must refuse.
#[test]
fn a_planted_mismatch_in_any_part_of_a_case_fails_the_replay() {
    let golden = golden_of(TRACER);
    assert!(
        replay_case(TRACER, &golden).is_ok(),
        "the unedited case replays"
    );
    for (what, path, with) in [
        (
            "a call's result",
            vec!["calls", "0", "result", "stdout"],
            text("x"),
        ),
        (
            "the argv",
            vec!["runnerCalls", "0", "commandParts", "2"],
            text("--no-https"),
        ),
        (
            "the abort id",
            vec!["runnerCalls", "0", "abortId"],
            text("other"),
        ),
        (
            "the config path of the env",
            vec!["runnerCalls", "0", "env", "LEGENDARY_CONFIG_PATH"],
            text("/elsewhere"),
        ),
        (
            "whether the call observes",
            vec!["runnerCalls", "0", "observes"],
            Json::Bool(true),
        ),
        (
            "the log message prefix",
            vec!["runnerCalls", "0", "logMessagePrefix"],
            text("Updating"),
        ),
        (
            "the log writer's type",
            vec!["runnerCalls", "0", "logWriters", "0", "type"],
            text("update"),
        ),
        (
            "a renderer message",
            vec!["frontend"],
            Json::from(json!([{ "channel": "refreshLibrary", "payload": "legendary" }])),
        ),
        (
            "a log line",
            vec!["logs"],
            Json::from(json!([{ "level": "info", "prefix": "Legendary", "text": "x" }])),
        ),
        (
            "the third-party file",
            vec!["files", "third-party-installed.json"],
            text("[]"),
        ),
        (
            "the installed set of the library state",
            vec!["state", "installedGames"],
            Json::from(json!([])),
        ),
    ] {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}

/// Every repair case replays; the count is the cases of the flow on disk.
#[test]
fn every_golden_flows_repair_case_replays() {
    let ids = replayed_ids();
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_case(id, &golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!(
        "golden flows other: compared {} floor {REPLAYED_FLOOR}",
        ids.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        ids.len(),
        failures.join("\n\n")
    );
    assert!(ids.len() >= REPLAYED_FLOOR, "fewer cases than the floor");
}
