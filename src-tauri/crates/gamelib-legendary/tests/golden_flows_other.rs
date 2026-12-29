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
//! - `legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error`: the Rust runner never rejects
//!   after it ran, so the one case the TS rejected after the run (`forceUninstall`) is replayed as a run that exited 1,
//!   whose line is `Failed to remove <app> from installed.json: Process exited with code 1` (and no refresh, as
//!   recorded); a run that cannot start keeps its own line, pinned by a test of its own;
//! - `legendary-sync-saves-arg-can-name-any-legendary-flag`: the op accepts only legendary's five sync options, so the
//!   three cases that sent another word replay as the op's fixed `<op>:bad-args`, with nothing run;
//! - `third-party-remove-of-an-absent-app-drops-the-last-entry`: removing an app the list does not hold leaves the file
//!   as it was (the TS dropped the last entry), so the one case that did it replays with the file expected as the seed
//!   had it;
//! - `legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`: a stderr that merely holds the word `error` is
//!   no failure, and unlinking on Windows no longer makes the manifests folder, so the two cases that recorded those
//!   replay as a sync that worked and as an unlink that touched no folder;
//! - `legendary-thrown-validation-is-bad-args`: where the TS threw a zod error for a path that is not absolute, the op
//!   answers its fixed `<op>:bad-args`, before anything runs;
//! - `legendary-default-save-path-logs-no-path`: the default save path op (91.2-07) logs its three lines that carried a
//!   save path, or a JS error, without it;
//! - `legendary-default-save-path-failed-run-is-an-error`: a run that failed and stored no save path is the op's fixed
//!   `legendary_default_save_path:failed` (WR-14), where the TS answered an empty path.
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
use gamelib_launch::hooks::{HookError, ManagerHooks, SyncDirection, SyncSavesArgs};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::game::save_path::SavePathWine;
use gamelib_legendary::launch::{LaunchHosts, LaunchSource, LegendaryHooks};
use gamelib_legendary::parse::output::import_error_lines;
use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::{
    golden_dir, manifest_of, state_snapshot, Chunk, Fragmentation, Pipe, RunnerScriptStep,
    ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json, Obj};
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "flows";
/// The cases the committed `MANIFEST.json` counts: the install and update ones `golden_flows_install.rs` replays, and
/// the ones replayed here.
const MANIFEST_COUNT: usize = 76;
/// The install and update cases `golden_flows_install.rs` replays (its own `REPLAYED_FLOOR`, which a test below reads).
const INSTALL_FILE_FLOOR: usize = 33;
/// The cases this file replays: every other flow.
const REPLAYED_FLOOR: usize = 43;
/// The `changeGameInstallPath` cases of `golden/library_runner`, which replay with the flows (91-13 left them here).
const CHANGE_PATH_PREFIX: &str = "library_runner--changegameinstallpath--";
const CHANGE_PATH_FLOOR: usize = 4;
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
/// The default save path lines the TS wrote with a save path or a JS error, and what the Rust op logs in their place
/// (`legendary-default-save-path-logs-no-path`).
const DEFAULT_SAVE_PATH_LINES: [(&str, &str); 3] = [
    (
        "Legendary has a save path stored, discarding it:",
        "Legendary has a save path stored, discarding it",
    ),
    (
        "Failed to discard save path:",
        "Failed to discard save path",
    ),
    ("Computed save path:", "Computed save path"),
];
/// The default save path cases whose recorded log lines carry a path or a JS error (the cases the delta names).
const DEFAULT_SAVE_PATH_CASES_WITH_A_PATH_LINE: [&str; 5] = [
    "a-stored-path-is-discarded-first",
    "native-title-computes-the-path",
    "a-windows-title-runs-in-its-prefix",
    "a-failing-run-answers-the-stored-state",
    "run-twice-answers-the-same-path",
];
/// The flow of the default save path cases.
const DEFAULT_SAVE_PATH_FLOW: &str = "defaultSavePath";
/// The default save path case whose run failed and stored nothing: the TS answered an empty path, the op fails
/// (`legendary-default-save-path-failed-run-is-an-error`).
const FAILED_SAVE_PATH_RUN_CASE: &str =
    "flows--defaultsavepath--a-failing-sync-run-answers-an-empty-path";
/// The one case the TS rejected after the run ended (a runner that failed after it ran).
const FAILING_RUN_CASE: &str =
    "flows--forceuninstall--a-failing-run-is-logged-and-sends-no-refresh";
/// The cases whose `arg` is not one of legendary's five sync options: the TS ran them, the op refuses them
/// (`legendary-sync-saves-arg-can-name-any-legendary-flag`).
const REFUSED_ARG_CASES: [&str; 3] = [
    "flows--syncsaves--an-arg-can-name-the-save-path-option",
    "flows--syncsaves--an-arg-with-a-space-is-one-argument",
    "flows--syncsaves--an-arg-without-a-dash-is-dropped",
];
/// The case whose uninstall named an app the third-party list does not hold: the TS dropped the last entry, the
/// list is left as it was (`third-party-remove-of-an-absent-app-drops-the-last-entry`).
const UNLISTED_REMOVAL_CASE: &str =
    "flows--uninstall--third-party-app-not-listed-drops-the-last-entry";
/// The uninstall of a title the library never loaded (its metadata file is not there): the TS ran legendary, which
/// removed the install, and then rejected before it sent the refresh (recorded by 91.1-18 before the fix). The Rust
/// resolves it like a clean uninstall, `CLEAN_UNINSTALL_CASE`, with the title dropped from the installed set
/// (`legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it`).
const NEVER_LOADED_CASE: &str = "flows--uninstall--title-never-loaded";
/// The same run, over a title the library had loaded: its answer and its refresh are the ones the fixed case expects.
const CLEAN_UNINSTALL_CASE: &str = "flows--uninstall--capture-title";
const TRACER: &str = "flows--repair--capture-title";
/// The sync whose stderr only held the word `error` (an `an error was printed by a helper` line): the TS took it for a
/// failure, the op takes it for a sync that worked (`legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`).
const EGL_LOWERCASE_CASE: &str = "flows--togglegamessync--stderr-with-lowercase-error-is-an-error";
/// The answer of that case now: `<stdout> - <stderr>`, an empty stdout and the one stderr line.
const EGL_LOWERCASE_ANSWER: &str = " - an error was printed by a helper";
/// The Windows unlink that the TS made the manifests folder for; the op makes none
/// (`legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`).
const EGL_WINDOWS_UNLINK_CASE: &str =
    "flows--togglegamessync--windows-unlink-still-creates-the-manifests-folder";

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

    /// [`Self::expand`] for a text that is itself JSON (an `installed.json` the golden records as text): the home is put in as
    /// a JSON string's content, so a Windows home's backslashes stay valid escapes instead of ending the file's JSON.
    fn expand_json_text(&self, text: &str) -> String {
        let quoted = serde_json::to_string(&self.home_text()).expect("a path is a JSON string");
        text.replace("<HOME>", &quoted[1..quoted.len() - 1])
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

/// The context a case runs in: the seed copied under a disposable profile, the global settings written, the scripted
/// runner in place of `call_runner`. `seed_slice` is the golden slice whose `seed/` directory holds the config tree.
fn build_rig(
    seed_slice: &str,
    seed: &str,
    settings: &serde_json::Map<String, Value>,
    script: Vec<RunnerScriptStep>,
    windows: bool,
    with_binary: bool,
) -> Rig {
    let home = FakeHome::new("legendary-flows-other-");
    let root = home.root().to_path_buf();
    // The user's alternative binary: the scripted runner never runs it, but the crate resolves it as it does the real
    // one. The recorded global settings sit beside it.
    let mut defaults = serde_json::Map::new();
    if with_binary {
        defaults.insert("altLegendaryBin".into(), json!("/opt/legendary/legendary"));
    }
    for (key, value) in settings {
        defaults.insert(key.clone(), value.clone());
    }
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": defaults }).to_string(),
    )
    .unwrap();

    let recorder = Arc::new(Recorder::default());
    let emitter = Arc::new(RecordingEmitter::new());
    let mut paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    // The Epic Games Launcher's manifests folder is a fixed place on Windows: the replay points it into the profile.
    paths.egl_manifests_dir = root.join("egl-manifests");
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

    let seed_dir = golden_dir(seed_slice).join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    Rig {
        _home: home,
        root,
        ctx,
        recorder,
        runner,
        emitter,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The default save path's stand-ins (91.2-07)
// ---------------------------------------------------------------------------------------------------------

/// What the TS rig's launcher stand-in answered for a title that is not native: the prefix check and the Wine
/// environment the golden's `input.wineEnv` names. The calls are the golden's `wineCalls`.
struct ScriptedWine {
    env: Vec<(String, String)>,
    calls: Mutex<Vec<Value>>,
}

impl SavePathWine for ScriptedWine {
    fn verify_prefix<'a>(
        &'a self,
        _app_name: &'a str,
        _host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "call": "verifyWinePrefix" }));
            Ok(())
        })
    }

    fn env<'a>(
        &'a self,
        _app_name: &'a str,
        _host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, String>> {
        Box::pin(async move {
            self.calls
                .lock()
                .unwrap()
                .push(json!({ "call": "setupWineEnvVars" }));
            Ok(self.env.clone())
        })
    }
}

/// Legendary's side of a `sync-saves --accept-path` run: the scripted run, and then the `installed.json` the golden
/// says legendary left behind. It notes the file as the run found it (after the op's discard of a stored path).
struct WritingRunner {
    inner: Arc<ScriptedRunner>,
    installed: PathBuf,
    writes: Mutex<std::collections::VecDeque<Option<String>>>,
    runs: Mutex<Vec<Value>>,
}

impl LegendaryRunner for WritingRunner {
    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }

    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let at_run = std::fs::read_to_string(&self.installed).ok();
            let result = self.inner.run(args, host, sink).await;
            let written = self.writes.lock().unwrap().pop_front().flatten();
            if let Some(text) = &written {
                std::fs::write(&self.installed, text).unwrap();
            }
            self.runs
                .lock()
                .unwrap()
                .push(json!({ "installedJsonAtRun": at_run, "installedJsonWritten": written }));
            result
        })
    }
}

/// What a default save path case observed besides the runner: the Wine calls and the runs' `installed.json`.
struct DefaultSavePathProbes {
    wine: Arc<ScriptedWine>,
    runner: Arc<WritingRunner>,
}

/// Puts the stand-ins in the rig: the Wine seam answering the golden's environment, and a runner that leaves the
/// `installed.json` of each recorded run. The file the TS case wrote after boot is written first.
fn install_default_save_path_stand_ins(rig: &mut Rig, top: &Value) -> DefaultSavePathProbes {
    let input = &top["input"];
    let env = input["wineEnv"]
        .as_object()
        .expect("wineEnv")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().expect("an env value").to_string()))
        .collect();
    let wine = Arc::new(ScriptedWine {
        env,
        calls: Mutex::new(Vec::new()),
    });
    let writes = top["legendaryRuns"]
        .as_array()
        .expect("legendaryRuns")
        .iter()
        .map(|run| {
            run["installedJsonWritten"]
                .as_str()
                .map(|text| rig.expand_json_text(text))
        })
        .collect();
    let runner = Arc::new(WritingRunner {
        inner: rig.runner.clone(),
        installed: rig.ctx.paths.installed_json.clone(),
        writes: Mutex::new(writes),
        runs: Mutex::new(Vec::new()),
    });
    if let Some(text) = input["installedJsonBeforeCall"].as_str() {
        std::fs::write(&rig.ctx.paths.installed_json, rig.expand_json_text(text)).unwrap();
    }
    rig.ctx = rig
        .ctx
        .clone()
        .with_runner(runner.clone())
        .with_save_path_wine(wine.clone());
    DefaultSavePathProbes { wine, runner }
}

/// The default save path cases' own comparisons: the Wine calls, the `installed.json` each run found and was left, and
/// the file afterwards.
fn compare_default_save_path(
    rig: &Rig,
    top: &Value,
    probes: &DefaultSavePathProbes,
) -> Result<(), String> {
    let got_wine = Value::Array(probes.wine.calls.lock().unwrap().clone());
    check(got_wine == top["wineCalls"], || {
        format!("Wine calls {got_wine}, golden {}", top["wineCalls"])
    })?;
    let mut want_runs = top["legendaryRuns"].clone();
    for run in want_runs.as_array_mut().into_iter().flatten() {
        for key in ["installedJsonAtRun", "installedJsonWritten"] {
            if let Some(text) = run[key].as_str() {
                run[key] = json!(rig.expand_json_text(text));
            }
        }
    }
    let got_runs = Value::Array(probes.runner.runs.lock().unwrap().clone());
    check(got_runs == want_runs, || {
        format!("installed.json around the runs differs.\nRust:   {got_runs}\ngolden: {want_runs}")
    })?;
    let after = ctx_file(rig, "installed.json");
    let want_after = json!(rig.expand_json_text(
        top["installedJsonAfter"]
            .as_str()
            .ok_or("installedJsonAfter")?
    ));
    check(after == want_after, || {
        format!("installed.json afterwards holds {after}, golden {want_after}")
    })
}

/// A legendary run that exits 1 with nothing printed.
fn failing_run_step() -> RunnerScriptStep {
    RunnerScriptStep::for_subcommand("uninstall", "inline").with_inline(Transcript {
        case_id: "force-uninstall-exits-1".to_string(),
        chunks: Vec::new(),
        meta: json!({ "source": "synthetic", "exit": { "code": 1 } }),
    })
}

/// A `golden/flows` case's rig. An abort lands while the run is delivering: the first piece is out, then the run
/// waits to be ended (`hold_first_piece`).
fn rig(top: &Value, hold_first_piece: bool) -> Rig {
    rig_over(top, hold_first_piece, true)
}

/// [`rig`], with or without the alternative legendary binary the crate resolves: without it a run cannot start.
fn rig_over(top: &Value, hold_first_piece: bool, with_binary: bool) -> Rig {
    let input = &top["input"];
    let mut script: Vec<RunnerScriptStep> = input["runnerScript"]
        .as_array()
        .expect("runnerScript")
        .iter()
        .map(step_of)
        .collect();
    if hold_first_piece {
        script = script
            .into_iter()
            .map(RunnerScriptStep::held_after_first_piece)
            .collect();
    }
    // The failing-run case is a run that ran and exited 1 (`legendary-force-uninstall-logs-a-runner-failure-as-an-
    // installed-json-read-error`): the TS rejected the runner after it ran.
    if top["case"] == FAILING_RUN_CASE {
        script = vec![failing_run_step()];
    }
    let rig = build_rig(
        SLICE,
        top["seed"].as_str().expect("seed"),
        input["settings"].as_object().expect("settings"),
        script,
        top["platform"] == "windows",
        with_binary,
    );
    // Files the case put in the profile before the flow.
    for (path, text) in input["setupFiles"].as_object().expect("setupFiles") {
        let target = PathBuf::from(rig.expand(path));
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, text.as_str().expect("a setup file's text")).unwrap();
    }
    // The manifests folder the probes say was there.
    if top["fsProbes"][0]["answer"] == true {
        std::fs::create_dir_all(&rig.ctx.paths.egl_manifests_dir).unwrap();
    }
    // `boot()` of the TS rig: the account's games and the installed set.
    gamelib_legendary::library::init(&rig.ctx);
    rig
}

/// `json` with `<HOME>` in each text replaced by the profile's home.
fn expand_json(rig: &Rig, value: &Json) -> Json {
    match value {
        Json::Str(text) => Json::Str(rig.expand(text)),
        Json::Arr(items) => Json::Arr(items.iter().map(|i| expand_json(rig, i)).collect()),
        Json::Obj(fields) => {
            let mut out = Obj::new();
            for (key, item) in fields.iter() {
                out.insert_js(key.clone(), expand_json(rig, item));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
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
    Uninstall { aborted: bool },
    ForceUninstall,
    Import { folder: String, platform: String },
    SyncSaves { arg: String, path: String },
    Toggle { path_or_action: String },
    DefaultSavePath,
}

/// What a case's call label says to run: `repair()`, `uninstall() aborted mid-run`, `forceUninstall()`,
/// `importGame(<HOME>/Games/Imported, Windows)`, `syncSaves("--skip-upload", <HOME>/Saves)` and
/// `toggleGamesSync("<HOME>/Prefixes/epic")`.
fn parse_label(rig: &Rig, label: &str) -> Result<Call, String> {
    match label {
        "repair()" => return Ok(Call::Repair { aborted: false }),
        "repair() aborted mid-run" => return Ok(Call::Repair { aborted: true }),
        "uninstall()" => return Ok(Call::Uninstall { aborted: false }),
        "uninstall() aborted mid-run" => return Ok(Call::Uninstall { aborted: true }),
        "forceUninstall()" => return Ok(Call::ForceUninstall),
        "getDefaultSavePath()" => return Ok(Call::DefaultSavePath),
        _ => {}
    }
    let inside = |prefix: &str| {
        label
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(')'))
    };
    if let Some(inner) = inside("importGame(") {
        let (folder, platform) = inner
            .split_once(", ")
            .ok_or_else(|| format!("no arguments in {label:?}"))?;
        return Ok(Call::Import {
            folder: rig.expand(folder),
            platform: platform.to_string(),
        });
    }
    if let Some(inner) = inside("syncSaves(") {
        // `"<arg>", <path>`: the arg is a JSON string, the path one too when it is empty or relative, else raw.
        let mut words = serde_json::Deserializer::from_str(inner).into_iter::<String>();
        let arg = words
            .next()
            .ok_or_else(|| format!("no arg in {label:?}"))?
            .map_err(|e| format!("{label:?}: {e}"))?;
        let rest = inner[words.byte_offset()..]
            .strip_prefix(", ")
            .ok_or_else(|| format!("no path in {label:?}"))?;
        let path = if rest.starts_with('"') {
            serde_json::from_str::<String>(rest).map_err(|e| format!("{label:?}: {e}"))?
        } else {
            rig.expand(rest)
        };
        return Ok(Call::SyncSaves { arg, path });
    }
    if let Some(inner) = inside("toggleGamesSync(") {
        let word: String = serde_json::from_str(inner).map_err(|e| format!("{label:?}: {e}"))?;
        return Ok(Call::Toggle {
            path_or_action: rig.expand(&word),
        });
    }
    Err(format!("no action for {label:?}"))
}

impl Call {
    fn aborted(&self) -> bool {
        matches!(
            self,
            Call::Repair { aborted: true } | Call::Uninstall { aborted: true }
        )
    }

    fn op(&self) -> &'static str {
        match self {
            Call::Repair { .. } => "legendary_repair",
            Call::Uninstall { .. } => "legendary_uninstall",
            Call::ForceUninstall => "legendary_force_uninstall",
            Call::Import { .. } => "legendary_import",
            Call::SyncSaves { .. } => "legendary_sync_saves",
            Call::Toggle { .. } => "legendary_egl_sync",
            Call::DefaultSavePath => "legendary_default_save_path",
        }
    }

    /// The op's first argument.
    fn argument(&self) -> Value {
        match self {
            Call::Repair { .. }
            | Call::Uninstall { .. }
            | Call::ForceUninstall
            | Call::DefaultSavePath => {
                json!({ "appName": APP })
            }
            Call::Import { folder, platform } => {
                json!({ "appName": APP, "folderPath": folder, "platform": platform })
            }
            Call::SyncSaves { arg, path } => {
                json!({ "appName": APP, "arg": arg, "path": path })
            }
            Call::Toggle { path_or_action } => json!({ "pathOrAction": path_or_action }),
        }
    }
}

/// What a call answered: its result, or the error text the op answered.
enum Outcome {
    Result(Value),
    Threw(String),
}

fn run_call(rig: &Rig, call: &Call) -> Outcome {
    let args = vec![call.argument(), host()];
    let answered = if !call.aborted() {
        dispatch_sync(call.op(), &args, &rig.ctx)
    } else {
        std::thread::scope(|scope| {
            let running = scope.spawn(|| dispatch_sync(call.op(), &args, &rig.ctx));
            // The run delivers its first piece and then waits to be ended; abort it then, as the TS registry's
            // `call(id)` did mid-delivery.
            let started = Instant::now();
            while rig.runner.held_runs() == 0 {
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

/// The text Rust logs for a golden log line: the golden's, except the force-uninstall `catch`'s, which the TS wrote
/// with the config path and the JS error it caught for a run that failed after it ran; Rust reads the run's result and
/// words that failure as a failed removal (`legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error`).
fn expected_log(golden: &str) -> String {
    // `legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error`: the run exited 1.
    if golden.starts_with("Error reading <CONFIG>/installed.json, could not complete operation: ") {
        return format!("Failed to remove {APP} from installed.json: Process exited with code 1");
    }
    // `legendary-default-save-path-logs-no-path`: the default save path op names no path and no JS error.
    for (prefix, fixed) in DEFAULT_SAVE_PATH_LINES {
        if golden.starts_with(prefix) {
            return fixed.to_string();
        }
    }
    golden.to_string()
}

/// The golden of an import as the Rust op is held to it after `legendary-import-error-lines-are-newline-joined`
/// (91.2-22; the goldens are not edited): the TS appended the `ERROR:` lines of stderr to the run's error with nothing
/// between them, the op puts a newline between the run's error and each line, and the `Failed to import` log line
/// carries the same text. The run's own part is what the recorded error holds before the lines it ended with; an
/// error that does not end with them is kept whole, so a golden edited to anything else still fails. A clean import
/// answers no `error` key (`legendary-import-answers-no-empty-error`), where the golden holds an empty text.
fn with_import_deltas(mut top: Value) -> Value {
    let is_import = top["calls"][0]["call"]
        .as_str()
        .is_some_and(|label| label.starts_with("importGame("));
    if is_import && top["calls"][0]["result"]["error"] == "" {
        if let Some(result) = top["calls"][0]["result"].as_object_mut() {
            result.remove("error");
        }
    }
    let recorded = top["calls"][0]["result"]["error"]
        .as_str()
        .filter(|error| !error.is_empty())
        .map(str::to_string);
    if let (true, Some(recorded)) = (is_import, recorded) {
        let stderr = top["calls"][0]["result"]["stderr"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let lines = import_error_lines(&stderr);
        let run_error = recorded.strip_suffix(&lines.concat()).unwrap_or(&recorded);
        let mut parts: Vec<&str> = vec![run_error];
        parts.extend(lines);
        let now = parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        top["calls"][0]["result"]["error"] = json!(now);
        let was = format!("Failed to import {APP}: {recorded}");
        for line in top["logs"].as_array_mut().into_iter().flatten() {
            if line["text"] == was {
                line["text"] = json!(format!("Failed to import {APP}: {now}"));
            }
        }
    }
    top
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = with_import_deltas(golden.to_value());
    check(top["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 23] = [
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
        "wineCalls",
        "legendaryRuns",
        "installedJsonAfter",
    ];
    for key in top.as_object().ok_or("the case is not an object")?.keys() {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }

    let aborted = top.get("abortCalls").is_some();
    let default_flow = top["flow"] == DEFAULT_SAVE_PATH_FLOW;
    let mut rig = rig(&top, aborted);
    let probes = default_flow.then(|| install_default_save_path_stand_ins(&mut rig, &top));
    let third_party_before = ctx_file(&rig, "third-party-installed.json");
    let calls = top["calls"].as_array().ok_or("no calls")?;
    // The default save path cases may ask twice (the run-twice case); every other case is one call.
    check(calls.len() == 1 || default_flow, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let label = calls[0]["call"].as_str().ok_or("a call's label")?;
    let call = parse_label(&rig, label)?;
    check(call.aborted() == aborted, || {
        "the abort facet and the label disagree".to_string()
    })?;

    // The result. Where the TS threw a validation error the op answers its fixed `<op>:bad-args`
    // (`legendary-thrown-validation-is-bad-args`); `forceUninstall` answers nothing, which is `null`.
    let refused_arg = REFUSED_ARG_CASES.contains(&id);
    let never_loaded = id == NEVER_LOADED_CASE;
    // The state before the call: a refused sync leaves it as it was (the TS loaded the game's entry while it ran).
    let state_before = state_snapshot(&rig.ctx);
    let rev_before = rig.ctx.library().rev;
    if default_flow {
        // Each call answers the golden's path (the profile's real home in place of `<HOME>`).
        for golden_call in calls {
            let want = rig.expand(golden_call["result"].as_str().ok_or("a call's result")?);
            check(golden_call.get("threw").is_none(), || {
                format!("{label}: the TS threw, the replay does not compare it")
            })?;
            match run_call(&rig, &call) {
                // `legendary-default-save-path-failed-run-is-an-error`: the TS answered, the op fails.
                Outcome::Threw(error) if id == FAILED_SAVE_PATH_RUN_CASE => {
                    check(error == "legendary_default_save_path:failed", || {
                        format!("{label}: the op threw {error:?}, not its fixed failure")
                    })?
                }
                Outcome::Result(got) if id == FAILED_SAVE_PATH_RUN_CASE => {
                    return Err(format!("{label}: a failed run answered {got}"))
                }
                Outcome::Result(got) => check(got == json!(want), || {
                    format!("{label}: result {got}, golden {want:?}")
                })?,
                Outcome::Threw(error) => {
                    return Err(format!("{label}: the TS answered, Rust threw {error:?}"))
                }
            }
        }
    } else {
        match (
            run_call(&rig, &call),
            calls[0].get("threw"),
            calls[0].get("result"),
        ) {
            // `legendary-sync-saves-arg-can-name-any-legendary-flag`: the TS ran, the op refuses.
            (Outcome::Threw(error), None, Some(_)) if refused_arg => {
                check(error == format!("{}:bad-args", call.op()), || {
                    format!("{label}: the op answered {error:?}, not its refusal")
                })?
            }
            (Outcome::Result(got), _, _) if refused_arg => {
                return Err(format!(
                    "{label}: the op ran with a word outside the sync options: {got}"
                ))
            }
            // `legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it`: the TS rejected after the
            // run, the op answers the run's own result, the one a clean uninstall of the same run answers.
            (Outcome::Result(got), Some(_), _) if never_loaded => {
                let want = golden_of(CLEAN_UNINSTALL_CASE).to_value()["calls"][0]["result"].clone();
                check(got == want, || {
                    format!("{label}: result {got}, a clean uninstall answers {want}")
                })?
            }
            (Outcome::Threw(error), Some(_), _) if never_loaded => {
                return Err(format!(
                    "{label}: the TS threw after the run, the op still answers {error:?}"
                ))
            }
            (Outcome::Threw(error), Some(_), _) => {
                check(error == format!("{}:bad-args", call.op()), || {
                    format!("{label}: the TS threw, Rust answered {error:?}")
                })?
            }
            (Outcome::Threw(error), None, _) => {
                return Err(format!("{label}: the TS answered, Rust threw {error:?}"))
            }
            (Outcome::Result(_), Some(_), _) => {
                return Err(format!("{label}: the TS threw, Rust answered"))
            }
            (Outcome::Result(got), None, want) => {
                // `legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`: the word alone is no failure.
                let want = if id == EGL_LOWERCASE_CASE {
                    json!(EGL_LOWERCASE_ANSWER)
                } else {
                    want.cloned().unwrap_or(Value::Null)
                };
                check(got == want, || {
                    format!("{label}: result {got}, golden {want}")
                })?
            }
        }
    }
    // Dropping the never-loaded title from the installed set is a library write: it moves `rev`.
    if never_loaded {
        let rev_after = rig.ctx.library().rev;
        check(rev_after > rev_before, || {
            format!("the installed set changed without a new rev (rev {rev_before} -> {rev_after})")
        })?;
    }
    // The caller's `addShortcuts` of an import loads the game's info into the library (`import-post-steps-run-in-ts`).
    if matches!(call, Call::Import { .. }) {
        gamelib_legendary::library::game_info(&rig.ctx, APP, false).expect("the game's file reads");
    }

    // Every call the runner saw, in order, in the shape the TS recorded; and every scripted step used. The run the TS
    // rejected after it ran is a run that exited 1 here.
    check(rig.runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.runner.misses())
    })?;
    if refused_arg {
        // Nothing ran: the op refused the word before it built a command.
        check(rig.runner.calls().is_empty(), || {
            format!(
                "a refused sync reached the runner: {:?}",
                rig.runner.calls()
            )
        })?;
    } else {
        check(rig.runner.unconsumed().is_empty(), || {
            format!("unconsumed script steps: {:?}", rig.runner.unconsumed())
        })?;
        let want_calls = expand_runner_calls(&rig, &top["runnerCalls"]);
        let got_calls = Value::Array(rig.runner.calls());
        check(got_calls == want_calls, || {
            format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
        })?;
    }

    // What else the TS did: the shortcut calls are the TS caller's (`uninstall-post-steps-run-in-ts`,
    // `import-post-steps-run-in-ts`) and nothing else is asked of Rust, run as a process, stored or sent on the bus.
    for ask in top["rustInvocations"]
        .as_array()
        .ok_or("no rustInvocations")?
    {
        check(
            matches!(
                ask[0].as_str(),
                Some("shortcuts_remove" | "shortcuts_steam_remove" | "shortcuts_add")
            ),
            || format!("the golden asks Rust for {}", ask[0]),
        )?;
    }
    for facet in ["spawnCalls", "processCalls", "storeWrites", "bus"] {
        check(top[facet].as_array().is_some_and(Vec::is_empty), || {
            format!("{facet} is not empty in the golden")
        })?;
    }

    // What the renderer was sent.
    // The never-loaded title's refresh is the one a clean uninstall of the same run sends (the TS never sent it).
    let clean = golden_of(CLEAN_UNINSTALL_CASE).to_value();
    let frontend_of = if never_loaded { &clean } else { &top };
    let want_frontend: Vec<Value> = frontend_of["frontend"]
        .as_array()
        .ok_or("no frontend")?
        .to_vec();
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

    // The log lines, in order. The lowercase-`error` sync logs no error line any more: its stderr was not a failure
    // (`legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`).
    let mut want_logs = top["logs"].as_array().ok_or("no logs")?.clone();
    if id == EGL_LOWERCASE_CASE {
        let last = want_logs.pop();
        check(last.is_some_and(|l| l["level"] == "error"), || {
            "the golden's last line is not the error line the op no longer logs".to_string()
        })?;
    }
    // `legendary-repair-logs-its-end` (91.2-19, D-40): a repair that ends with no error and no abort logs one Info line
    // saying so, after the lines the run itself caused.
    if matches!(call, Call::Repair { .. })
        && calls[0]["result"].get("error").is_none()
        && calls[0]["result"].get("abort").is_none()
    {
        want_logs.push(json!({
            "level": "info",
            "prefix": "Legendary",
            "text": format!("Finished repairing {APP}"),
        }));
    }
    let want_logs = &want_logs;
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
                && *text == expected_log(want_text),
            || format!("log {text:?} at {level:?} ({prefix:?}), golden {want_text:?}"),
        )?;
        // Prohibition 1: no path and no URL in a line.
        check(!text.contains(&root_text) && !text.contains("://"), || {
            format!("log line carries a path or a URL: {text:?}")
        })?;
    }

    // `third-party-installed.json` afterwards.
    // The one case that removed an app the list does not hold expects the list as the seed had it.
    let file = ctx_file(&rig, "third-party-installed.json");
    let want_file = if id == UNLISTED_REMOVAL_CASE {
        &third_party_before
    } else {
        &top["files"]["third-party-installed.json"]
    };
    check(&file == want_file, || {
        format!("third-party-installed.json holds {file}, expected {want_file}")
    })?;

    // The Epic Games Launcher's manifests folder: what the TS probed (`existsSync`, then `mkdirSync` when it was
    // absent). Off Windows it is never touched.
    let created = rig.ctx.paths.egl_manifests_dir.exists() && top["fsProbes"][0]["answer"] != true;
    match top.get("fsProbes").and_then(Value::as_array) {
        Some(probes) => {
            // `legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`: an unlink makes no folder.
            let unlink_case = id == EGL_WINDOWS_UNLINK_CASE;
            let want_created = probes.iter().any(|p| p["call"] == "mkdirSync") && !unlink_case;
            check(created == want_created, || {
                format!("the manifests folder was created: {created}, golden probes {probes:?}")
            })?;
            check(
                rig.ctx.paths.egl_manifests_dir.exists() != unlink_case,
                || "the manifests folder is not there exactly when the call needed it".to_string(),
            )?;
        }
        None => check(!rig.ctx.paths.egl_manifests_dir.exists(), || {
            "a case with no probes touched the manifests folder".to_string()
        })?,
    }

    // The state, ordered: keys and number text count.
    let want_state = if refused_arg {
        state_before
    } else if never_loaded {
        // The recorded state holds the title in the installed set (the TS threw before it dropped it); the op drops it.
        let mut state = expand_json(&rig, golden.get("state").ok_or("no state")?);
        if let Json::Obj(fields) = &mut state {
            fields.insert_js("installedGames", Json::Arr(Vec::new()));
        }
        state
    } else {
        expand_json(&rig, golden.get("state").ok_or("no state")?)
    };
    let got_state = state_snapshot(&rig.ctx);
    check(got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(&want_state))
        )
    })?;

    // The abort ids of an aborted run.
    if let Some(want) = top.get("abortCalls") {
        let got = json!(rig.runner.aborted_ids());
        check(*want == got, || format!("abort calls {got}, golden {want}"))?;
    }
    if let Some(probes) = &probes {
        compare_default_save_path(&rig, &top, probes)?;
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

/// The cases this file replays: every flow but install and update.
fn replayed_ids() -> Vec<String> {
    all_ids()
        .into_iter()
        .filter(|id| !id.starts_with("flows--install--") && !id.starts_with("flows--update--"))
        .collect()
}

/// The install and update cases `golden_flows_install.rs` replays.
fn install_file_ids() -> Vec<String> {
    all_ids()
        .into_iter()
        .filter(|id| id.starts_with("flows--install--") || id.starts_with("flows--update--"))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// The changeGameInstallPath cases of golden/library_runner
// ---------------------------------------------------------------------------------------------------------

fn library_runner_golden_of(id: &str) -> Json {
    let path = golden_dir("library_runner").join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

fn change_path_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(golden_dir("library_runner"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n.starts_with(CHANGE_PATH_PREFIX))
        .collect();
    ids.sort();
    ids
}

/// `getGameInfo("<app>")` and `changeGameInstallPath("<app>", <path>)` of a case's `calls`.
fn app_of(label: &str) -> Result<String, String> {
    let inner = label
        .split_once('(')
        .ok_or_else(|| format!("no arguments in {label:?}"))?
        .1;
    let mut words = serde_json::Deserializer::from_str(inner).into_iter::<String>();
    words
        .next()
        .ok_or_else(|| format!("no app in {label:?}"))?
        .map_err(|e| format!("{label:?}: {e}"))
}

/// One `changeGameInstallPath` case of `golden/library_runner` against the Rust op: the library entry and installed
/// record take the path (a warning for each that is missing), and `legendary move <app> <dirname> --skip-move` runs.
fn replay_change_path_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = golden.to_value();
    check(
        top["case"] == id && top["fn"] == "changeGameInstallPath",
        || "the case is not this replay's".to_string(),
    )?;
    for key in top.as_object().ok_or("the case is not an object")?.keys() {
        check(
            [
                "case",
                "fn",
                "seed",
                "calls",
                "runnerCalls",
                "rustInvocations",
                "storeWrites",
                "frontend",
                "logs",
                "state",
            ]
            .contains(&key.as_str()),
            || format!("the golden has a facet this replay does not compare: {key}"),
        )?;
    }
    // What the oracle scripted: the `move` step, answered by a transcript of a good run or, for the runner-error case,
    // of a failing one.
    let transcript = if id.ends_with("--runner-error-is-logged") {
        "install-unknown-app"
    } else {
        "move-skip-move"
    };
    let rig = build_rig(
        "library_runner",
        top["seed"].as_str().ok_or("seed")?,
        &serde_json::Map::new(),
        vec![RunnerScriptStep::for_subcommand("move", transcript)],
        false,
        true,
    );
    gamelib_legendary::library::init(&rig.ctx);

    let calls = top["calls"].as_array().ok_or("no calls")?;
    let (last, before) = calls.split_last().ok_or("no calls")?;
    // `getGameInfo` before the change loads the entry the change then updates.
    for call in before {
        let label = call["call"].as_str().ok_or("a call's label")?;
        let app = app_of(label)?;
        let info = dispatch_sync(
            "legendary_game_info",
            &[json!({ "appName": app })],
            &rig.ctx,
        )
        .map_err(|e| format!("{label}: {e}"))?;
        check(info["install"]["install_path"] == call["result"], || {
            format!(
                "{label}: install path {}, golden {}",
                info["install"]["install_path"], call["result"]
            )
        })?;
    }
    let label = last["call"].as_str().ok_or("a call's label")?;
    let app = app_of(label)?;
    let new_path = rig.expand("<HOME>/Games/Moved/Oracle Normal");
    check(label.ends_with("<HOME>/Games/Moved/Oracle Normal)"), || {
        format!("{label}: the replay moves to another path than the golden's")
    })?;
    let got = dispatch_sync(
        "legendary_change_install_path",
        &[json!({ "appName": app, "newPath": new_path }), host()],
        &rig.ctx,
    )
    .map_err(|e| format!("{label}: Rust threw {e:?}"))?;
    check(got == Value::Null, || format!("{label}: answered {got}"))?;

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
    for facet in ["rustInvocations", "storeWrites", "frontend"] {
        check(top[facet].as_array().is_some_and(Vec::is_empty), || {
            format!("{facet} is not empty in the golden")
        })?;
    }
    check(rig.emitter.pushed().is_empty(), || {
        "the op sent the renderer a message".to_string()
    })?;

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
        check(!text.contains(&root_text) && !text.contains("://"), || {
            format!("log line carries a path or a URL: {text:?}")
        })?;
    }

    let want_state = expand_json(&rig, golden.get("state").ok_or("no state")?);
    let got_state = state_snapshot(&rig.ctx);
    check(got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(&want_state))
        )
    })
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

/// The two replay files together compare every `golden/flows` case exactly once: this one the cases of every flow but
/// install and update, `golden_flows_install.rs` those two. The floors are read from both and sum to the manifest.
#[test]
fn the_two_replays_cover_the_manifest_once() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, MANIFEST_COUNT, "MANIFEST count");
    assert_eq!(floor, MANIFEST_COUNT, "MANIFEST floor");
    let all = all_ids();
    assert_eq!(all.len(), MANIFEST_COUNT, "case files on disk");

    let mine = replayed_ids();
    let theirs = install_file_ids();
    assert_eq!(mine.len(), REPLAYED_FLOOR, "cases replayed here");
    assert_eq!(
        theirs.len(),
        INSTALL_FILE_FLOOR,
        "cases the install file replays"
    );
    assert_eq!(REPLAYED_FLOOR + INSTALL_FILE_FLOOR, MANIFEST_COUNT);
    assert!(
        mine.iter().all(|id| !theirs.contains(id)),
        "a case is replayed by both files"
    );
    let mut union: Vec<String> = mine.iter().chain(theirs.iter()).cloned().collect();
    union.sort();
    assert_eq!(union, all, "a case is replayed by neither file");

    // The other file's own floor is the one named here, and it replays the flows named here.
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("golden_flows_install.rs"),
    )
    .unwrap();
    assert!(
        source.contains(&format!(
            "const REPLAYED_FLOOR: usize = {INSTALL_FILE_FLOOR};"
        )),
        "golden_flows_install.rs has another floor than {INSTALL_FILE_FLOOR}"
    );
    assert!(
        source.contains(&format!("const MANIFEST_COUNT: usize = {MANIFEST_COUNT};")),
        "golden_flows_install.rs counts another manifest"
    );
    for id in &mine {
        let flow = golden_of(id).to_value()["flow"].clone();
        assert!(
            [
                "repair",
                "uninstall",
                "importGame",
                "syncSaves",
                "forceUninstall",
                "toggleGamesSync",
                DEFAULT_SAVE_PATH_FLOW
            ]
            .iter()
            .any(|f| flow == *f
                || flow
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(f))),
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
        (
            "an ask of Rust",
            vec!["rustInvocations"],
            Json::from(json!([["launch_epic_service_offline", [null]]])),
        ),
        (
            "a process the TS ran",
            vec!["processCalls"],
            Json::from(json!([{ "command": "lipo" }])),
        ),
    ] {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}

fn replay_ok(id: &str) -> Json {
    let golden = golden_of(id);
    replay_case(id, &golden).unwrap_or_else(|e| panic!("{id}: {e}"));
    golden
}

fn refused(id: &str, golden: &Json, path: &[&str], with: Json, what: &str) {
    assert!(
        replay_case(id, &planted(golden, path, with)).is_err(),
        "{id}: a planted mismatch in {what} was not seen"
    );
}

#[test]
fn a_planted_mismatch_in_the_uninstall_cases_fails_the_replay() {
    // A clean uninstall marks the title not installed, drops it from the installed set and refreshes the library.
    let id = "flows--uninstall--capture-title";
    let golden = replay_ok(id);
    refused(
        id,
        &golden,
        &["frontend"],
        Json::from(json!([])),
        "the refresh message",
    );
    refused(
        id,
        &golden,
        &["runnerCalls", "0", "commandParts", "2"],
        text("--keep-files"),
        "the argv",
    );
    refused(
        id,
        &golden,
        &["runnerCalls", "0", "logMessagePrefix"],
        text("Removing"),
        "the message prefix",
    );
    refused(
        id,
        &golden,
        &["state", "installedGames"],
        Json::from(json!([["x", {}]])),
        "the installed set",
    );
    // An aborted or failed run keeps the install but still refreshes.
    for id in [
        "flows--uninstall--abort-keeps-the-install",
        "flows--uninstall--runner-error-keeps-the-install",
    ] {
        let golden = replay_ok(id);
        refused(
            id,
            &golden,
            &["frontend"],
            Json::from(json!([])),
            "the refresh message",
        );
    }
    let abort = "flows--uninstall--abort-keeps-the-install";
    let golden = golden_of(abort);
    refused(
        abort,
        &golden,
        &["abortCalls"],
        Json::from(json!(["other"])),
        "the abort id",
    );
    // The never-loaded title resolves like a clean uninstall: its refresh and the installed set it leaves are compared,
    // and a run that was never made would not be.
    let never = golden_of(NEVER_LOADED_CASE);
    replay_case(NEVER_LOADED_CASE, &never).unwrap_or_else(|e| panic!("{e}"));
    refused(
        NEVER_LOADED_CASE,
        &never,
        &["runnerCalls", "0", "commandParts", "2"],
        text("--keep-files"),
        "the argv",
    );
    refused(
        NEVER_LOADED_CASE,
        &never,
        &["state", "library"],
        Json::from(json!([["x", {}]])),
        "the library entries",
    );
    refused(
        NEVER_LOADED_CASE,
        &never,
        &["logs"],
        Json::from(json!([])),
        "the log lines",
    );
    // A third-party title runs nothing and rewrites the list; an app the list does not hold leaves it as it was.
    for id in [
        "flows--uninstall--third-party-app-removes-its-entry",
        UNLISTED_REMOVAL_CASE,
    ] {
        let golden = replay_ok(id);
        if id != UNLISTED_REMOVAL_CASE {
            refused(
                id,
                &golden,
                &["files", "third-party-installed.json"],
                text("[[\"x\",\"Windows\"]]"),
                "the third-party file",
            );
        }
        refused(
            id,
            &golden,
            &["frontend"],
            Json::from(json!([{ "channel": "refreshLibrary", "payload": "legendary" }])),
            "a refresh a third-party uninstall does not send",
        );
    }
}

/// `third-party-remove-of-an-absent-app-drops-the-last-entry`: the TS recorded the list emptied, the replay expects
/// the seed's list untouched, and the delta is real only while those two differ.
#[test]
fn an_uninstall_of_an_unlisted_app_leaves_the_list_as_the_seed_had_it() {
    let golden = golden_of(UNLISTED_REMOVAL_CASE).to_value();
    assert_eq!(golden["files"]["third-party-installed.json"], "[]");
    let rig = rig_over(&golden, false, false);
    assert_eq!(
        ctx_file(&rig, "third-party-installed.json"),
        json!(r#"[["OtherThirdPartyApp","Windows"]]"#)
    );
    replay_ok(UNLISTED_REMOVAL_CASE);
}

#[test]
fn a_planted_mismatch_in_the_force_uninstall_and_import_cases_fails_the_replay() {
    let keep = "flows--forceuninstall--keeps-the-files-and-refreshes-the-library";
    let golden = replay_ok(keep);
    refused(
        keep,
        &golden,
        &["frontend"],
        Json::from(json!([])),
        "the refresh message",
    );
    refused(
        keep,
        &golden,
        &["runnerCalls", "0", "commandParts", "3"],
        text("--force"),
        "the argv",
    );
    refused(
        keep,
        &golden,
        &["runnerCalls", "0", "logMessagePrefix"],
        text("Uninstalling"),
        "the message prefix",
    );

    // The failing run: a log line and no refresh.
    let failing = FAILING_RUN_CASE;
    let golden = replay_ok(failing);
    refused(
        failing,
        &golden,
        &["frontend"],
        Json::from(json!([{ "channel": "refreshLibrary", "payload": "legendary" }])),
        "a refresh after a failing run",
    );
    refused(
        failing,
        &golden,
        &["logs"],
        Json::from(json!([])),
        "the log line",
    );
    // The run started, so its call is compared now (it was a run that could not start before 91.1-16).
    refused(
        failing,
        &golden,
        &["runnerCalls", "0", "commandParts", "3"],
        text("--force"),
        "the argv",
    );

    // The import's `error` is every `ERROR:` line joined with a newline (`legendary-import-error-lines-are-newline-joined`; the
    // recorded golden joins them with nothing), and is set only when there is one (`legendary-import-answers-no-empty-error`;
    // the recorded golden answers an empty text for a clean import).
    let joined = "flows--import--error-lines-are-joined-without-a-separator";
    let golden = replay_ok(joined);
    refused(
        joined,
        &golden,
        &["calls", "0", "result", "error"],
        text("[cli] ERROR: first problem"),
        "the joined error",
    );
    let clean = "flows--import--capture-title";
    let golden = replay_ok(clean);
    assert_eq!(golden.to_value()["calls"][0]["result"]["error"], "");
    refused(
        clean,
        &golden,
        &["calls", "0", "result", "error"],
        text("x"),
        "an error on a clean import",
    );
    refused(
        clean,
        &golden,
        &["runnerCalls", "0", "commandParts", "3"],
        text("--skip-dlcs"),
        "the argv",
    );
    refused(
        clean,
        &golden,
        &["logs"],
        Json::from(json!([])),
        "the `Importing` line",
    );
    refused(
        clean,
        &golden,
        &["runnerCalls", "0", "logWriters", "0", "type"],
        text("install"),
        "the log writer",
    );
}

#[test]
fn a_planted_mismatch_in_the_sync_saves_cases_fails_the_replay() {
    // The `arg` is a parameter right after the app name; a word with a space is one argument, a word with no dash is
    // dropped, and a repeated key keeps its first place and takes the path.
    let accept = "flows--syncsaves--accept-path-collects-the-output";
    let golden = replay_ok(accept);
    refused(
        accept,
        &golden,
        &["runnerCalls", "0", "commandParts", "2"],
        text("--other"),
        "the argv",
    );
    refused(
        accept,
        &golden,
        &["runnerCalls", "0", "observes"],
        Json::Bool(false),
        "whether the run is observed",
    );
    refused(
        accept,
        &golden,
        &["calls", "0", "result"],
        text("x"),
        "the collected output",
    );
    refused(
        accept,
        &golden,
        &["runnerCalls", "0", "logMessagePrefix"],
        text("Syncing saves for x"),
        "the message prefix",
    );
    // A word outside the sync options is refused and runs nothing (`legendary-sync-saves-arg-can-name-any-legendary-
    // flag`): the replay compares what the case still holds, the renderer messages and the log lines, and a run that
    // reached the runner fails it.
    for id in REFUSED_ARG_CASES {
        let golden = replay_ok(id);
        refused(
            id,
            &golden,
            &["logs"],
            Json::from(
                json!([{ "level": "error", "prefix": "Legendary", "text": "Failed to sync saves for x: y" }]),
            ),
            "a log line a refused sync never writes",
        );
        refused(
            id,
            &golden,
            &["frontend"],
            Json::from(json!([{ "channel": "refreshLibrary", "payload": "legendary" }])),
            "a renderer message a refused sync never sends",
        );
    }
    // No path answers its text and a log line, and runs nothing.
    let none = "flows--syncsaves--no-path";
    let golden = replay_ok(none);
    refused(
        none,
        &golden,
        &["calls", "0", "result"],
        text("x"),
        "the answer",
    );
    refused(
        none,
        &golden,
        &["logs"],
        Json::from(json!([])),
        "the log line",
    );
    // A relative path is refused before anything runs.
    let relative = "flows--syncsaves--a-relative-path-throws";
    let golden = replay_ok(relative);
    refused(
        relative,
        &golden,
        &["calls", "0"],
        Json::from(
            json!({ "call": "syncSaves(\"--skip-upload\", \"relative/saves\")", "result": "x" }),
        ),
        "a refusal that is an answer",
    );
    // A run that failed still answers what it printed, and logs the failure.
    let failed = "flows--syncsaves--runner-error-still-returns-the-collected-output";
    let golden = replay_ok(failed);
    refused(
        failed,
        &golden,
        &["logs"],
        Json::from(json!([])),
        "the failure's log line",
    );
}

#[test]
fn a_planted_mismatch_in_the_egl_sync_cases_fails_the_replay() {
    for id in [
        "flows--togglegamessync--unlink",
        "flows--togglegamessync--enable-with-a-valid-prefix",
        "flows--togglegamessync--windows-enable-creates-the-manifests-folder",
    ] {
        let golden = replay_ok(id);
        refused(
            id,
            &golden,
            &["runnerCalls", "0", "abortId"],
            text("other"),
            "the abort id",
        );
        refused(
            id,
            &golden,
            &["runnerCalls", "0", "commandParts", "1"],
            text("--other"),
            "the argv",
        );
        refused(
            id,
            &golden,
            &["calls", "0", "result"],
            text("Error"),
            "the answer",
        );
        refused(
            id,
            &golden,
            &["logs"],
            Json::from(json!([])),
            "the stdout line",
        );
    }
    // The manifests folder: probed, and created only when it was absent.
    let creates = "flows--togglegamessync--windows-enable-creates-the-manifests-folder";
    let golden = golden_of(creates);
    refused(
        creates,
        &golden,
        &["fsProbes", "0", "answer"],
        Json::Bool(true),
        "a manifests folder that was there",
    );
    refused(
        creates,
        &golden,
        &["fsProbes"],
        Json::from(json!([{ "call": "existsSync", "answer": false }])),
        "the missing mkdir",
    );
    let present = "flows--togglegamessync--windows-enable-with-the-manifests-folder-present";
    let golden = replay_ok(present);
    refused(
        present,
        &golden,
        &["fsProbes"],
        Json::from(json!([
            { "call": "existsSync", "answer": true },
            { "call": "mkdirSync" }
        ])),
        "a folder created that was there",
    );
    // An invalid prefix answers `Error` and runs nothing; an `ERROR` and an `error` in stderr are errors.
    let invalid = "flows--togglegamessync--enable-with-an-invalid-prefix";
    let golden = replay_ok(invalid);
    refused(
        invalid,
        &golden,
        &["calls", "0", "result"],
        text("x"),
        "the answer",
    );
    for id in [
        "flows--togglegamessync--stderr-with-ERROR-is-an-error",
        "flows--togglegamessync--stderr-with-lowercase-error-is-an-error",
        "flows--togglegamessync--runner-error",
        "flows--togglegamessync--success-text-is-stdout-dash-stderr",
    ] {
        let golden = replay_ok(id);
        refused(
            id,
            &golden,
            &["logs", "0", "level"],
            text("warning"),
            "a log level",
        );
    }
}

/// Every case of every other flow replays; the count is the cases of those flows on disk.
#[test]
fn every_golden_flows_other_case_replays() {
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

/// The four `changeGameInstallPath` cases of `golden/library_runner` (91-13 left them to this plan).
#[test]
fn every_golden_library_runner_change_path_case_replays() {
    let ids = change_path_ids();
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_change_path_case(id, &library_runner_golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!(
        "golden library_runner change path: compared {} floor {CHANGE_PATH_FLOOR}",
        ids.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        ids.len(),
        failures.join("\n\n")
    );
    assert!(ids.len() >= CHANGE_PATH_FLOOR, "fewer cases than the floor");
}

#[test]
fn a_planted_mismatch_in_the_change_path_cases_fails_the_replay() {
    let id = "library_runner--changegameinstallpath--updates-memory-and-runs-move-skip-move";
    let golden = library_runner_golden_of(id);
    replay_change_path_case(id, &golden).unwrap_or_else(|e| panic!("{e}"));
    for (what, path, with) in [
        (
            "the new base path of the argv",
            vec!["runnerCalls", "0", "commandParts", "2"],
            text("<HOME>/Games/Moved/Oracle Normal"),
        ),
        (
            "the skip-move flag",
            vec!["runnerCalls", "0", "commandParts", "3"],
            text("--other"),
        ),
        (
            "the abort id",
            vec!["runnerCalls", "0", "abortId"],
            text("other"),
        ),
        (
            "the library entry's install path",
            vec!["state", "library", "0", "1", "install", "install_path"],
            text("/elsewhere"),
        ),
        (
            "the installed record's install path",
            vec!["state", "installedGames", "0", "1", "install_path"],
            text("/elsewhere"),
        ),
        (
            "a log line",
            vec!["logs"],
            Json::from(json!([{ "level": "warning", "prefix": "Legendary", "text": "x" }])),
        ),
    ] {
        assert!(
            replay_change_path_case(id, &planted(&golden, &path, with)).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
    let warns =
        "library_runner--changegameinstallpath--unknown-game-warns-twice-and-still-runs-move";
    let golden = library_runner_golden_of(warns);
    replay_change_path_case(warns, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_change_path_case(
        warns,
        &planted(
            &golden,
            &["logs", "1", "text"],
            text("library game info not found in changeGameInstallPath for NotInstalled")
        )
    )
    .is_err());
    let error = "library_runner--changegameinstallpath--runner-error-is-logged";
    let golden = library_runner_golden_of(error);
    replay_change_path_case(error, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        replay_change_path_case(error, &planted(&golden, &["logs"], Json::from(json!([]))))
            .is_err()
    );
}

/// The ops hold what reaches legendary's command line to what the TS schemas accept and a little more, and say so with
/// the fixed `<op>:bad-args`, before anything runs.
#[test]
fn the_ops_refuse_arguments_legendary_would_misread() {
    let golden = golden_of(TRACER).to_value();
    let rig = rig(&golden, false);
    let home = rig.home_text();
    let saves = format!("{home}/Saves");
    let long_arg = "-".repeat(65);
    let cases: Vec<(&str, Value)> = vec![
        ("legendary_repair", json!({ "appName": "--help" })),
        ("legendary_repair", json!({ "appName": "" })),
        ("legendary_repair", json!({ "appName": "a/b" })),
        ("legendary_repair", json!({ "appName": APP, "extra": true })),
        ("legendary_uninstall", json!({ "appName": "-y" })),
        ("legendary_force_uninstall", json!({ "appName": "a/b" })),
        (
            "legendary_import",
            json!({ "appName": APP, "folderPath": "relative", "platform": "Windows" }),
        ),
        (
            "legendary_import",
            json!({ "appName": APP, "folderPath": saves, "platform": "Linux" }),
        ),
        (
            "legendary_import",
            json!({ "appName": "-x", "folderPath": saves, "platform": "Mac" }),
        ),
        (
            "legendary_import",
            json!({ "appName": APP, "folderPath": format!("{saves}\0"), "platform": "Mac" }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": long_arg, "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "subcommand", "path": saves }),
        ),
        // T-91.1-39: only legendary's five sync options are an `arg`.
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "--force", "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "--save-path", "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "-y", "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "", "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "appName", "path": saves }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": APP, "arg": "--skip-upload", "path": "relative" }),
        ),
        (
            "legendary_sync_saves",
            json!({ "appName": "a/b", "arg": "--skip-upload", "path": saves }),
        ),
        (
            "legendary_egl_sync",
            json!({ "pathOrAction": "x".repeat(4097) }),
        ),
        ("legendary_egl_sync", json!({ "pathOrAction": "a\0b" })),
        ("legendary_egl_sync", json!({ "path": "unlink" })),
        (
            "legendary_change_install_path",
            json!({ "appName": APP, "newPath": "relative/path" }),
        ),
        (
            "legendary_change_install_path",
            json!({ "appName": "-x", "newPath": saves }),
        ),
    ];
    for (op, arg) in cases {
        assert_eq!(
            dispatch_sync(op, &[arg.clone(), host()], &rig.ctx),
            Err(format!("{op}:bad-args")),
            "{op} {arg}"
        );
    }
    assert_eq!(
        dispatch_sync("legendary_repair", &[json!({ "appName": APP })], &rig.ctx),
        Err("legendary_repair:bad-args".to_string()),
        "the host argument is required"
    );
    assert!(
        rig.runner.calls().is_empty(),
        "a refused argument still ran legendary"
    );
}

/// A repair whose `maxWorkers` setting is not a positive integer fails with the op's fixed text before anything runs
/// (the TS `PositiveInteger.parse` threw).
#[test]
fn a_max_workers_that_is_not_a_positive_integer_fails_the_repair() {
    let mut golden = golden_of(TRACER).to_value();
    golden["input"]["settings"] = json!({ "maxWorkers": 2.5 });
    let rig = rig(&golden, false);
    let Outcome::Threw(error) = run_call(&rig, &Call::Repair { aborted: false }) else {
        panic!("the repair answered")
    };
    assert_eq!(error, "legendary_repair:failed");
    assert!(rig.runner.calls().is_empty());
}

/// Nothing in these flows deletes a file from Rust: the uninstall passes legendary the app name only, and the install
/// folder the seed names is still there (a stand-in file is untouched).
#[test]
fn an_uninstall_deletes_nothing_from_rust() {
    let golden = golden_of("flows--uninstall--capture-title").to_value();
    let rig = rig(&golden, false);
    let marker = rig.root.join("home").join("install-folder");
    std::fs::create_dir_all(&marker).unwrap();
    let file = marker.join("game.bin");
    std::fs::write(&file, b"x").unwrap();
    let Outcome::Result(_) = run_call(&rig, &Call::Uninstall { aborted: false }) else {
        panic!("the uninstall threw")
    };
    assert!(file.exists(), "a file under the home was deleted");
    let calls = rig.runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0]["commandParts"],
        json!(["uninstall", APP, "-y"]),
        "the uninstall named something besides the app"
    );
}

#[test]
fn deltas_names_the_post_steps_and_the_replay_differences() {
    let bytes = std::fs::read(golden_dir(SLICE).join("deltas.json")).unwrap();
    let Json::Obj(deltas) = json::parse(&bytes).unwrap() else {
        panic!("deltas.json is not an object")
    };
    let keys: Vec<&str> = deltas.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "flows-progress-percent-is-held-by-golden-progress",
            "import-post-steps-run-in-ts",
            "install-post-steps-run-in-ts",
            "legendary-bus-events-are-observer-calls",
            "legendary-default-save-path-failed-run-is-an-error",
            "legendary-default-save-path-logs-no-path",
            "legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure",
            "legendary-error-fixed-text",
            "legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error",
            "legendary-import-answers-no-empty-error",
            "legendary-import-error-lines-are-newline-joined",
            "legendary-install-logs-its-end",
            "legendary-install-memory-error-retry-reads-the-run-output",
            "legendary-install-refuses-an-app-in-flight",
            "legendary-install-retry-carries-the-prefix",
            "legendary-repair-logs-its-end",
            "legendary-run-under-a-claimed-id-never-displaces-the-claim",
            "legendary-sync-saves-arg-can-name-any-legendary-flag",
            "legendary-third-party-install-reads-the-exit-code",
            "legendary-third-party-installer-is-checked-before-it-runs",
            "legendary-thrown-validation-is-bad-args",
            "legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it",
            "legendary-update-abort-answers-abort",
            "legendary-update-always-clears-updating",
            "legendary-update-installs-no-new-dlc",
            "legendary-update-logs-its-end",
            "third-party-add-duplicates-and-overwrites-a-corrupt-list",
            "third-party-remove-of-an-absent-app-drops-the-last-entry",
            "third-party-write-is-not-atomic",
            "uninstall-post-steps-run-in-ts"
        ]
    );
    for key in [
        "import-post-steps-run-in-ts",
        "uninstall-post-steps-run-in-ts",
    ] {
        let text = deltas.get(key).and_then(Json::as_str).unwrap();
        assert!(text.contains("91.1"), "{key} does not say who removes it");
    }
    // The rule the replay applies to the force-uninstall catch's line: the run exited 1, and the line says the removal failed.
    assert_eq!(
        expected_log(
            "Error reading <CONFIG>/installed.json, could not complete operation: Error: x"
        ),
        format!("Failed to remove {APP} from installed.json: Process exited with code 1")
    );
    // The fixed line names the todo, and the two cases the rules reach are named exactly.
    for key in [
        "legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error",
        "legendary-sync-saves-arg-can-name-any-legendary-flag",
    ] {
        assert!(deltas.get(key).and_then(Json::as_str).is_some(), "{key}");
    }
    let sync = deltas
        .get("legendary-sync-saves-arg-can-name-any-legendary-flag")
        .and_then(Json::as_str)
        .unwrap();
    for case in REFUSED_ARG_CASES {
        let name = case.strip_prefix("flows--syncsaves--").unwrap();
        assert!(sync.contains(name), "the delta does not name {name}");
    }
    let removal = deltas
        .get("third-party-remove-of-an-absent-app-drops-the-last-entry")
        .and_then(Json::as_str)
        .unwrap();
    assert!(
        removal.contains("uninstall--third-party-app-not-listed-drops-the-last-entry"),
        "the delta does not name the flows case"
    );
    let egl = deltas
        .get("legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure")
        .and_then(Json::as_str)
        .unwrap();
    for case in [EGL_LOWERCASE_CASE, EGL_WINDOWS_UNLINK_CASE] {
        let name = case.strip_prefix("flows--togglegamessync--").unwrap();
        assert!(egl.contains(name), "the delta does not name {name}");
    }
    let never = deltas
        .get("legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it")
        .and_then(Json::as_str)
        .unwrap();
    assert!(
        never.contains(NEVER_LOADED_CASE) && never.contains(CLEAN_UNINSTALL_CASE),
        "the delta does not name the cases"
    );
    assert_eq!(expected_log("Importing x."), "Importing x.");
    // The default save path's delta names the three lines and the cases that reach them; the replay maps exactly those.
    let save_path = deltas
        .get("legendary-default-save-path-logs-no-path")
        .and_then(Json::as_str)
        .unwrap();
    for (golden_line, fixed) in DEFAULT_SAVE_PATH_LINES {
        assert!(
            save_path.contains(fixed),
            "the delta does not name {fixed:?}"
        );
        assert_eq!(expected_log(&format!("{golden_line} /x/y")), fixed);
    }
    for case in DEFAULT_SAVE_PATH_CASES_WITH_A_PATH_LINE {
        assert!(save_path.contains(case), "the delta does not name {case}");
    }
    let failed_run = deltas
        .get("legendary-default-save-path-failed-run-is-an-error")
        .and_then(Json::as_str)
        .unwrap();
    let name = FAILED_SAVE_PATH_RUN_CASE
        .strip_prefix(SAVE_PATH_PREFIX)
        .unwrap();
    assert!(failed_run.contains(name), "the delta does not name {name}");
}

// ---------------------------------------------------------------------------------------------------------
// The default save path (91.2-07)
// ---------------------------------------------------------------------------------------------------------

const SAVE_PATH_PREFIX: &str = "flows--defaultsavepath--";

#[test]
fn the_default_save_path_cases_are_the_six_recorded_ones() {
    let ids: Vec<String> = all_ids()
        .into_iter()
        .filter(|id| id.starts_with(SAVE_PATH_PREFIX))
        .collect();
    assert_eq!(ids.len(), 6, "{ids:?}");
    for id in &ids {
        assert_eq!(golden_of(id).to_value()["flow"], DEFAULT_SAVE_PATH_FLOW);
    }
}

#[test]
fn a_planted_mismatch_in_the_default_save_path_cases_fails_the_replay() {
    let stored = "flows--defaultsavepath--a-stored-path-is-discarded-first";
    let golden = replay_ok(stored);
    refused(
        stored,
        &golden,
        &["runnerCalls", "0", "abortId"],
        text("x"),
        "the abort id",
    );
    refused(
        stored,
        &golden,
        &["runnerCalls", "0", "logMessagePrefix"],
        text("x"),
        "the message prefix",
    );
    refused(
        stored,
        &golden,
        &["runnerCalls", "0", "commandParts", "4"],
        text("--other"),
        "the argv",
    );
    refused(
        stored,
        &golden,
        &["calls", "0", "result"],
        text("x"),
        "the answer",
    );
    // The discard rewrites `installed.json` with a null save path before the run.
    let at_run = golden.to_value()["legendaryRuns"][0]["installedJsonAtRun"]
        .as_str()
        .unwrap()
        .replace("\"save_path\": null", "\"save_path\": \"/kept\"");
    refused(
        stored,
        &golden,
        &["legendaryRuns", "0", "installedJsonAtRun"],
        text(&at_run),
        "the file the discard leaves",
    );
    refused(
        stored,
        &golden,
        &["logs"],
        Json::from(json!([])),
        "the log lines",
    );
    // A title that is not native has its prefix checked and runs with the environment.
    let windows = "flows--defaultsavepath--a-windows-title-runs-in-its-prefix";
    let golden = replay_ok(windows);
    refused(
        windows,
        &golden,
        &["wineCalls"],
        Json::from(json!([])),
        "the prefix check",
    );
    refused(
        windows,
        &golden,
        &["runnerCalls", "0", "env", "WINEPREFIX"],
        text("/elsewhere"),
        "the Wine environment",
    );
    // A discard that cannot be done answers the stored path and runs nothing.
    let lost = "flows--defaultsavepath--a-failing-run-answers-the-stored-state";
    let golden = replay_ok(lost);
    refused(
        lost,
        &golden,
        &["calls", "0", "result"],
        text(""),
        "the stored path the answer keeps",
    );
}

/// The probe edge (idempotency): asked twice for the same title, the op answers the same path, and the second run's
/// `installed.json` shows the first run's stored path discarded before it ran.
#[test]
fn asked_twice_for_the_same_title_the_op_answers_the_same_path() {
    let id = "flows--defaultsavepath--run-twice-answers-the-same-path";
    let golden = replay_ok(id);
    let top = golden.to_value();
    let calls = top["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["result"], calls[1]["result"]);
    let runs = top["legendaryRuns"].as_array().unwrap();
    assert_eq!(runs.len(), 2);
    // The first run found the stored path discarded (null); the second found the first run's path discarded too.
    for run in runs {
        let at_run = run["installedJsonAtRun"].as_str().unwrap();
        assert!(at_run.contains("\"save_path\": null"), "{at_run}");
    }
}

#[test]
fn the_default_save_path_op_refuses_an_app_name_legendary_would_misread() {
    let rig = rig(
        &golden_of("flows--defaultsavepath--native-title-computes-the-path").to_value(),
        false,
    );
    for bad in ["--flag", "", "a/b"] {
        let args = vec![json!({ "appName": bad }), host()];
        assert_eq!(
            dispatch_sync("legendary_default_save_path", &args, &rig.ctx),
            Err("legendary_default_save_path:bad-args".to_string()),
            "{bad:?}"
        );
    }
    assert!(
        rig.runner.calls().is_empty(),
        "a refused name reached the runner"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The force-uninstall fix (91.1-16) and the legendary hooks over the flows ops
// ---------------------------------------------------------------------------------------------------------

const KEEP_CASE: &str = "flows--forceuninstall--keeps-the-files-and-refreshes-the-library";

/// The log lines and renderer messages a rig recorded so far.
fn recorded(rig: &Rig) -> (Vec<(Level, Prefix, String)>, Vec<Value>) {
    let lines = rig.recorder.lines.lock().unwrap().clone();
    let pushed = rig
        .emitter
        .pushed()
        .into_iter()
        .map(|(channel, args)| json!({ "channel": channel, "payload": args[0] }))
        .collect();
    (lines, pushed)
}

/// A force-uninstall whose legendary could not be started keeps its own line and sends no refresh
/// (`legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error`: the start failure's line is the
/// one the fix leaves as it was).
#[test]
fn a_force_uninstall_that_cannot_start_keeps_its_own_line() {
    let top = golden_of(KEEP_CASE).to_value();
    let rig = rig_over(&top, false, false);
    assert!(matches!(
        run_call(&rig, &Call::ForceUninstall),
        Outcome::Result(Value::Null)
    ));
    let (lines, pushed) = recorded(&rig);
    assert_eq!(
        lines,
        [(
            Level::Error,
            Prefix::Legendary,
            "Error reading installed.json, could not complete operation: runner binary not found"
                .to_string()
        )]
    );
    assert!(pushed.is_empty(), "no refresh: {pushed:?}");
    assert!(rig.runner.calls().is_empty(), "nothing ran");
}

/// A force-uninstall whose run exited non-zero is a failed removal: the run's own error in the line, and no refresh.
#[test]
fn a_force_uninstall_whose_run_failed_is_logged_as_a_failed_removal_and_does_not_refresh() {
    // The failing case's rig scripts a run that exits 1 (see `rig_over`).
    let failing = golden_of(FAILING_RUN_CASE).to_value();
    let rig = rig_over(&failing, false, true);
    assert!(matches!(
        run_call(&rig, &Call::ForceUninstall),
        Outcome::Result(Value::Null)
    ));
    let (lines, pushed) = recorded(&rig);
    assert_eq!(
        lines,
        [(
            Level::Error,
            Prefix::Legendary,
            format!("Failed to remove {APP} from installed.json: Process exited with code 1")
        )]
    );
    assert!(
        pushed.is_empty(),
        "no refresh after a failed run: {pushed:?}"
    );
    assert_eq!(rig.runner.calls().len(), 1, "the run started");
}

/// An aborted run changed nothing and failed at nothing: no line and no refresh.
#[test]
fn a_force_uninstall_that_is_aborted_logs_nothing_and_does_not_refresh() {
    let top = golden_of(KEEP_CASE).to_value();
    let rig = rig_over(&top, true, true);
    let args = vec![Call::ForceUninstall.argument(), host()];
    let answered = std::thread::scope(|scope| {
        let running = scope.spawn(|| dispatch_sync("legendary_force_uninstall", &args, &rig.ctx));
        let started = Instant::now();
        while rig.runner.held_runs() == 0 {
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "the run never started"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        rig.runner.abort(APP);
        running.join().expect("the op panicked")
    });
    assert_eq!(answered, Ok(Value::Null));
    let (lines, pushed) = recorded(&rig);
    assert!(lines.is_empty(), "an aborted run logs nothing: {lines:?}");
    assert!(
        pushed.is_empty(),
        "an aborted run sends no refresh: {pushed:?}"
    );
}

/// What the shell supplies the legendary hooks, over a flows rig: its context and the process facts the op reads.
struct FlowsSource {
    ctx: Arc<LegendaryCtx>,
}

impl LaunchSource for FlowsSource {
    fn ctx(&self) -> Option<Arc<LegendaryCtx>> {
        Some(Arc::clone(&self.ctx))
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: serde_json::from_value::<RunnerHost>(host()).unwrap(),
            ..LaunchHosts::default()
        }
    }

    fn cli_no_gui(&self) -> bool {
        false
    }
}

fn hooks_over(rig: &Rig) -> LegendaryHooks {
    LegendaryHooks::new(Arc::new(FlowsSource {
        ctx: Arc::new(rig.ctx.clone()),
    }))
}

/// The funnel's force-uninstall hook runs the op: the same run, the same refresh.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_force_uninstall_hook_runs_the_op() {
    let top = golden_of(KEEP_CASE).to_value();
    let rig = rig(&top, false);
    let answer = hooks_over(&rig)
        .force_uninstall(RunnerName::Legendary, APP)
        .await;
    assert_eq!(answer, Ok(()));
    let (lines, pushed) = recorded(&rig);
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(
        pushed,
        [json!({ "channel": "refreshLibrary", "payload": "legendary" })]
    );
    assert_eq!(rig.runner.calls().len(), 1);
    // A name legendary would read as an option never reaches it: the hook is the op's `bad-args`, answered as `failed`.
    assert_eq!(
        hooks_over(&rig)
            .force_uninstall(RunnerName::Legendary, "--help")
            .await,
        Err(HookError("failed"))
    );
    assert_eq!(rig.runner.calls().len(), 1, "the refused name ran nothing");
}

/// The funnel's save-sync hook runs the op in the direction asked, and a refusal is the TS handler's line and `failed`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_sync_saves_hook_runs_the_op_in_the_direction_asked() {
    let id = "flows--syncsaves--skip-upload-collects-the-output";
    let top = golden_of(id).to_value();
    let rig = rig(&top, false);
    let saves = rig.expand("<HOME>/Saves");
    let hooks = hooks_over(&rig);
    let args = |direction, path: &str| SyncSavesArgs {
        direction,
        saves_path: json!(path),
        gog_saves: Value::Null,
    };
    assert_eq!(
        hooks
            .sync_saves(
                RunnerName::Legendary,
                APP,
                args(SyncDirection::SkipUpload, &saves)
            )
            .await,
        Ok(())
    );
    let calls = rig.runner.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let parts: Vec<&str> = calls[0]["commandParts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(&parts[..3], ["sync-saves", APP, "--skip-upload"]);
    assert!(
        recorded(&rig).0.is_empty(),
        "a sync that worked logs no failure"
    );

    // A save path that is not absolute is refused before anything runs, and the TS handler's line is written.
    assert_eq!(
        hooks
            .sync_saves(
                RunnerName::Legendary,
                APP,
                args(SyncDirection::SkipDownload, "relative/saves")
            )
            .await,
        Err(HookError("failed"))
    );
    assert_eq!(rig.runner.calls().len(), 1, "the refused sync ran nothing");
    let (lines, _) = recorded(&rig);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].0, Level::Error);
    assert_eq!(lines[0].1, Prefix::Backend);
    assert!(
        lines[0].2.starts_with("Error uploading saves for ")
            && lines[0]
                .2
                .ends_with(". Error: legendary_sync_saves:bad-args"),
        "{}",
        lines[0].2
    );
}
