//! The Rust replay of the install and update cases of `golden/flows` (91-09 recorded them from the real
//! `LegendaryGame` over a scripted runner, a scripted `spawnAsync` and seeded legendary config trees, D-13).
//!
//! A case names a seed, `golden/flows/seed/<seed>/`, a synthetic config tree. The replay copies it under a disposable
//! profile and builds a context over it with a `ScriptedRunner` (it spawns nothing and answers each call from the
//! committed or the inline synthetic transcript the oracle scripted), a scripted Epic status, a scripted installer
//! seam (the EA and Ubisoft download and run), a recording renderer emitter, a recording UI (the sidecar frames) and a
//! recording log sink. It then runs the one call the golden lists through `dispatch_sync` (`legendary_install` or
//! `legendary_update`). Per case it compares what the TS recorded: the call's result, every runner call (argv, runner,
//! env, abort id, log message prefix, log writers, observes), the renderer messages, the log lines, the install store,
//! the in-memory library state, `third-party-installed.json`, the installer run and download, and the abort ids.
//!
//! `golden/flows/deltas.json` names the differences (Prohibition 1 and D-14):
//! - `install-post-steps-run-in-ts`: the replay drops what the TS did after a `done`: the `shortcuts_add` rust call (the
//!   one step that stays in the TS caller), and the Mac steps that are Rust's since 91.2-24 and covered by
//!   `tests/mac_post_steps.rs` (the replay's context has no arch probe): every `processCalls` entry, the
//!   `pushGameToLibrary` message and, for a Mac install on a Mac host, the library state the refresh changes;
//! - `legendary-error-fixed-text`: a result's error and a log line the TS built from a JS error object are, here, the
//!   fixed category of the failure (`failed-to-get-headers`), and the downloader's line names no URL;
//! - `flows-progress-percent-is-held-by-golden-progress` (91.2-17, D-48 A): the percent of a progress message and of its
//!   `Progress for` log line is built by the parser, which now divides by the exact total and clamps it, so it moves by
//!   0.01 at some reports; `golden_progress` holds it, and this replay leaves it out of both sides;
//! - `legendary-bus-events-are-observer-calls`: each backend bus `progressUpdate-<app>` is one install observer call
//!   frame to the sidecar, and the bus `gameStatusUpdate`, which only a test listens to, is not sent;
//! - `legendary-third-party-installer-is-checked-before-it-runs`: an EA or Ubisoft case whose installer was already on
//!   disk also expects its download, and every installer run is preceded by one signer check.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
};
use gamelib_engine::testing::RecordingInstallObserver;
use gamelib_engine::testing::{RecordingEmitter, RecordingUi, UiEvent};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform, ThirdPartyInstaller};
use gamelib_legendary::testing::{
    golden_dir, load_transcript_named, manifest_of, state_snapshot, Chunk, Fragmentation, Pipe,
    RunnerScriptStep, ScriptedEpicStatus, ScriptedInstaller, ScriptedRunner, Transcript,
};
use gamelib_legendary::{dispatch_sync, library, stores};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json};
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

const SLICE: &str = "flows";
/// The cases the committed `MANIFEST.json` counts: the install and update ones replayed here, and the ones 91-15 and
/// 91-16 replay.
const MANIFEST_COUNT: usize = 76;
/// The install and update cases of the slice, all replayed here.
const REPLAYED_FLOOR: usize = 33;
const INSTALL_COUNT: usize = 27;
const UPDATE_COUNT: usize = 6;
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
const TRACER: &str = "flows--install--capture-title-plain";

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
    host: bool,
    recorder: Arc<Recorder>,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
) -> Arc<LaunchCtx> {
    let (engine_platform, info_platform) = if host {
        (EnginePlatform::Mac, InfoPlatform::Mac)
    } else {
        (EnginePlatform::Windows, InfoPlatform::Windows)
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
        .with_emitter(emitter)
        .with_ui(ui),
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

struct Rig {
    _home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptedRunner>,
    epic: Arc<ScriptedEpicStatus>,
    installer: Arc<ScriptedInstaller>,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
}

impl Rig {
    fn tools(&self) -> PathBuf {
        self.root.join("tools")
    }

    fn home_text(&self) -> String {
        self.root.join("home").to_string_lossy().into_owned()
    }

    /// A golden placeholder as a real path text.
    fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home_text())
            .replace("<TOOLS>", &self.tools().to_string_lossy())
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
    let host_is_mac = top["platform"] == "mac";
    let home = FakeHome::new("legendary-flows-install-");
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
    let ui = Arc::new(RecordingUi::new());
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
    let epic = ScriptedEpicStatus::new(false);
    // The goldens carry no signer (the TS checked none): every case's installer is signed by its own vendor.
    let case = top["case"].as_str().expect("case");
    let mut installer = ScriptedInstaller::new().signed_by(if case.contains("ubisoft") {
        "UBISOFT ENTERTAINMENT INC."
    } else {
        "Electronic Arts, Inc."
    });
    // The EA and Ubisoft download only ever fails in the recorded cases that say so: the call answers the TS
    // downloader's error, or the request it recorded stopped at the headers.
    if top["calls"][0]["result"]["error"] == "Error: Failed to get headers"
        || top["requests"][0]["method"] == "head"
    {
        installer = installer.failing_download("failed-to-get-headers");
    }
    for spawn in input["spawnScript"].as_array().expect("spawnScript") {
        let argv: Vec<&str> = spawn["argv"]
            .as_array()
            .expect("a spawn's argv")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        installer = installer.answering(&argv, spawn["result"]["code"].as_i64().map(|c| c as i32));
    }
    let installer = Arc::new(installer);
    let platform = if host_is_mac {
        Platform::Mac
    } else {
        Platform::Windows
    };
    let ctx = LegendaryCtx::new(
        launch_ctx(
            &root,
            host_is_mac,
            recorder.clone(),
            emitter.clone(),
            ui.clone(),
        ),
        paths,
        platform,
        false,
    )
    .with_runner(runner.clone())
    .with_epic_status(epic.clone())
    .with_installer(installer.clone() as Arc<dyn ThirdPartyInstaller>);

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
        epic,
        installer,
        emitter,
        ui,
    };
    // Files the case put in the profile before the flow (the installer stand-in).
    for (path, text) in input["setupFiles"].as_object().expect("setupFiles") {
        let target = PathBuf::from(rig.expand(path));
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, text.as_str().expect("a setup file's text")).unwrap();
    }
    if input["installInfoCached"] == true {
        // `installStore.set(app, info)` before the case; a write the case did not make.
        stores::set_install_info(&rig.ctx, APP, stdout_json("info-json-installed"))
            .expect("the install info cache is writable");
    }
    // `boot()` of the TS rig: the account's games and the installed set.
    library::init(&rig.ctx);
    rig
}

fn stdout_json(transcript: &str) -> Json {
    let text: String = load_transcript_named(transcript)
        .chunks
        .iter()
        .filter(|c| c.pipe == Pipe::Stdout)
        .map(|c| c.text.as_str())
        .collect();
    json::parse(text.as_bytes()).unwrap()
}

// ---------------------------------------------------------------------------------------------------------
// Running the call a case lists
// ---------------------------------------------------------------------------------------------------------

/// The runner host the shell would append: nothing of the process environment, as the scripted runner runs no child.
fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

enum Call {
    Install { args: Value, aborted: bool },
    Update { aborted: bool },
}

/// What a case's call label says to run (`install({...})`, `install(abort mid-run)`, `update()`,
/// `update() aborted mid-run`).
fn parse_label(rig: &Rig, label: &str) -> Result<Call, String> {
    let default_install = || {
        json!({
            "appName": APP,
            "path": format!("{}/Games", rig.home_text()),
            "platformToInstall": "Windows",
        })
    };
    if label == "install(abort mid-run)" {
        return Ok(Call::Install {
            args: default_install(),
            aborted: true,
        });
    }
    if label == "update()" {
        return Ok(Call::Update { aborted: false });
    }
    if label == "update() aborted mid-run" {
        return Ok(Call::Update { aborted: true });
    }
    let inner = label
        .strip_prefix("install(")
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or_else(|| format!("no action for {label:?}"))?;
    let mut args: Value = serde_json::from_str(inner).map_err(|e| format!("{label:?}: {e}"))?;
    let object = args.as_object_mut().ok_or("install's argument")?;
    let path = object["path"].as_str().ok_or("install's path")?.to_string();
    object.insert("path".into(), json!(rig.expand(&path)));
    object.insert("appName".into(), json!(APP));
    Ok(Call::Install {
        args,
        aborted: false,
    })
}

/// What a call answered: its result, or the error text the op answered.
enum Outcome {
    Result(Value),
    Threw(String),
}

fn run_call(rig: &Rig, call: &Call) -> Outcome {
    let run = |op: &'static str, arg: Value, aborted: bool| -> Result<Value, String> {
        let args = [arg, host()];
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
        Call::Install { args, aborted } => run("legendary_install", args.clone(), *aborted),
        Call::Update { aborted } => run("legendary_update", json!({ "appName": APP }), *aborted),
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

/// The text Rust logs for a golden log line: the golden's, except the downloader's, which the TS wrote with the URL
/// and the JS error (`legendary-error-fixed-text`).
fn expected_log(golden: &str) -> String {
    if golden.starts_with("Downloader: Failed to get headers for ") {
        return "Downloader: failed to download the installer (failed-to-get-headers)".to_string();
    }
    golden.to_string()
}

/// The error text Rust answers for a result the TS built from a JS error (`legendary-error-fixed-text`).
fn expected_error(golden: &str) -> String {
    match golden {
        "Error: Failed to get headers" => "failed-to-get-headers".to_string(),
        other => other.to_string(),
    }
}

/// The golden's result with its error text mapped.
fn expected_result(golden: &Value) -> Value {
    let mut result = golden.clone();
    if let Some(error) = golden["error"].as_str() {
        result["error"] = json!(expected_error(error));
    }
    result
}

/// A store's entries by key, the timestamp bookkeeping removed (`CacheStore.entries`).
fn install_store_entries(rig: &Rig) -> Vec<(String, Json)> {
    let engine = &rig.ctx.launch.engine;
    gamelib_info::cache_view::CacheView::open(
        &engine.host,
        &engine.paths.user_data,
        stores::INSTALL_INFO,
        engine.clock.clone(),
    )
    .unwrap()
    .entries()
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

/// The case the TS recorded as a MemoryError that exits non-zero and so never retries.
const MEMORY_ERROR_NON_ZERO: &str = "flows--install--memory-error-on-a-non-zero-exit-never-retries";

/// The golden as the Rust op is held to it after the MemoryError deltas (the goldens are not edited):
/// - `legendary-install-memory-error-retry-reads-the-run-output`: the run that died of a MemoryError and exited non-zero
///   runs once more with `--max-shared-memory 5000`; the case's one scripted run is scripted twice (the retry dies of the
///   same MemoryError and is not retried again) and the golden gains the retry's runner call;
/// - `legendary-install-retry-carries-the-prefix`: a retry's runner call carries the first run's `Installing <app>`
///   message prefix, where the TS recorded none.
fn with_retry_deltas(id: &str, mut top: Value) -> Value {
    if id == MEMORY_ERROR_NON_ZERO {
        let step = top["input"]["runnerScript"][0].clone();
        top["input"]["runnerScript"]
            .as_array_mut()
            .expect("runnerScript")
            .push(step);
        let mut retry = top["runnerCalls"][0].clone();
        let parts = retry["commandParts"].as_array_mut().expect("commandParts");
        parts.push(json!("--max-shared-memory"));
        parts.push(json!("5000"));
        top["runnerCalls"]
            .as_array_mut()
            .expect("runnerCalls")
            .push(retry);
    }
    let prefix = top["runnerCalls"][0]["logMessagePrefix"].clone();
    for call in top["runnerCalls"].as_array_mut().into_iter().flatten() {
        let retries = call["commandParts"]
            .as_array()
            .is_some_and(|parts| parts.iter().any(|p| p == "--max-shared-memory"));
        if retries {
            call["logMessagePrefix"] = prefix.clone();
        }
    }
    top
}

/// The two cases the TS recorded as an installer that exited 1 and still added the game.
const FAILING_INSTALLERS: [&str; 2] = [
    "flows--install--ea-windows-installer-failing-still-adds-the-game",
    "flows--install--ubisoft-windows-installer-failing-still-adds-the-game",
];

/// The golden as the Rust op is held to it after `legendary-third-party-install-reads-the-exit-code` (the goldens are
/// not edited): an installer that exited 1 answers an error naming the code, records nothing and logs it.
fn with_installer_exit_deltas(id: &str, mut top: Value) -> Value {
    if FAILING_INSTALLERS.contains(&id) {
        let error = "Installer exited with code 1";
        top["calls"][0]["result"] = json!({ "status": "error", "error": error });
        top["files"]["third-party-installed.json"] = Value::Null;
        top["logs"].as_array_mut().expect("logs").push(json!({
            "level": "error",
            "prefix": "Legendary",
            "text": format!("Failed to install {APP}: {error}"),
        }));
    }
    top
}

/// The one update case the TS recorded as a cancelled update that answered done.
const UPDATE_ABORT: &str = "flows--update--abort-ends-as-done";

/// The golden as the Rust op is held to it after `legendary-update-abort-answers-abort` (the goldens are not edited): an
/// update cancelled mid-run answers `abort`, as an install does; the renderer is still told `done`.
fn with_update_deltas(id: &str, mut top: Value) -> Value {
    // Only the recorded `done` is moved: a golden edited to anything else is still compared as it stands.
    if id == UPDATE_ABORT && top["calls"][0]["result"]["status"] == "done" {
        top["calls"][0]["result"] = json!({ "status": "abort" });
    }
    // `legendary-update-installs-no-new-dlc`: the TS never passed `--skip-dlcs`.
    if id.starts_with("flows--update--") {
        for call in top["runnerCalls"].as_array_mut().into_iter().flatten() {
            let Some(words) = call["commandParts"].as_array_mut() else {
                continue;
            };
            if words.first() == Some(&json!("update")) {
                if let Some(at) = words.iter().position(|word| word == "--skip-sdl") {
                    words.insert(at + 1, json!("--skip-dlcs"));
                }
            }
        }
    }
    top
}

/// The two launchers' installer files and the URLs `game/install.rs` fetches them from.
const LAUNCHER_INSTALLERS: [(&str, &str); 2] = [
    ("<TOOLS>/redist/legendary/EAappInstaller.exe", EA_URL),
    (
        "<TOOLS>/redist/legendary/UbisoftConnectInstaller.exe",
        "https://static3.cdn.ubi.com/orbit/launcher_installer/UbisoftConnectInstaller.exe",
    ),
];
const EA_URL: &str =
    "https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe";

/// The golden as the Rust op is held to it after `legendary-third-party-installer-is-checked-before-it-runs` (the
/// goldens are not edited): a case whose installer was already on disk, where the TS fetched nothing, downloads it.
fn with_stale_installer_deltas(mut top: Value) -> Value {
    for (file, url) in LAUNCHER_INSTALLERS {
        if top["input"]["setupFiles"].get(file).is_some() {
            top["requests"] = json!([{ "url": url }]);
        }
    }
    top
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = with_update_deltas(
        id,
        with_installer_exit_deltas(id, with_retry_deltas(id, golden.to_value())),
    );
    let top = with_stale_installer_deltas(top);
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
        "legendaryWrites",
        "requests",
        "installer",
    ];
    for key in top.as_object().ok_or("the case is not an object")?.keys() {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }

    let aborted = top.get("abortCalls").is_some();
    let rig = rig(&top, aborted);
    let observed = RecordingInstallObserver::on_this_thread();
    let calls = top["calls"].as_array().ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let label = calls[0]["call"].as_str().ok_or("a call's label")?;
    let call = parse_label(&rig, label)?;
    check(
        matches!(&call, Call::Install { aborted: a, .. } if *a == aborted)
            || matches!(&call, Call::Update { aborted: a } if *a == aborted),
        || "the abort facet and the label disagree".to_string(),
    )?;

    // The result. The TS threw nowhere in these cases.
    check(calls[0].get("threw").is_none(), || {
        "the golden threw".to_string()
    })?;
    let want = expected_result(&calls[0]["result"]);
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

    // `launch_epic_service_offline` as often as the TS asked it; the shortcut calls are the TS caller's
    // (`install-post-steps-run-in-ts`).
    let mut want_asks = 0;
    for ask in top["rustInvocations"]
        .as_array()
        .ok_or("no rustInvocations")?
    {
        match ask[0].as_str() {
            Some("launch_epic_service_offline") => want_asks += 1,
            Some("shortcuts_add") => {}
            other => return Err(format!("the golden asks Rust for {other:?}")),
        }
    }
    check(rig.epic.asks() == want_asks, || {
        format!(
            "the Epic status was asked {} times, golden {want_asks}",
            rig.epic.asks()
        )
    })?;

    // The installer seam: what ran (`spawnCalls`), what was fetched (`requests`) and the installer file.
    check(
        rig.installer.misses().is_empty() && rig.installer.unconsumed() == 0,
        || {
            format!(
                "installer misses {:?}, unconsumed {}",
                rig.installer.misses(),
                rig.installer.unconsumed()
            )
        },
    )?;
    let want_spawns: Vec<(PathBuf, Vec<String>)> = top["spawnCalls"]
        .as_array()
        .ok_or("no spawnCalls")?
        .iter()
        .map(|spawn| {
            (
                PathBuf::from(rig.expand(spawn["command"].as_str().unwrap_or(""))),
                spawn["args"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        })
        .collect();
    check(rig.installer.runs() == want_spawns, || {
        format!(
            "installer runs {:?}, golden {want_spawns:?}",
            rig.installer.runs()
        )
    })?;
    // Each Windows run was checked first; a mac case runs nothing and checks nothing.
    check(
        rig.installer.signature_checks().len() == want_spawns.len(),
        || {
            format!(
                "{} signer checks for {} installer runs",
                rig.installer.signature_checks().len(),
                want_spawns.len()
            )
        },
    )?;
    let want_urls: Vec<String> = top
        .get("requests")
        .and_then(Value::as_array)
        .map(|requests| {
            requests
                .iter()
                .filter_map(|r| r["url"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let got_urls: Vec<String> = rig
        .installer
        .downloads()
        .into_iter()
        .map(|(url, _)| url)
        .collect();
    check(got_urls == want_urls, || {
        format!("downloads {got_urls:?}, golden {want_urls:?}")
    })?;
    if let Some(installer) = top.get("installer") {
        let path = PathBuf::from(rig.expand(installer["path"].as_str().ok_or("installer path")?));
        check(
            path.exists() == installer["existsAfter"].as_bool().ok_or("existsAfter")?,
            || {
                format!(
                    "the installer file exists: {}, golden {installer}",
                    path.exists()
                )
            },
        )?;
        check(
            rig.installer
                .downloads()
                .iter()
                .all(|(_, dest)| *dest == path),
            || "a download went to another file than the golden's".to_string(),
        )?;
    }

    // The install store: the seeded entry and the writes the case made, nothing in the library store.
    let mut want_install: Vec<(String, Json)> = Vec::new();
    if top["input"]["installInfoCached"] == true {
        want_install.push((APP.to_string(), stdout_json("info-json-installed")));
    }
    for write in top["storeWrites"].as_array().ok_or("no storeWrites")? {
        check(write["store"] == "install", || {
            format!("a write to the {} store", write["store"])
        })?;
        let key = write["key"].as_str().ok_or("a write key")?.to_string();
        want_install.retain(|(k, _)| *k != key);
        want_install.push((key, Json::from(write["value"].clone())));
    }
    // The golden's values come out of a snapshot with their keys sorted, so the entries are compared as values (an
    // object's key order is not part of this comparison).
    let values = |entries: Vec<(String, Json)>| -> Vec<(String, Value)> {
        let mut entries: Vec<(String, Value)> = entries
            .into_iter()
            .map(|(k, v)| (k, v.to_value()))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    };
    let got = values(install_store_entries(&rig));
    let want_install = values(want_install);
    check(got == want_install, || {
        format!("the install store holds {got:?}, golden wrote {want_install:?}")
    })?;

    // What the renderer was sent: the golden's messages without the `pushGameToLibrary` of the arch check.
    let want_frontend: Vec<Value> = top["frontend"]
        .as_array()
        .ok_or("no frontend")?
        .iter()
        .filter(|m| m["channel"] != "pushGameToLibrary")
        .cloned()
        .collect();
    let got_frontend: Vec<Value> = rig
        .emitter
        .pushed()
        .into_iter()
        .map(|(channel, args)| {
            assert_eq!(args.len(), 1, "a message carries one payload");
            json!({ "channel": channel, "payload": args[0] })
        })
        .collect();
    check(
        got_frontend.iter().map(without_percent).collect::<Vec<_>>()
            == want_frontend
                .iter()
                .map(without_percent)
                .collect::<Vec<_>>(),
        || {
            format!(
                "renderer messages differ.\nRust:   {got_frontend:?}\ngolden: {want_frontend:?}"
            )
        },
    )?;

    // The bus emits `progressUpdate-<app>` are the install observer's payloads, one to one; the other bus events are
    // not sent (`legendary-bus-events-are-observer-calls`), and nothing of a run goes to the sidecar as a frame.
    let want_observed: Vec<Value> = top["bus"]
        .as_array()
        .ok_or("no bus")?
        .iter()
        .filter(|m| {
            m["channel"]
                .as_str()
                .is_some_and(|c| c.starts_with("progressUpdate-"))
        })
        .map(|m| m["payload"].clone())
        .collect();
    let got_frames: Vec<UiEvent> = rig.ui.events();
    check(got_frames.is_empty(), || {
        format!("the run reached the UI seam: {got_frames:?}")
    })?;
    let got_observed = observed.progress_payloads();
    let payloads_without_percent = |payloads: &[Value]| -> Vec<Value> {
        payloads
            .iter()
            .map(|payload| without_percent(&json!({ "payload": payload }))["payload"].clone())
            .collect()
    };
    check(
        payloads_without_percent(&got_observed) == payloads_without_percent(&want_observed),
        || {
            format!(
                "observed progress differs.\nRust:   {got_observed:?}\ngolden: {want_observed:?}"
            )
        },
    )?;
    let progress_updates = got_frontend
        .iter()
        .filter(|m| m["channel"] == "progressUpdate")
        .count();
    check(progress_updates == got_observed.len(), || {
        format!(
            "{progress_updates} progressUpdate messages but {} observer calls",
            got_observed.len()
        )
    })?;

    // The log lines, in order, without the two the TS post-steps wrote (`install-post-steps-run-in-ts`).
    let mut want_logs: Vec<Value> = top["logs"]
        .as_array()
        .ok_or("no logs")?
        .iter()
        .filter(|line| {
            let text = line["text"].as_str().unwrap_or("");
            !text.starts_with("macArch: ") && !text.starts_with("Could not add shortcuts for ")
        })
        .cloned()
        .collect();
    // `legendary-install-logs-its-end` (91.2-19, D-40): an install that answers done ends with one Info line saying so.
    if matches!(call, Call::Install { .. }) && want["status"] == "done" {
        want_logs.push(json!({
            "level": "info",
            "prefix": "Legendary",
            "text": format!("Finished installing {APP}"),
        }));
    }
    // `legendary-update-logs-its-end` (91.2-22, D-40): the same for an update that answers done.
    if matches!(call, Call::Update { .. }) && want["status"] == "done" {
        want_logs.push(json!({
            "level": "info",
            "prefix": "Legendary",
            "text": format!("Finished updating {APP}"),
        }));
    }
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
                && log_without_percent(text) == log_without_percent(&expected_log(want_text)),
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

    // The state, ordered: keys and number text count. A Mac install on a Mac host is followed in the TS by the
    // `installed.json` refresh, which the Rust op now runs (`install-post-steps-run-in-ts`, 91.2-24).
    let post_steps = top["platform"] == "mac"
        && matches!(&call, Call::Install { args, .. } if args["platformToInstall"] == "Mac");
    if !post_steps {
        let want_state = golden.get("state").ok_or("no state")?;
        let got_state = state_snapshot(&rig.ctx);
        check(&got_state == want_state, || {
            format!(
                "state differs.\nRust:   {}\ngolden: {}",
                String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
                String::from_utf8_lossy(&json::to_compact_bytes(want_state))
            )
        })?;
    }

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

/// The cases this file replays: the install and update ones.
fn replayed_ids() -> Vec<String> {
    all_ids()
        .into_iter()
        .filter(|id| id.starts_with("flows--install--") || id.starts_with("flows--update--"))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn tracer_replays_an_install_of_the_capture_title() {
    let golden = golden_of(TRACER);
    replay_case(TRACER, &golden).unwrap_or_else(|e| panic!("{e}"));

    // The tracer's own acceptance: one install run under the app name's abort id, observed, with progress that reaches
    // the renderer and, one for one, the install observer.
    let top = golden.to_value();
    let rig = rig(&top, false);
    let observed = RecordingInstallObserver::on_this_thread();
    let call = parse_label(&rig, top["calls"][0]["call"].as_str().unwrap()).unwrap();
    let Outcome::Result(result) = run_call(&rig, &call) else {
        panic!("the install threw")
    };
    assert_eq!(result, json!({ "status": "done" }));
    let runs = rig.runner.calls();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["abortId"], APP);
    assert_eq!(runs[0]["observes"], true);
    let updates = rig
        .emitter
        .pushed()
        .iter()
        .filter(|(channel, _)| channel == "progressUpdate")
        .count();
    assert!(updates >= 1, "no progressUpdate reached the renderer");
    assert_eq!(
        observed.progress_payloads().len(),
        updates,
        "one install observer call per update"
    );
}

#[test]
fn the_floors_equal_the_manifest_and_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, MANIFEST_COUNT, "MANIFEST count");
    assert_eq!(floor, MANIFEST_COUNT, "MANIFEST floor");
    assert_eq!(all_ids().len(), MANIFEST_COUNT, "case files on disk");
    assert_eq!(INSTALL_COUNT + UPDATE_COUNT, REPLAYED_FLOOR);
    let ids = replayed_ids();
    assert_eq!(ids.len(), REPLAYED_FLOOR, "cases replayed");
    assert_eq!(
        ids.iter()
            .filter(|i| i.starts_with("flows--install--"))
            .count(),
        INSTALL_COUNT
    );
    assert_eq!(
        ids.iter()
            .filter(|i| i.starts_with("flows--update--"))
            .count(),
        UPDATE_COUNT
    );
    for id in &ids {
        let flow = golden_of(id).to_value()["flow"].clone();
        assert!(
            flow == "install" || flow == "update",
            "{id} is a {flow} flow"
        );
    }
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
            vec!["calls", "0", "result", "status"],
            text("error"),
        ),
        (
            "the argv",
            vec!["runnerCalls", "0", "commandParts", "0"],
            text("update"),
        ),
        (
            "the install path in the argv",
            vec!["runnerCalls", "0", "commandParts", "5"],
            text("<HOME>/Elsewhere"),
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
            Json::Bool(false),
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
            "a progress message's ETA",
            vec!["frontend", "0", "payload", "progress", "eta"],
            text("99:99:99"),
        ),
        (
            "a progress message's channel",
            vec!["frontend", "0", "channel"],
            text("gameStatusUpdate"),
        ),
        (
            "a bus payload (the frame)",
            vec!["bus", "0", "payload", "progress", "eta"],
            text("99:99:99"),
        ),
        (
            "a log line's text",
            vec!["logs", "1", "text"],
            text("Progress for Nothing"),
        ),
        (
            "a log line's level",
            vec!["logs", "0", "level"],
            text("info"),
        ),
        (
            "a log line's prefix",
            vec!["logs", "0", "prefix"],
            text("Backend"),
        ),
        (
            "the third-party file",
            vec!["files", "third-party-installed.json"],
            text("[]"),
        ),
        (
            "the library state",
            vec!["state", "library", "0", "1", "title"],
            text("x"),
        ),
        (
            "an install store write",
            vec!["storeWrites"],
            Json::from(json!([{ "store": "install", "key": APP, "value": {} }])),
        ),
        (
            "an Epic status ask",
            vec!["rustInvocations"],
            Json::from(json!([["launch_epic_service_offline", [null]]])),
        ),
        (
            "a spawned installer",
            vec!["spawnCalls"],
            Json::from(json!([{ "command": "<TOOLS>/x.exe", "args": [] }])),
        ),
    ] {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}

#[test]
fn a_planted_mismatch_in_the_other_branches_fails_the_replay() {
    // The MemoryError retry: two runs, the second with `--max-shared-memory 5000` and no message prefix.
    let retry = "flows--install--memory-error-retries-with-max-shared-memory";
    let golden = golden_of(retry);
    replay_case(retry, &golden).unwrap_or_else(|e| panic!("{e}"));
    let calls = golden.to_value()["runnerCalls"].clone();
    assert_eq!(calls.as_array().unwrap().len(), 2);
    let second = calls[1]["commandParts"].as_array().unwrap();
    assert!(second
        .windows(2)
        .any(|w| w[0] == "--max-shared-memory" && w[1] == "5000"));
    // The golden records the TS retry with no prefix; the replay holds the Rust retry to the first run's
    // (`legendary-install-retry-carries-the-prefix`, pinned in `the_memory_error_retry_runs_once_and_reads_the_run_output`),
    // so a first run's prefix of another word fails the replay of both runs.
    assert_eq!(calls[1]["logMessagePrefix"], Value::Null);
    assert!(replay_case(
        retry,
        &planted(
            &golden,
            &["runnerCalls", "0", "logMessagePrefix"],
            text("Retrying")
        )
    )
    .is_err());
    assert!(replay_case(
        retry,
        &planted(
            &golden,
            &["runnerCalls", "1", "commandParts", "9"],
            text("--no-https")
        )
    )
    .is_err());

    // The EA install on Windows with the installer's exit code 3 answers abort and records nothing.
    let abort = "flows--install--ea-windows-installer-code-3-is-an-abort";
    let golden = golden_of(abort);
    replay_case(abort, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        golden.to_value()["calls"][0]["result"],
        json!({ "status": "abort" })
    );
    assert!(replay_case(
        abort,
        &planted(&golden, &["calls", "0", "result", "status"], text("done"))
    )
    .is_err());
    assert!(replay_case(
        abort,
        &planted(
            &golden,
            &["files", "third-party-installed.json"],
            text("[[\"a65a0afe57db4cd1ae1d3f38e5c536a2\",\"Windows\"]]")
        )
    )
    .is_err());

    // The EA install on macOS runs no installer and records the third-party file's bytes.
    let mac = "flows--install--ea-mac-runs-no-installer-and-adds-the-game";
    let golden = golden_of(mac);
    replay_case(mac, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        golden.to_value()["files"]["third-party-installed.json"],
        json!("[[\"a65a0afe57db4cd1ae1d3f38e5c536a2\",\"Windows\"]]")
    );
    assert!(replay_case(
        mac,
        &planted(
            &golden,
            &["files", "third-party-installed.json"],
            text("[]")
        )
    )
    .is_err());

    // An aborted run names the abort id and ends the update as abort (`legendary-update-abort-answers-abort`; the
    // recorded golden says done, so the replay holds the op to the delta's abort).
    let update_abort = UPDATE_ABORT;
    let golden = golden_of(update_abort);
    assert_eq!(golden.to_value()["calls"][0]["result"]["status"], "done");
    replay_case(update_abort, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_case(
        update_abort,
        &planted(&golden, &["abortCalls"], Json::from(json!(["other"])))
    )
    .is_err());
    assert!(replay_case(
        update_abort,
        &planted(&golden, &["calls", "0", "result", "status"], text("error"))
    )
    .is_err());

    // A download that fails is the fixed category, and its line names no URL.
    let failing = "flows--install--ea-installer-download-failing-is-an-error";
    let golden = golden_of(failing);
    replay_case(failing, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_case(
        failing,
        &planted(
            &golden,
            &["calls", "0", "result", "error"],
            text("Error: Failed to get headers ")
        )
    )
    .is_err());
    assert!(replay_case(
        failing,
        &planted(
            &golden,
            &["requests", "0", "url"],
            text("https://example.test/x.exe")
        )
    )
    .is_err());
    assert!(replay_case(
        failing,
        &planted(&golden, &["installer", "existsAfter"], Json::Bool(true))
    )
    .is_err());
}

/// Every install and update case replays; the count is the cases of those two flows on disk.
#[test]
fn every_golden_flows_install_and_update_case_replays() {
    let ids = replayed_ids();
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_case(id, &golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!(
        "golden flows install: compared {} floor {REPLAYED_FLOOR}",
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

#[test]
fn deltas_names_the_post_steps_the_error_text_and_the_bus() {
    let bytes = std::fs::read(golden_dir(SLICE).join("deltas.json")).unwrap();
    let Json::Obj(deltas) = json::parse(&bytes).unwrap() else {
        panic!("deltas.json is not an object")
    };
    // The file holds the deltas of the whole slice; the other flows' own are named by `golden_flows_other.rs`.
    for key in [
        "flows-progress-percent-is-held-by-golden-progress",
        "install-post-steps-run-in-ts",
        "legendary-bus-events-are-observer-calls",
        "legendary-error-fixed-text",
        "legendary-install-logs-its-end",
        "legendary-install-memory-error-retry-reads-the-run-output",
        "legendary-install-refuses-an-app-in-flight",
        "legendary-install-retry-carries-the-prefix",
        "legendary-repair-logs-its-end",
        "legendary-third-party-install-reads-the-exit-code",
        "legendary-third-party-installer-is-checked-before-it-runs",
        "legendary-update-abort-answers-abort",
        "legendary-update-always-clears-updating",
        "legendary-update-installs-no-new-dlc",
        "legendary-update-logs-its-end",
    ] {
        assert!(deltas.get(key).is_some(), "deltas.json lacks {key}");
    }
    assert!(deltas
        .get("legendary-error-fixed-text")
        .and_then(Json::as_str)
        .unwrap()
        .contains("Prohibition 1"));
    // The rules the replay applies.
    assert_eq!(
        expected_error("Error: Failed to get headers"),
        "failed-to-get-headers"
    );
    assert_eq!(
        expected_error("Process exited with code 1"),
        "Process exited with code 1"
    );
    assert_eq!(
        expected_log(
            "Downloader: Failed to get headers for https://x.test/a.exe. \nError: Error: boom"
        ),
        "Downloader: failed to download the installer (failed-to-get-headers)"
    );
    assert_eq!(
        expected_log("Getting EA App installer"),
        "Getting EA App installer"
    );
}

/// A progress message without its `percent`. The percent is built by the parser, which `golden_progress` replays against
/// the goldens with the 91.2-17 deltas (`legendary-progress-percent-is-exact-and-clamped`), so the flows replay, which
/// holds the flow around it, leaves it out of both sides (`flows-progress-percent-is-held-by-golden-progress`).
fn without_percent(message: &Value) -> Value {
    let mut message = message.clone();
    if let Some(progress) = message["payload"]["progress"].as_object_mut() {
        progress.remove("percent");
    }
    message
}

/// A `Progress for <title>: <percent>%/<bytes>/<eta> ...` log line without its percent (see [`without_percent`]).
fn log_without_percent(text: &str) -> String {
    match (text.starts_with("Progress for "), text.find("%/")) {
        (true, Some(end)) => match text[..end].rfind(": ") {
            Some(start) => format!("{}{}", &text[..start + 2], &text[end + 1..]),
            None => text.to_string(),
        },
        _ => text.to_string(),
    }
}

/// The ops hold what reaches legendary's command line to what the TS schemas accept and a little more, and say so with
/// the fixed `<op>:bad-args`, before anything runs.
#[test]
fn the_ops_refuse_arguments_legendary_would_misread() {
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let good = json!({
        "appName": APP,
        "path": format!("{}/Games", rig.home_text()),
        "platformToInstall": "Windows",
    });
    let edit = |key: &str, value: Value| {
        let mut arg = good.clone();
        arg[key] = value;
        arg
    };
    for (what, arg) in [
        (
            "an app name that is an option",
            edit("appName", json!("--help")),
        ),
        ("an empty app name", edit("appName", json!(""))),
        (
            "an app name with a separator",
            edit("appName", json!("a/b")),
        ),
        (
            "a platform outside the enum",
            edit("platformToInstall", json!("Linux")),
        ),
        ("a relative path", edit("path", json!("Games"))),
        ("an empty tag", edit("sdlList", json!(["ok", ""]))),
        (
            "a tag that is an option",
            edit("sdlList", json!(["--force"])),
        ),
        ("an unknown key", edit("extra", json!(true))),
    ] {
        assert_eq!(
            dispatch_sync("legendary_install", &[arg, host()], &rig.ctx),
            Err("legendary_install:bad-args".to_string()),
            "{what}"
        );
    }
    assert_eq!(
        dispatch_sync(
            "legendary_update",
            &[json!({ "appName": "-x" }), host()],
            &rig.ctx
        ),
        Err("legendary_update:bad-args".to_string())
    );
    assert_eq!(
        dispatch_sync("legendary_update", &[json!({ "appName": APP })], &rig.ctx),
        Err("legendary_update:bad-args".to_string()),
        "the host argument is required"
    );
    assert!(
        rig.runner.calls().is_empty(),
        "a refused argument still ran legendary"
    );
}

/// A settings value the TS `PositiveInteger.parse` throws on makes the install fail with the op's fixed text, before
/// anything runs.
#[test]
fn a_max_workers_that_is_not_a_positive_integer_fails_the_install() {
    let mut golden = golden_of(TRACER).to_value();
    golden["input"]["settings"] = json!({ "maxWorkers": 2.5 });
    let rig = rig(&golden, false);
    let call = parse_label(&rig, golden["calls"][0]["call"].as_str().unwrap()).unwrap();
    let Outcome::Threw(error) = run_call(&rig, &call) else {
        panic!("the install answered")
    };
    assert_eq!(error, "legendary_install:failed");
    assert!(rig.runner.calls().is_empty());
}

// ---------------------------------------------------------------------------------------------------------
// The update clears `updating` on every exit (91.2-22, `legendary-update-always-clears-updating`)
// ---------------------------------------------------------------------------------------------------------

/// The statuses the renderer was sent for the title, in order.
fn statuses(rig: &Rig) -> Vec<String> {
    rig.emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "gameStatusUpdate")
        .map(|(_, args)| args[0]["status"].as_str().unwrap_or("").to_string())
        .collect()
}

/// A SYNTHETIC case (the TS rig had none: its oracle never made the install info unreadable): an update whose install
/// info is not cached and whose `legendary info` prints text that is not JSON. The op answers the install-info error as
/// the TS rejected, and the renderer, which was sent `updating`, is sent `done` and nothing else.
#[test]
fn an_update_whose_install_info_cannot_be_read_still_clears_updating() {
    let mut golden = golden_of("flows--update--already-up-to-date").to_value();
    golden["input"]["installInfoCached"] = json!(false);
    golden["input"]["runnerScript"] = json!([{
        "subcommand": "info",
        "fragment": "whole",
        "transcript": {
            "caseId": "update-unreadable-install-info",
            "source": "synthetic",
            "exit": { "code": 0, "signal": null },
            "chunks": [{ "pipe": "stdout", "text": "this is not json" }]
        }
    }]);
    let rig = rig(&golden, false);
    let Outcome::Threw(error) = run_call(&rig, &Call::Update { aborted: false }) else {
        panic!("the update answered")
    };
    assert!(
        error.starts_with("Failed to parse install info for"),
        "{error}"
    );
    assert_eq!(statuses(&rig), ["updating", "done"]);
    assert_eq!(rig.runner.calls().len(), 1, "only legendary info ran");
}

/// The other exits after `updating`: settings that cannot be read, and a failed run, each send `done` once.
#[test]
fn an_update_that_cannot_read_its_settings_or_fails_its_run_still_clears_updating() {
    // `maxWorkers` the TS `PositiveInteger.parse` throws on: the settings are unreadable after `updating` was sent.
    let mut golden = golden_of("flows--update--already-up-to-date").to_value();
    golden["input"]["settings"] = json!({ "maxWorkers": 2.5 });
    let first = rig(&golden, false);
    let Outcome::Threw(error) = run_call(&first, &Call::Update { aborted: false }) else {
        panic!("the update answered")
    };
    assert_eq!(error, "legendary_update:failed");
    assert_eq!(statuses(&first), ["updating", "done"]);
    assert!(first.runner.calls().is_empty());

    // A run the scripted runner has no step for answers a failed run (an error result, not a rejection): one `done`.
    let mut golden = golden_of("flows--update--already-up-to-date").to_value();
    golden["input"]["runnerScript"] = json!([]);
    let second = rig(&golden, false);
    let Outcome::Result(answer) = run_call(&second, &Call::Update { aborted: false }) else {
        panic!("the update threw")
    };
    assert_eq!(answer["status"], "error");
    assert_eq!(statuses(&second), ["updating", "done"]);
}

/// A refused update (91.2-30's claim) sends no `updating` and no `done`: the title's status belongs to the run in
/// flight, whose own exit clears it.
#[test]
fn a_refused_update_sends_no_status_at_all() {
    let golden = golden_of("flows--update--already-up-to-date").to_value();
    let rig = rig(&golden, false);
    let claim = gamelib_launch::runner::call_runner::claim_abort_id(&rig.ctx.launch, APP)
        .expect("the app is free");
    let Outcome::Threw(error) = run_call(&rig, &Call::Update { aborted: false }) else {
        panic!("the update answered")
    };
    assert_eq!(error, "legendary_update:already-running");
    assert!(statuses(&rig).is_empty(), "{:?}", statuses(&rig));
    assert!(rig.runner.calls().is_empty());
    drop(claim);
}

// ---------------------------------------------------------------------------------------------------------
// The production installer seam
// ---------------------------------------------------------------------------------------------------------

/// A network that writes a small file for a download, and counts them.
struct WritingFetch {
    downloads: Mutex<Vec<String>>,
}

impl Fetch for WritingFetch {
    fn get(&self, _req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        Box::pin(async { Err(FetchError::Network) })
    }

    fn download<'a>(
        &'a self,
        req: FetchRequest,
        dest: &'a Path,
        _progress: &'a (dyn Fn(Progress) + Send + Sync),
        _cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        self.downloads.lock().unwrap().push(req.url.clone());
        Box::pin(async move {
            std::fs::write(dest, b"installer bytes").map_err(|_| FetchError::Io)?;
            Ok(DownloadOutcome {
                bytes: 15,
                sha256: String::new(),
            })
        })
    }
}

/// The production seam downloads through the engine's `Fetch` (so `.part` and the rename are its) to
/// `<toolsPath>/redist/legendary/<file>` and records the title, on a host that runs no installer.
#[test]
fn the_production_installer_downloads_through_the_engine_fetch_and_records_the_title() {
    let golden = golden_of("flows--install--ea-mac-runs-no-installer-and-adds-the-game").to_value();
    // No installer stand-in on disk: the download is made.
    let mut golden = golden;
    golden["input"]["setupFiles"] = json!({});
    let rig = rig(&golden, false);
    let fetch = Arc::new(WritingFetch {
        downloads: Mutex::new(Vec::new()),
    });
    // A context over the same launch context with the engine's fetch replaced, and the production installer seam
    // (the default of `LegendaryCtx::new`).
    let engine = &rig.ctx.launch.engine;
    let launch = {
        let fresh = EngineCtx::new(
            engine.host.clone(),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            engine.paths.clone(),
            Shutdown::new(),
        )
        .with_fetch(fetch.clone())
        .with_online(true);
        let engine = Arc::new(fresh);
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "1.2.3",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), rig.root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Mac,
            InfoPaths {
                app_folder: rig.root.clone(),
                user_data: rig.root.join("userData"),
                temp: rig.root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
    };
    let ctx = LegendaryCtx::new(launch, rig.ctx.paths.clone(), Platform::Mac, false);
    library::init(&ctx);

    let answer = dispatch_sync(
        "legendary_install",
        &[
            json!({
                "appName": APP,
                "path": format!("{}/Games", rig.home_text()),
                "platformToInstall": "Windows",
            }),
            host(),
        ],
        &ctx,
    );
    assert_eq!(answer, Ok(json!({ "status": "done" })));
    assert_eq!(
        *fetch.downloads.lock().unwrap(),
        vec![
            "https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe"
                .to_string()
        ]
    );
    let installer = ctx.paths.redist_dir.join("EAappInstaller.exe");
    assert_eq!(std::fs::read(&installer).unwrap(), b"installer bytes");
    assert_eq!(
        std::fs::read_to_string(&ctx.paths.third_party_installed_json).unwrap(),
        "[[\"a65a0afe57db4cd1ae1d3f38e5c536a2\",\"Windows\"]]"
    );
}

/// The production seam runs an installer as a `Helper` child through the launch crate's spawn-async port and answers
/// its exit code, and a program that cannot start is the fixed category.
#[test]
fn the_production_installer_runs_the_program_and_answers_its_exit_code() {
    use gamelib_legendary::ctx::LaunchInstaller;
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let installer = LaunchInstaller::new(rig.ctx.launch.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (program, args): (&str, Vec<String>) = if cfg!(windows) {
        ("cmd", vec!["/C".into(), "exit 3".into()])
    } else {
        ("sh", vec!["-c".into(), "exit 3".into()])
    };
    let code = runtime.block_on(installer.run(Path::new(program), &args));
    assert_eq!(code, Ok(Some(3)));
    let missing =
        runtime.block_on(installer.run(&rig.root.join("no-such-installer-for-this-test"), &[]));
    assert_eq!(missing, Err("could-not-start".to_string()));
}

/// A chunk the progress state saw is not forgotten by the next run of the same title (the TS game instance holds
/// it), and another title has its own.
#[test]
fn the_progress_state_is_held_across_runs_per_title() {
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let sink = gamelib_legendary::progress_sink::ProgressSink::new(
        &rig.ctx,
        APP,
        gamelib_legendary::parse::progress::Action::Installing,
        f64::NAN,
    );
    use gamelib_launch::runner::stream::OutputSink;
    sink.chunk(
        gamelib_core::process::Pipe::Stderr,
        "[cli] INFO: Download size: 10.00 MiB (Compression savings: 33.0%)\n[DLManager] INFO: ETA: 00:00:05\n",
    );
    let states = rig.ctx.progress().lock().unwrap();
    let state = states.get(APP).expect("a state for the title");
    assert_eq!(state.current_download_size(), Some(10.0));
    assert_eq!(state.pending().eta, "00:00:05");
    assert!(!states.contains_key("another-title"));
}

/// The MemoryError retry runs once, whatever the first run's exit (91.2-19, D-48 B).
#[test]
fn the_memory_error_retry_runs_once_and_reads_the_run_output() {
    // A run that dies of a MemoryError and exits non-zero runs again with `--max-shared-memory 5000`, and the retry
    // dies of the same MemoryError: the second MemoryError does not retry again (a third call would be unscripted).
    let golden = golden_of(MEMORY_ERROR_NON_ZERO);
    let top = with_retry_deltas(MEMORY_ERROR_NON_ZERO, golden.to_value());
    let rig = rig(&top, false);
    let label = top["calls"][0]["call"].as_str().expect("the call's label");
    let call = parse_label(&rig, label).expect("the call");
    let Outcome::Result(answer) = run_call(&rig, &call) else {
        panic!("the install threw")
    };
    assert_eq!(answer["status"], "error");
    let calls = rig.runner.calls();
    assert_eq!(calls.len(), 2, "one run and its one retry: {calls:?}");
    assert!(rig.runner.misses().is_empty() && rig.runner.unconsumed().is_empty());
    let second = calls[1]["commandParts"].as_array().unwrap();
    assert!(second
        .windows(2)
        .any(|w| w[0] == "--max-shared-memory" && w[1] == "5000"));
    assert_eq!(calls[1]["logMessagePrefix"], calls[0]["logMessagePrefix"]);
    assert_eq!(calls[1]["logMessagePrefix"], format!("Installing {APP}"));
    // The recorded goldens still say what the TS did: one run, and a retry with no prefix.
    assert_eq!(
        golden.to_value()["runnerCalls"].as_array().unwrap().len(),
        1
    );
    let exit_zero = golden_of("flows--install--memory-error-retries-with-max-shared-memory");
    assert_eq!(
        exit_zero.to_value()["runnerCalls"][1]["logMessagePrefix"],
        Value::Null
    );
}

/// An EA or Ubisoft installer that exits with no code (a signal or a timeout ended it) records nothing and answers an
/// error (`legendary-third-party-install-reads-the-exit-code`); the golden's code is cleared and one is scripted for 0.
#[test]
fn an_installer_with_no_exit_code_records_nothing_and_exit_0_records() {
    for (code, records) in [(Value::Null, false), (json!(0), true)] {
        let mut top = golden_of(FAILING_INSTALLERS[0]).to_value();
        top["input"]["spawnScript"][0]["result"] = json!({ "code": code });
        let rig = rig(&top, false);
        let label = top["calls"][0]["call"].as_str().expect("the call's label");
        let call = parse_label(&rig, label).expect("the call");
        let Outcome::Result(answer) = run_call(&rig, &call) else {
            panic!("the install threw")
        };
        let file = ctx_file(&rig, "third-party-installed.json");
        if records {
            assert_eq!(answer, json!({ "status": "done" }));
            assert_ne!(file, Value::Null);
        } else {
            assert_eq!(
                answer,
                json!({ "status": "error", "error": "Installer ended without an exit code" })
            );
            assert_eq!(file, Value::Null, "a failed installer was recorded");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The installer is removed, downloaded again and its signer checked before it runs
// (`legendary-third-party-installer-is-checked-before-it-runs`)
// ---------------------------------------------------------------------------------------------------------

const EA_RUNS: &str = "flows--install--ea-windows-runs-the-installer-and-adds-the-game";
const EA_FILE: &str = "<TOOLS>/redist/legendary/EAappInstaller.exe";

/// Runs the case's one call and answers its result.
fn result_of(rig: &Rig, golden: &Value) -> Value {
    let call =
        parse_label(rig, golden["calls"][0]["call"].as_str().expect("a label")).expect("the call");
    let Outcome::Result(answer) = run_call(rig, &call) else {
        panic!("the install threw")
    };
    answer
}

#[test]
fn a_stale_installer_is_removed_and_downloaded_again() {
    let mut golden = golden_of(EA_RUNS).to_value();
    golden["input"]["setupFiles"][EA_FILE] = json!("left here by another program\n");
    let rig = rig(&golden, false);
    let path = PathBuf::from(rig.expand(EA_FILE));

    assert_eq!(result_of(&rig, &golden), json!({ "status": "done" }));
    assert_eq!(
        rig.installer.downloads(),
        vec![(EA_URL.to_string(), path.clone())]
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "a stand-in for a downloaded installer\n"
    );
    assert_eq!(rig.installer.signature_checks(), vec![path.clone()]);
    assert_eq!(rig.installer.runs().len(), 1);
    assert_eq!(rig.installer.runs()[0].0, path);
}

/// Runs the EA Windows case over `installer` and holds it to a refusal of `category`.
fn a_refused_installer(installer: ScriptedInstaller, category: &str) {
    let golden = golden_of(EA_RUNS).to_value();
    let mut rig = rig(&golden, false);
    let installer = Arc::new(installer);
    rig.installer = installer.clone();
    rig.ctx = rig
        .ctx
        .with_installer(installer as Arc<dyn ThirdPartyInstaller>);
    let path = PathBuf::from(rig.expand(EA_FILE));
    let error = format!("Installer signature check failed ({category})");

    assert_eq!(
        result_of(&rig, &golden),
        json!({ "status": "error", "error": error })
    );
    assert_eq!(rig.installer.signature_checks(), vec![path.clone()]);
    assert!(rig.installer.runs().is_empty(), "a refused installer ran");
    assert_eq!(ctx_file(&rig, "third-party-installed.json"), Value::Null);
    assert!(!path.exists(), "a refused installer was left on disk");
    let errors: Vec<String> = rig
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(level, _, _)| *level == Level::Error)
        .map(|(_, _, text)| text.clone())
        .collect();
    assert_eq!(errors, [format!("Failed to install {APP}: {error}")]);
}

#[test]
fn an_installer_with_another_signer_runs_nothing_and_records_nothing() {
    a_refused_installer(
        ScriptedInstaller::new().signed_by("Somebody Else Ltd"),
        "wrong-signer",
    );
}

#[test]
fn an_unsigned_installer_runs_nothing_and_records_nothing() {
    a_refused_installer(
        ScriptedInstaller::new().failing_signature("unsigned"),
        "unsigned",
    );
}

#[test]
fn an_installer_nothing_could_check_runs_nothing_and_records_nothing() {
    a_refused_installer(
        ScriptedInstaller::new().failing_signature("unchecked"),
        "unchecked",
    );
}

#[test]
fn an_installer_that_cannot_be_removed_fails_the_install() {
    let golden = golden_of(EA_RUNS).to_value();
    let rig = rig(&golden, false);
    let path = PathBuf::from(rig.expand(EA_FILE));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("held"), "held").unwrap();

    assert_eq!(
        result_of(&rig, &golden),
        json!({ "status": "error", "error": "Could not remove the previous installer" })
    );
    assert!(rig.installer.downloads().is_empty());
    assert!(rig.installer.signature_checks().is_empty());
    assert!(rig.installer.runs().is_empty());
    assert_eq!(ctx_file(&rig, "third-party-installed.json"), Value::Null);
}

#[cfg(not(windows))]
#[test]
fn the_production_signer_check_is_unchecked_off_windows() {
    use gamelib_legendary::ctx::LaunchInstaller;
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let installer = LaunchInstaller::new(rig.ctx.launch.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let answer = runtime.block_on(installer.signer(&rig.root.join("any.exe")));
    assert_eq!(answer, Err("unchecked".to_string()));
}

/// The production seam refuses a file Windows finds no signature on.
#[cfg(windows)]
#[test]
fn the_production_signer_check_refuses_an_unsigned_file() {
    use gamelib_legendary::ctx::LaunchInstaller;
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let file = rig.root.join("unsigned-installer.exe");
    std::fs::write(&file, "MZ not a signed program").unwrap();
    let installer = LaunchInstaller::new(rig.ctx.launch.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert_eq!(
        runtime.block_on(installer.signer(&file)),
        Err("unsigned".to_string())
    );
}

/// The production seam reads the signer of an embedded-signed program. Nothing here can say that the CI image's copy
/// is one, so it is run by hand on a Windows host.
#[cfg(windows)]
#[test]
#[ignore = "Windows host only: run with --ignored in Phase 99"]
fn the_production_signer_check_reads_a_signed_program() {
    use gamelib_legendary::ctx::LaunchInstaller;
    // Asked, because its folder depends on the installer: an MSIX goes under WindowsApps, an MSI under PowerShell\7.
    let asked = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-Command", "[Environment]::ProcessPath"])
        .output()
        .expect("this test needs PowerShell 7 (pwsh)");
    let program = String::from_utf8(asked.stdout).unwrap();
    let program = Path::new(program.trim());
    assert!(program.is_file(), "no pwsh at {program:?}");
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let installer = LaunchInstaller::new(rig.ctx.launch.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert_eq!(
        runtime.block_on(installer.signer(program)),
        Ok("Microsoft Corporation".to_string())
    );
}
