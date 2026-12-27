//! The Rust replay of `golden/launch` (91.1-05 recorded it from the real `LegendaryGame.launch`, `launch_facts`,
//! `game_title` and `legendarySetup` over a scripted launcher and runner, D-16): every case, through
//! `gamelib_legendary::launch`.
//!
//! A case names a seed (a synthetic legendary config tree), the platform, the settings, the launcher's answers, the
//! runner script and the facts the TS rig fixed (the process environment, whether the fake Epic exe and an umu runner are
//! installed, the known-fix and umu channels). The replay builds a context over a disposable profile with a
//! `ScriptedRunner` (it spawns nothing), `ScriptedLaunchSteps` (what the TS rig's launcher answered, recorded in the TS
//! shape), and recorders for what reaches the renderer (the status pushes), the UI (the dialogs) and the logs. It runs the
//! op and compares what the TS recorded: the answer, the launcher calls, the wine commands, the runner calls, the status
//! updates, the dialogs, the general and per-game log lines, the Rust channels, the order of all of them and the files the
//! case looked at afterwards.
//!
//! The golden's placeholders (`<HOME>`, `<TOOLS>`, `<BIN>`, `<CONFIG>`) are real directories of the disposable profile
//! while the case runs and placeholders again in what is compared. The TS-only `flushLogForwarder` timeline entry has no
//! Rust counterpart and is dropped from both sides.
//!
//! `golden/launch/deltas.json` names every difference (Prohibition 2): each is a case whose expected answer the replay
//! rewrites in one named place (`apply_deltas`), and the test that reads the file proves the two agree.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::hooks::{LaunchHookArgs, ManagerHooks};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_legendary::ctx::{GameWineSettings, LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::launch::{
    setup::legendary_setup, GameLogWriter, LaunchArguments, LaunchHosts, LaunchRequest,
    LaunchSource, LaunchSteps, LegendaryHooks,
};
use gamelib_legendary::library;
use gamelib_legendary::runner::{EpicStatus, LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::{
    golden_cases, golden_dir, manifest_of, Chunk, Fragmentation, Pipe, RunnerScriptStep,
    ScriptedGameSettings, ScriptedLaunchExtras, ScriptedLaunchSteps, ScriptedRunner, Transcript,
};
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::table::row_for_key;
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "launch";
/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 5] = [
    "legendary-launch-runner-failure-is-a-result",
    "legendary-launch-hand-off-claims-the-rotation",
    "legendary-launch-copy-failure-names-no-path-in-the-general-log",
    "legendary-log-fixed-text",
    "legendary-launch-disable-umu-ignored",
];
/// The cases `MANIFEST.json` counts (91.1-05's floor).
const CASE_FLOOR: usize = 79;
const TRACER: &str = "launch--linux--wine";
/// The text of the fake Epic exe the rig installs, and of the copy already in a prefix.
const FAKE_EXE_TEXT: &str = "MZ oracle stand-in\n";
const ALREADY_IN_PREFIX: &str = "already in the prefix\n";

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

type Timeline = Arc<Mutex<Vec<String>>>;

/// Everything the replay records, in the shape the TS recorded it, with real paths.
#[derive(Default)]
struct Recorded {
    logs: Mutex<Vec<Value>>,
    writer_lines: Mutex<Vec<Value>>,
    status_updates: Mutex<Vec<Value>>,
    dialogs: Mutex<Vec<Value>>,
}

struct Sink {
    recorded: Arc<Recorded>,
    timeline: Timeline,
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

impl LaunchLogSink for Sink {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            for entry in batch.entries {
                let target = batch_target(&batch.target);
                match entry {
                    Entry::Line {
                        level, prefix, msg, ..
                    } => {
                        self.recorded.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "level": level_label(level),
                            "prefix": prefix.as_str(),
                            "text": msg,
                        }));
                        self.timeline.lock().unwrap().push(format!(
                            "writer {} {}",
                            level_label(level),
                            msg.split('\n').next().unwrap_or_default()
                        ));
                    }
                    Entry::Raw(raw) => {
                        self.recorded.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "raw": raw,
                        }));
                        self.timeline.lock().unwrap().push("writer raw".to_string());
                    }
                }
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.recorded.logs.lock().unwrap().push(json!({
            "level": level_name(level),
            "prefix": prefix.as_str(),
            "text": msg,
        }));
    }
}

/// The TS `LogFrameTarget` of a game's launch log, from the resolved target the writer sends to.
fn batch_target(target: &gamelib_core::paths::LogTarget) -> Value {
    use gamelib_core::paths::LogTarget;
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

struct Emitter {
    recorded: Arc<Recorded>,
    timeline: Timeline,
}

impl FrontendEmitter for Emitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        if channel == "gameStatusUpdate" {
            let update = args.first().cloned().unwrap_or(Value::Null);
            self.timeline.lock().unwrap().push(format!(
                "frontend gameStatusUpdate {}",
                update["status"].as_str().unwrap_or_default()
            ));
            self.recorded.status_updates.lock().unwrap().push(update);
        }
    }
}

struct Ui {
    recorded: Arc<Recorded>,
    timeline: Timeline,
}

impl EngineUi for Ui {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, title: &str, body: &str, kind: &str, _ack_id: &str) -> bool {
        let mut dialog = json!({ "title": title, "type": kind });
        // The TS dialog with no message has no `message` member.
        if !body.is_empty() {
            dialog["message"] = json!(body);
        }
        self.recorded.dialogs.lock().unwrap().push(dialog);
        self.timeline
            .lock()
            .unwrap()
            .push(format!("frontend showDialog {title}"));
        true
    }

    fn raise_main_window(&self) {
        self.timeline
            .lock()
            .unwrap()
            .push("appState.raiseMainWindowForInAppDialog".to_string());
    }

    fn send_shell_frame(&self, _channel: &str, _args: Vec<Value>) {}
}

/// Wraps the scripted runner: notes each call on the timeline when it is made, and answers the TS rig's `runnerThrows`
/// (the call is recorded and answered, then it fails as a spawn failure does: here an error result, which is what the
/// production runner answers for one).
struct TimelineRunner {
    inner: Arc<ScriptedRunner>,
    timeline: Timeline,
    throws: Option<String>,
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
        let launches = args.command_parts.first().map(String::as_str) == Some("launch");
        let run = self.inner.run(args, host, sink);
        Box::pin(async move {
            let mut result = run.await;
            if let (true, Some(text)) = (launches, &self.throws) {
                result.error = Some(text.clone());
                result.stderr = text.clone();
            }
            result
        })
    }

    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }
}

/// The Epic status check the TS rig scripted (`launch_epic_service_offline`): online, recorded where it is asked.
struct ScriptedEpic {
    calls: Arc<Mutex<Vec<Value>>>,
    timeline: Timeline,
}

impl EpicStatus for ScriptedEpic {
    fn offline(&self) -> SeamFuture<'_, bool> {
        self.calls
            .lock()
            .unwrap()
            .push(json!(["launch_epic_service_offline", [null]]));
        self.timeline
            .lock()
            .unwrap()
            .push("rust launch_epic_service_offline".to_string());
        Box::pin(async { false })
    }
}

struct Rig {
    epic_calls: Arc<Mutex<Vec<Value>>>,
    _home: FakeHome,
    root: PathBuf,
    ctx: LegendaryCtx,
    recorded: Arc<Recorded>,
    timeline: Timeline,
    runner: Arc<ScriptedRunner>,
    shutdown: Shutdown,
}

fn platform_of(name: &str) -> (Platform, EnginePlatform, InfoPlatform) {
    match name {
        "mac" => (Platform::Mac, EnginePlatform::Mac, InfoPlatform::Mac),
        "windows" => (
            Platform::Windows,
            EnginePlatform::Windows,
            InfoPlatform::Windows,
        ),
        _ => (Platform::Linux, EnginePlatform::Linux, InfoPlatform::Linux),
    }
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The placeholders of a case, as real directories of the profile.
struct Places {
    home: PathBuf,
    tools: PathBuf,
    bin: PathBuf,
    config: PathBuf,
}

impl Places {
    fn of(root: &Path, config: &Path) -> Places {
        Places {
            home: root.join("home"),
            tools: root.join("tools"),
            bin: root.join("public").join("bin"),
            config: config.to_path_buf(),
        }
    }

    fn pairs(&self) -> [(&'static str, String); 4] {
        let text = |p: &Path| p.to_string_lossy().into_owned();
        [
            ("<HOME>", text(&self.home)),
            ("<TOOLS>", text(&self.tools)),
            ("<BIN>", text(&self.bin)),
            ("<CONFIG>", text(&self.config)),
        ]
    }

    /// A golden's text with its placeholders made real.
    fn real(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (placeholder, real) in self.pairs() {
            out = out.replace(placeholder, &real);
        }
        out
    }

    /// What the replay recorded, in the golden's words.
    fn golden(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (placeholder, real) in self.pairs() {
            // A path spliced into JSON text (the game log's error object) has its backslashes doubled.
            out = out
                .replace(&real.replace('\\', "\\\\"), placeholder)
                .replace(&real, placeholder);
        }
        let names: Vec<&str> = self.pairs().iter().map(|(name, _)| *name).collect();
        common::slash_after_placeholders(&out, &names)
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

/// The runner step the TS rig built from a described transcript: a committed case by name, or an invented one. The long
/// invented transcripts are described by their size only, so they are regenerated from the oracle's generators.
fn step_of(step: &Value, hold: bool) -> RunnerScriptStep {
    let base = match &step["transcript"] {
        Value::String(name) => {
            // The launch steps answer `legendary launch`; the setup steps answer by their own words.
            let subcommand = if name.starts_with("eos-") {
                "eos-overlay"
            } else {
                "launch"
            };
            RunnerScriptStep::for_subcommand(subcommand, name)
        }
        Value::Object(inline) => {
            let case_id = inline["caseId"].as_str().expect("an inline caseId");
            let chunks = match inline.get("text").and_then(Value::as_array) {
                Some(text) => text
                    .iter()
                    .map(|c| Chunk {
                        pipe: match c["pipe"].as_str() {
                            Some("stdout") => Pipe::Stdout,
                            _ => Pipe::Stderr,
                        },
                        text: c["text"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect(),
                None => invented_chunks(case_id),
            };
            assert_eq!(
                chunks.len() as u64,
                inline["chunks"].as_u64().unwrap(),
                "{case_id}: the chunk count"
            );
            assert_eq!(
                chunks
                    .iter()
                    .map(|c| c.text.chars().count() as u64)
                    .sum::<u64>(),
                inline["chars"].as_u64().unwrap(),
                "{case_id}: the size"
            );
            let subcommand = if case_id.starts_with("setup-") {
                "info"
            } else {
                "launch"
            };
            RunnerScriptStep::for_subcommand(subcommand, "inline").with_inline(Transcript {
                case_id: case_id.to_string(),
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

/// One chunk of exactly `size` characters (the oracle's `filler`).
fn filler(size: usize) -> Chunk {
    let mut text = "[Core] DEBUG: oracle filler ".to_string();
    while text.chars().count() < size - 1 {
        text.push('.');
    }
    text.push('\n');
    Chunk {
        pipe: Pipe::Stderr,
        text,
    }
}

fn stderr(text: &str) -> Chunk {
    Chunk {
        pipe: Pipe::Stderr,
        text: text.to_string(),
    }
}

const CREDENTIALS: &str =
    "[cli] ERROR: Stored credentials are no longer valid! Please sign in again.\n";

/// The long invented transcripts of the cap cases (the golden holds their size, not their text).
fn invented_chunks(case_id: &str) -> Vec<Chunk> {
    let fillers = |count: usize| (0..count).map(|_| filler(2000));
    match case_id {
        "launch-cap-marker-in-head" => std::iter::once(stderr(CREDENTIALS))
            .chain(fillers(9))
            .collect(),
        "launch-cap-marker-after-cap" => fillers(8).chain([stderr(CREDENTIALS)]).collect(),
        "launch-cap-marker-cut" => fillers(7)
            .chain([
                filler(1990),
                stderr("Stored credentials are no longer valid\n"),
            ])
            .collect(),
        other => panic!("no generator for the invented transcript {other}"),
    }
}

fn script_of(input: &Value, hold: bool) -> Vec<RunnerScriptStep> {
    input["runnerScript"]
        .as_array()
        .expect("runnerScript")
        .iter()
        .map(|step| step_of(step, hold))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// A case's facts the golden does not carry
// ---------------------------------------------------------------------------------------------------------

/// What the TS case did to the profile besides the seed (its `files` and `winePath` functions), by case id.
fn prefix_folder(id: &str) -> bool {
    matches!(
        id,
        "launch--linux--fake-epic-exe-copied" | "launch--linux--fake-epic-exe-already-in-prefix"
    )
}

fn extras_of(id: &str, places: &Places, input: &Value) -> ScriptedLaunchExtras {
    let mut extras = ScriptedLaunchExtras::default();
    // The installers a setup case made throw (the TS rig's `wineThrows`, by the program's file name).
    for (case, program, text) in [
        (
            "setup--linux--prerequisites-run-throws",
            "UEPrereqSetup_x64.exe",
            "prerequisites installer crashed",
        ),
        (
            "setup--linux--ea-installer-throws",
            "EAappInstaller.exe",
            "ea installer failed",
        ),
        (
            "setup--linux--ubisoft-installer-throws",
            "UbisoftConnectInstaller.exe",
            "ubisoft installer failed",
        ),
    ] {
        if id == case {
            extras
                .wine_throws
                .push((program.to_string(), text.to_string()));
        }
    }
    if input["fakeEpicExe"].as_bool() == Some(true) {
        extras.wine_path = Some(
            places
                .home
                .join("prefixes/oracle/drive_c/windows/command/EpicGamesLauncher.exe")
                .to_string_lossy()
                .into_owned(),
        );
    }
    let _ = id;
    extras
}

/// The wine facts of the case's game, which the shell's settings merge answers the overlay's prefix lookup from.
fn wine_settings_of(input: &Value, places: &Places) -> ScriptedGameSettings {
    let settings = &input["gameSettings"];
    let wine_prefix = settings["winePrefix"].as_str().map(|p| places.real(p));
    let proton = settings
        .get("wineVersion")
        .and_then(Value::as_object)
        .map(|v| v.get("type").and_then(Value::as_str) == Some("proton"));
    ScriptedGameSettings::new().with(
        "OracleLaunch",
        GameWineSettings {
            wine_prefix,
            proton,
        },
    )
}

/// What the TS setup cases put in the profile besides the seed (their `rig.setup` and `rig.files`, which the golden does
/// not carry), by case id.
struct SetupPaths {
    overlay_install_json: PathBuf,
    tools: PathBuf,
    prefix: PathBuf,
}

fn rig_paths_for_setup(ctx: &LegendaryCtx, places: &Places) -> SetupPaths {
    SetupPaths {
        overlay_install_json: ctx.paths.overlay_install_json.clone(),
        tools: places.tools.clone(),
        prefix: places.home.join("prefixes/oracle"),
    }
}

fn apply_setup_facts(id: &str, paths: &SetupPaths, ctx: &LegendaryCtx) {
    const REG_FILE: &str = "WINE REGISTRY Version 2\n;; a stand-in user.reg\n";
    let with_prerequisites = json!({
        "path": "Engine/Extras/Redist/en-us/UEPrereqSetup_x64.exe",
        "args": "/quiet /norestart",
    });
    // The install info the case cached (`installStore.set(app, { manifest: { prerequisites } })`).
    let prerequisites = match id {
        "setup--linux--windows-platform-with-prerequisites"
        | "setup--linux--prerequisites-run-throws"
        | "setup--mac--no-overlay-branch" => Some(with_prerequisites),
        "setup--linux--windows-platform-empty-prerequisites-path" => {
            Some(json!({ "path": "", "args": "" }))
        }
        "setup--linux--windows-platform-no-prerequisites"
        | "setup--windows--no-overlay-branch"
        | "setup--linux--overlay-installed-not-enabled"
        | "setup--linux--overlay-installed-not-enabled-proton-prefix"
        | "setup--linux--overlay-not-installed"
        | "setup--linux--overlay-enabled"
        | "setup--linux--overlay-invalid-prefix" => Some(Value::Null),
        _ => None,
    };
    if let Some(prerequisites) = prerequisites {
        gamelib_legendary::stores::set_install_info(
            ctx,
            "OracleLaunch",
            gamelib_store::json::Json::from(
                json!({ "manifest": { "prerequisites": prerequisites } }),
            ),
        )
        .expect("the install-info cache");
    }
    // The overlay installed in its default folder.
    if matches!(
        id,
        "setup--linux--overlay-installed-not-enabled"
            | "setup--linux--overlay-installed-not-enabled-proton-prefix"
            | "setup--linux--overlay-enabled"
            | "setup--linux--overlay-invalid-prefix"
    ) {
        let text = format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
                "version": "1.2.3",
                "install_path": paths.tools.join("eos_overlay"),
            }))
            .unwrap()
        );
        put(&paths.overlay_install_json, &text);
    }
    // A folder that is a valid Wine prefix (it holds `user.reg`); a Proton one keeps it under `pfx`.
    match id {
        "setup--linux--overlay-installed-not-enabled"
        | "setup--linux--overlay-not-installed"
        | "setup--linux--overlay-enabled" => put(&paths.prefix.join("user.reg"), REG_FILE),
        "setup--linux--overlay-installed-not-enabled-proton-prefix" => {
            put(&paths.prefix.join("pfx").join("user.reg"), REG_FILE)
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------------------
// Building a rig
// ---------------------------------------------------------------------------------------------------------

fn build_rig(id: &str, golden: &Value) -> (Rig, Places, ScriptedLaunchSteps, Value) {
    let input = &golden["input"];
    let (platform, engine_platform, info_platform) =
        platform_of(golden["platform"].as_str().unwrap_or("linux"));
    let home = FakeHome::new("legendary-launch-");
    let root = home.root().to_path_buf();
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let places = Places::of(&root, &paths.config_dir);

    // The global settings the case set, and the alternative binary the crate resolves.
    let mut defaults = serde_json::Map::new();
    defaults.insert("altLegendaryBin".into(), json!("/opt/legendary/legendary"));
    if let Some(settings) = input["globalSettings"].as_object() {
        defaults.extend(settings.clone());
    }
    put(
        &root.join("config.json"),
        &json!({ "version": "v0", "defaultSettings": defaults }).to_string(),
    );

    let recorded = Arc::new(Recorded::default());
    let timeline: Timeline = Arc::new(Mutex::new(Vec::new()));
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform,
            EnginePaths {
                app_folder: root.clone(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: places.home.clone(),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true)
        .with_emitter(Arc::new(Emitter {
            recorded: recorded.clone(),
            timeline: timeline.clone(),
        }))
        .with_ui(Arc::new(Ui {
            recorded: recorded.clone(),
            timeline: timeline.clone(),
        })),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(
        engine.clone(),
        root.join("tools").join("runtimes"),
    ));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform,
        InfoPaths {
            app_folder: root.clone(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: Some(root.join("public")),
        },
        "0.0.0".to_string(),
        shutdown.clone(),
        Arc::new(ReqwestHttp::new()),
    ));
    let sink = Arc::new(Sink {
        recorded: recorded.clone(),
        timeline: timeline.clone(),
    });
    let launch_ctx = Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(sink));

    // The scripted runner over the case's script. A run to be aborted is held after its first piece.
    let aborted = golden["input"]["runnerScript"]
        .to_string()
        .contains("launch-marker-then-abort");
    let scripted = ScriptedRunner::new(
        script_of(input, aborted),
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let epic_calls = Arc::new(Mutex::new(Vec::new()));
    let ctx = LegendaryCtx::new(launch_ctx, paths.clone(), platform, false)
        .with_runner(Arc::new(TimelineRunner {
            inner: scripted.clone(),
            timeline: timeline.clone(),
            throws: input["runnerThrows"].as_str().map(str::to_string),
        }))
        .with_epic_status(Arc::new(ScriptedEpic {
            calls: epic_calls.clone(),
            timeline: timeline.clone(),
        }))
        .with_game_settings(Arc::new(wine_settings_of(input, &places)));

    // The seed library, then the app's own language and what the case installed.
    let seed = golden["seed"].as_str().expect("a seed");
    copy_tree(
        &golden_dir(SLICE).join("seed").join(seed),
        &paths.config_dir,
    );
    library::init(&ctx);
    if let Some(language) = input["globalLanguage"].as_str() {
        config_store(&ctx, "store/config", "store")
            .set(
                "language",
                gamelib_store::json::Json::Str(language.to_string()),
            )
            .unwrap();
    }
    // The recording of `fake-epic-exe-missing-file` ran with the repository's own bundled exe in place, so its env carries
    // `LEGENDARY_WRAPPER_EXE` although the case's note says the file is absent: the replay installs the exe there too.
    if input["fakeEpicExe"].as_bool() == Some(true)
        || id == "launch--windows--fake-epic-exe-missing-file"
    {
        put(
            &places
                .bin
                .join("x64")
                .join("win32")
                .join("EpicGamesLauncher.exe"),
            FAKE_EXE_TEXT,
        );
    }
    if input["umuInstalled"].as_bool() == Some(true) {
        put(
            &places.tools.join("runtimes").join("umu").join("umu_run.py"),
            "#!/bin/sh\n",
        );
    }
    if prefix_folder(id) {
        put(
            &places
                .home
                .join("prefixes/oracle/drive_c/windows/command/.oracle-keep"),
            "",
        );
    }
    if id == "launch--linux--fake-epic-exe-already-in-prefix" {
        put(
            &places
                .home
                .join("prefixes/oracle/drive_c/windows/command/EpicGamesLauncher.exe"),
            ALREADY_IN_PREFIX,
        );
    }

    apply_setup_facts(id, &rig_paths_for_setup(&ctx, &places), &ctx);

    // The process the case ran under: a quiet environment with the case's own variables.
    let empty_bin = root.join("empty-bin");
    std::fs::create_dir_all(&empty_bin).unwrap();
    let mut env = serde_json::Map::new();
    env.insert("PATH".into(), json!(empty_bin.to_string_lossy()));
    if let Some(vars) = input["processEnv"].as_object() {
        env.extend(vars.clone());
    }
    let hosts = LaunchHosts {
        runner: serde_json::from_value(json!({ "env": env, "path": empty_bin.to_string_lossy() }))
            .unwrap(),
        prepare: serde_json::from_value(json!({ "wine": { "env": env } })).unwrap(),
        ..LaunchHosts::default()
    };

    let real_case = json!({
        "op": golden["op"],
        "input": map_strings(input, &|text| places.real(text)),
    });
    let steps = ScriptedLaunchSteps::from_case(
        &real_case,
        ctx.clone(),
        hosts,
        timeline.clone(),
        extras_of(id, &places, input),
    );
    let rig = Rig {
        epic_calls,
        _home: home,
        root,
        ctx,
        recorded,
        timeline,
        runner: scripted,
        shutdown,
    };
    (rig, places, steps, real_case)
}

// ---------------------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------------------

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

fn host_of(steps_hosts: &Value) -> RunnerHost {
    serde_json::from_value(steps_hosts.clone()).unwrap()
}

/// The funnel's `launch` frame of a case.
fn request_of(rig: &Rig, input: &Value, places: &Places) -> LaunchRequest {
    let call = &input["call"];
    let empty_bin = rig.root.join("empty-bin");
    let mut env = serde_json::Map::new();
    env.insert("PATH".into(), json!(empty_bin.to_string_lossy()));
    if let Some(vars) = input["processEnv"].as_object() {
        env.extend(vars.clone());
    }
    let _ = places;
    LaunchRequest {
        app_name: call["appName"].as_str().expect("an appName").to_string(),
        launch_arguments: call
            .get("launchArguments")
            .map(|arguments| serde_json::from_value::<LaunchArguments>(arguments.clone()).unwrap()),
        args: call["args"]
            .as_array()
            .map(|args| {
                args.iter()
                    .filter_map(|a| a.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        skip_version_check: call["skipVersionCheck"].as_bool().unwrap_or(false),
        no_gui: input["cliNoGui"].as_bool().unwrap_or(false),
        log: serde_json::from_value(json!({
            "target": { "kind": "game", "appName": call["appName"], "runner": "legendary", "type": "launch" },
            "disabled": false,
            "rotate": true,
        }))
        .unwrap(),
        host: host_of(&json!({ "env": env, "path": empty_bin.to_string_lossy() })),
    }
}

/// What the shell supplies the legendary hooks per call (91.1-16), over the case's rig: its context, the scripted launcher
/// steps, the process environment the case ran under and whether the process started with `--no-gui`.
struct RigSource {
    ctx: Arc<LegendaryCtx>,
    steps: Arc<ScriptedLaunchSteps>,
    runner: RunnerHost,
    no_gui: bool,
}

impl LaunchSource for RigSource {
    fn ctx(&self) -> Option<Arc<LegendaryCtx>> {
        Some(Arc::clone(&self.ctx))
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: self.runner.clone(),
            ..LaunchHosts::default()
        }
    }

    fn cli_no_gui(&self) -> bool {
        self.no_gui
    }

    fn steps(&self, _ctx: &Arc<LegendaryCtx>, _hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        self.steps.clone()
    }
}

/// The funnel's `launch` hook call of a case: the arguments exactly as the funnel sends them.
fn hook_args_of(input: &Value, app: &str) -> LaunchHookArgs {
    let call = &input["call"];
    LaunchHookArgs {
        launch_arguments: call.get("launchArguments").cloned(),
        args: call["args"].as_array().map(|args| {
            args.iter()
                .filter_map(|a| a.as_str().map(str::to_string))
                .collect()
        }),
        skip_version_check: call["skipVersionCheck"].as_bool(),
        log: LogHandOffWire {
            target: LogTargetWire {
                kind: "game",
                app_name: app.to_string(),
                runner: "legendary",
                log_type: "launch",
            },
            disabled: false,
            rotate: true,
        },
    }
}

/// Runs the case's op, answering what the funnel answered. The op goes through the legendary `ManagerHooks` the shell
/// routes the funnel to (91.1-16), so every launch, facts and title golden also holds the hook's mapping to the crate.
/// The abort case fires its abort id while the run is held.
async fn run_op(
    rig: &Rig,
    golden: &Value,
    steps: &Arc<ScriptedLaunchSteps>,
    places: &Places,
) -> Result<Value, String> {
    let input = &golden["input"];
    let app = input["call"]["appName"].as_str().expect("an appName");
    let cli_no_gui = input["cliNoGui"].as_bool().unwrap_or(false);
    let op = golden["op"].as_str().ok_or("op")?;
    let hooks = LegendaryHooks::new(Arc::new(RigSource {
        ctx: Arc::new(rig.ctx.clone()),
        steps: Arc::clone(steps),
        runner: request_of(rig, input, places).host,
        no_gui: cli_no_gui,
    }));
    let refused = |hook: &str, error: gamelib_launch::hooks::HookError| {
        format!("the {hook} hook answered {}", error.0)
    };
    let run = async {
        match op {
            "launch" => hooks
                .launch(RunnerName::Legendary, app, hook_args_of(input, app))
                .await
                .map(|reply| json!({ "launched": reply.launched, "rotated": reply.rotated }))
                .map_err(|e| refused("launch", e)),
            "facts" => hooks
                .launch_facts(RunnerName::Legendary, app)
                .await
                .map(|facts| {
                    json!({
                        "gameInfo": facts.game_info,
                        "settings": facts.settings,
                        "isNative": facts.is_native,
                        "global": {
                            "minimizeOnLaunch": facts.global.minimize_on_launch,
                            "noTrayIcon": facts.global.no_tray_icon,
                            "disableLogs": facts.global.disable_logs,
                            "disablePlaytimeSync": facts.global.disable_playtime_sync,
                        },
                        "cliNoGui": facts.cli_no_gui,
                    })
                })
                .map_err(|e| refused("launch_facts", e)),
            "title" => hooks
                .game_title(RunnerName::Legendary, app)
                .await
                .map(Value::String)
                .map_err(|e| refused("game_title", e)),
            "setup" => {
                let writer = GameLogWriter::from_hand_off(
                    rig.ctx.launch.log_sink.clone(),
                    &request_of(rig, input, places).log,
                );
                let host = request_of(rig, input, places).host;
                legendary_setup(&rig.ctx, &host, steps.as_ref(), app, &writer)
                    .await
                    .map(|()| Value::Null)
                    .map_err(|e| e.general)
            }
            other => Err(format!("an op this replay does not know: {other}")),
        }
    };
    if !golden["input"]["runnerScript"]
        .to_string()
        .contains("launch-marker-then-abort")
    {
        return run.await;
    }
    let runner = rig.runner.clone();
    let driver = async {
        let started = Instant::now();
        while runner.held_runs() == 0 {
            if started.elapsed() > Duration::from_secs(30) {
                return Err("the run never started".to_string());
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        runner.abort(app);
        Ok(())
    };
    let (answer, driven) = tokio::join!(run, driver);
    driven?;
    answer
}

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`.
fn apply_deltas(id: &str, expected: &mut Value) {
    match id {
        // The production runner answers a spawn failure as an error result, not a throw: the launch answers false with
        // no exception path, so no writer line and no rotation.
        "launch--windows--runner-throws" => {
            expected["answer"]["rotated"] = json!(false);
            expected["logs"] = json!([]);
            expected["writerLines"] = json!([]);
            drop_writer_timeline(expected);
        }
        // The run is handed the launch log with the rotation it owed, so the writer has claimed it.
        "launch--windows--verbose-logs" => {
            expected["answer"]["rotated"] = json!(true);
        }
        // The general log names no path (Prohibition 1).
        "launch--linux--fake-epic-exe-prefix-folder-missing" => {
            expected["logs"][0]["text"] =
                json!("Error: ENOENT: no such file or directory, copyfile");
        }
        // The install-info failure is logged with its category, not the engine's wording.
        "setup--linux--prerequisites-lookup-throws" => {
            expected["logs"][1]["text"] = json!(
                "getInstallInfo failed with Error: Failed to parse install info for OracleLaunch with: invalid-json"
            );
        }
        // `legendary-launch-disable-umu-ignored` (quick 261227-k0y): the Disable umu setting is retired and a saved
        // `true` is not read, so this case launches as its sibling without the setting does. The recorded input
        // keeps it.
        "launch--linux--umu-disabled-in-settings" => {
            let (_, sibling) = cases()
                .into_iter()
                .find(|(id, _)| id == "launch--linux--umu")
                .expect("the sibling case");
            expected["runnerCalls"] = sibling["runnerCalls"].clone();
            expected["timeline"] = sibling["timeline"].clone();
            let calls = sibling["rustInvocations"]
                .as_array()
                .expect("the sibling's calls");
            let at = calls
                .iter()
                .position(|call| call[0] == "info_umu_get")
                .expect("the sibling asks for the umu id");
            expected["rustInvocations"]
                .as_array_mut()
                .expect("the case's calls")
                .insert(at, calls[at].clone());
        }
        _ => {}
    }
}

fn drop_writer_timeline(expected: &mut Value) {
    if let Some(items) = expected["timeline"].as_array_mut() {
        items.retain(|entry| !entry.as_str().is_some_and(|e| e.starts_with("writer ")));
    }
}

fn values(list: &Mutex<Vec<Value>>) -> Value {
    Value::Array(list.lock().unwrap().clone())
}

/// One golden case against the Rust op.
async fn replay_case(id: &str, golden: &Value) -> Result<(), String> {
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 20] = [
        "case",
        "op",
        "seed",
        "platform",
        "input",
        "meta",
        "answer",
        "launcherCalls",
        "wineCommands",
        "runnerCalls",
        "statusUpdates",
        "dialogs",
        "logs",
        "writerLines",
        "rustInvocations",
        "storeWrites",
        "bus",
        "timeline",
        "abortCalls",
        "after",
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
    let (rig, places, steps, real_case) = build_rig(id, golden);
    let steps = Arc::new(steps);
    let answer = run_op(&rig, &real_case, &steps, &places).await?;

    let mut expected = golden.clone();
    apply_deltas(id, &mut expected);
    let words = |value: &Value| map_strings(value, &|text| places.golden(text));

    // The answer.
    let got_answer = words(&answer);
    check(got_answer == expected["answer"], || {
        format!("the answer is {got_answer}, golden {}", expected["answer"])
    })?;

    // The launcher's calls, the wine commands and the Rust channels, in the TS shape.
    for (facet, got) in [
        ("launcherCalls", Value::Array(steps.launcher_calls())),
        ("wineCommands", Value::Array(steps.wine_commands())),
        (
            "rustInvocations",
            Value::Array(
                steps
                    .rust_invocations()
                    .into_iter()
                    .chain(rig.epic_calls.lock().unwrap().clone())
                    .collect(),
            ),
        ),
    ] {
        let got = words(&got);
        check(got == expected[facet], || {
            format!(
                "{facet} differ.\nRust:   {got}\ngolden: {}",
                expected[facet]
            )
        })?;
    }

    // Every call the runner saw, in the shape the TS recorded.
    check(rig.runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.runner.misses())
    })?;
    let got_calls = words(&Value::Array(rig.runner.calls()));
    check(got_calls == expected["runnerCalls"], || {
        format!(
            "runner calls differ.\nRust:   {got_calls}\ngolden: {}",
            expected["runnerCalls"]
        )
    })?;
    check(rig.runner.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", rig.runner.unconsumed())
    })?;
    let got_aborts = json!(rig.runner.aborted_ids());
    check(got_aborts == expected["abortCalls"], || {
        format!(
            "abort calls {got_aborts}, golden {}",
            expected["abortCalls"]
        )
    })?;

    // What reached the renderer, the dialogs and the logs.
    let recorded = &rig.recorded;
    for (facet, got) in [
        ("statusUpdates", values(&recorded.status_updates)),
        ("dialogs", values(&recorded.dialogs)),
        ("logs", values(&recorded.logs)),
        ("writerLines", values(&recorded.writer_lines)),
    ] {
        let mut got = words(&got);
        // A golden `prefix: null` is the general log's own (empty) prefix.
        let mut want = expected[facet].clone();
        if facet == "logs" {
            if let Some(lines) = want.as_array_mut() {
                for line in lines {
                    if line["prefix"].is_null() {
                        line["prefix"] = json!("");
                    }
                }
            }
        }
        if facet == "writerLines" {
            let _ = &mut got;
        }
        check(got == want, || {
            format!("{facet} differ.\nRust:   {got}\ngolden: {want}")
        })?;
    }

    // The order of everything. The TS-only forwarder flush has no counterpart.
    let got_order: Vec<String> = rig
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|entry| places.golden(entry))
        .collect();
    let want_order: Vec<String> = expected["timeline"]
        .as_array()
        .ok_or("timeline")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|entry| *entry != "flushLogForwarder")
        .map(str::to_string)
        .collect();
    check(got_order == want_order, || {
        format!("order differs.\nRust:   {got_order:?}\ngolden: {want_order:?}")
    })?;

    // The files the case looked at afterwards.
    if let Some(after) = golden.get("after") {
        let in_prefix = places
            .home
            .join("prefixes/oracle/drive_c/windows/command/EpicGamesLauncher.exe");
        let got = match std::fs::read_to_string(&in_prefix) {
            Ok(text) => json!({ "exists": true, "text": text }),
            Err(_) => json!({ "exists": false }),
        };
        check(got == after["fakeExeInPrefix"], || {
            format!(
                "the fake exe in the prefix is {got}, golden {}",
                after["fakeExeInPrefix"]
            )
        })?;
    }

    // Nothing is left holding the exit.
    check(
        rig.shutdown.drain(Duration::from_millis(100)).is_empty(),
        || "a registrant is still held after the op".to_string(),
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------------------

/// Every case of the slice (`deltas.json` is the list of differences, not a case).
fn cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(id, _)| id != "deltas")
        .collect()
}

fn cases_of(op: &str) -> Vec<(String, Value)> {
    cases()
        .into_iter()
        .filter(|(_, golden)| golden["op"] == op)
        .collect()
}

async fn replay_all(op: &str) -> usize {
    let mut failures = Vec::new();
    let all = cases_of(op);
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
    all.len()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_replays_the_linux_wine_launch_end_to_end() {
    let (id, golden) = cases()
        .into_iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case");
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_launch_golden_replays() {
    assert_eq!(replay_all("launch").await, 52, "the launch cases");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_facts_and_title_golden_replays() {
    assert_eq!(replay_all("facts").await, 6, "the facts cases");
    assert_eq!(replay_all("title").await, 3, "the title cases");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_setup_golden_replays() {
    assert_eq!(replay_all("setup").await, 18, "the setup cases");
}

/// The vacuous-pass guard: the manifest counts the files on disk and the floor is the one 91.1-05 recorded.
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
    let edits: [Edit; 13] = [
        ("answer", &|g| g["answer"]["launched"] = json!(false)),
        ("launcher call", &|g| {
            g["launcherCalls"][0]["step"] = json!("other")
        }),
        ("wine command", &|g| {
            g["wineCommands"] = json!([{ "commandParts": ["x"] }])
        }),
        ("runner argv", &|g| {
            g["runnerCalls"][0]["commandParts"][1] = json!("Other")
        }),
        ("runner env", &|g| {
            g["runnerCalls"][0]["env"]["ORACLE_PRECEDENCE"] = json!("settings")
        }),
        ("spawn class", &|g| {
            g["runnerCalls"][0]["spawnClass"] = json!("helper")
        }),
        ("status update", &|g| {
            g["statusUpdates"][0]["status"] = json!("done")
        }),
        ("dialog", &|g| {
            g["dialogs"] = json!([{ "title": "x", "type": "ERROR" }])
        }),
        (
            "log line",
            &|g| g["logs"] = json!([{ "level": "error", "prefix": "Backend", "text": "extra" }]),
        ),
        (
            "writer line",
            &|g| g["writerLines"] = json!([{ "level": "ERROR", "prefix": "", "text": "extra" }]),
        ),
        ("rust channel", &|g| g["rustInvocations"] = json!([])),
        ("call order", &|g| {
            g["timeline"].as_array_mut().unwrap().swap(1, 2)
        }),
        ("abort call", &|g| g["abortCalls"] = json!(["OracleLaunch"])),
    ];
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        assert!(
            replay_case(&id, &edited).await.is_err(),
            "an edited {what} still replayed"
        );
    }
}

/// The setup replay can fail too: a setup case with an edited wine command or writer line is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_setup_case_fails() {
    let id = "setup--linux--overlay-installed-not-enabled";
    let golden = cases().into_iter().find(|(c, _)| c == id).unwrap().1;
    let mut edited = golden.clone();
    edited["wineCommands"][0]["commandParts"][1] = json!("delete");
    assert!(replay_case(id, &edited).await.is_err());
    let mut edited = golden;
    edited["writerLines"][0]["text"] = json!("EOS Overlay: Disabled");
    assert!(replay_case(id, &edited).await.is_err());
}

#[test]
fn deltas_json_names_exactly_the_differences_this_replay_knows() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut known = DELTAS.to_vec();
    known.sort_unstable();
    assert_eq!(keys, known);
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key} has no reason"
        );
    }
}

/// Each named difference is applied to the case it names, and to no other: the rewrite changes the golden.
#[test]
fn every_delta_changes_the_case_it_names_and_only_that_one() {
    const DELTA_CASES: [&str; 5] = [
        "setup--linux--prerequisites-lookup-throws",
        "launch--windows--runner-throws",
        "launch--windows--verbose-logs",
        "launch--linux--fake-epic-exe-prefix-folder-missing",
        "launch--linux--umu-disabled-in-settings",
    ];
    for (id, golden) in cases() {
        let mut expected = golden.clone();
        apply_deltas(&id, &mut expected);
        assert_eq!(
            expected != golden,
            DELTA_CASES.contains(&id.as_str()),
            "{id}: a delta applied (or missing)"
        );
    }
}

/// 91.1-13's carry-forward (T-91.1-29): launch options that do not split are refused before any run. The launch answers
/// `launched: false` with the exception lines (`Error: <text>`, the flow's wrap of `RunError`), nothing was run, and the
/// funnel, which sends `done` after any `launched: false` answer (`funnel/run.rs`, covered by `gamelib-launch`'s funnel
/// tests), resets the game's status from the `playing` the launch sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_launch_whose_options_do_not_split_fails_through_the_hook_and_runs_nothing() {
    let (id, mut golden) = cases()
        .into_iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case");
    golden["input"]["gameSettings"]["launcherArgs"] = json!("--fast 'unterminated");
    let (rig, places, steps, real_case) = build_rig(&id, &golden);
    let steps = Arc::new(steps);
    let answer = run_op(&rig, &real_case, &steps, &places)
        .await
        .expect("a refused launch is an answer, not a hook failure");
    assert_eq!(answer["launched"], json!(false), "the launch failed");
    assert!(
        rig.runner.calls().is_empty(),
        "nothing ran: {:?}",
        rig.runner.calls()
    );
    let lines = values(&rig.recorded.writer_lines).to_string();
    assert!(
        lines.contains("An exception occurred when launching the game:")
            && lines.contains("Error: The launch options have an unterminated quote"),
        "the game's own log carries the refusal: {lines}"
    );
    let statuses = values(&rig.recorded.status_updates).to_string();
    assert!(
        statuses.contains("playing"),
        "the launch had sent playing, which the funnel's done resets: {statuses}"
    );
}

/// Darwin runs this with the text a Windows replay records: the engine's `\` after a placeholder reads as the golden's
/// `/`, and a backslash outside a placeholder path is kept.
#[test]
fn windows_separators_after_a_placeholder_read_as_the_goldens_slashes() {
    let names = ["<HOME>", "<TOOLS>", "<BIN>", "<CONFIG>"];
    assert_eq!(
        common::slash_after_placeholders("<TOOLS>\\redist\\legendary/EAappInstaller.exe", &names),
        "<TOOLS>/redist/legendary/EAappInstaller.exe"
    );
    assert_eq!(
        common::slash_after_placeholders(
            "\"<TOOLS>\\runtimes\\umu\\umu_run.py\" HKEY\\x <BIN>\\a",
            &names
        ),
        "\"<TOOLS>/runtimes/umu/umu_run.py\" HKEY\\x <BIN>/a"
    );
    assert_eq!(
        common::slash_after_placeholders("\"path\": \"<BIN>\\\\x64\\\\win32\\\\a.exe\"", &names),
        "\"path\": \"<BIN>/x64/win32/a.exe\""
    );
    assert_eq!(
        common::slash_after_placeholders("reg add HKEY_CLASSES_ROOT\\com", &names),
        "reg add HKEY_CLASSES_ROOT\\com"
    );
}

/// The wine half of Stop over the launch steps (98.3-10): the settings are read under the game's engine key, then the
/// shared shutdown runs the command those settings name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_wine_with_the_command_the_launch_settings_name() {
    let shutdowns = [
        (
            json!({ "wineCrossoverBottle": "Bottle",
                    "wineVersion": { "type": "crossover", "wineserver": "/cx/bin/wineserver" } }),
            json!(["engine_bottle_kill_wineserver",
                   [{ "bottleName": "Bottle", "wineserverBin": "/cx/bin/wineserver" }]]),
        ),
        (
            json!({ "winePrefix": "/prefix",
                    "wineVersion": { "type": "wine", "wineserver": "/w/wineserver" } }),
            json!(["spawn_wineserver", [{ "bin": "/w/wineserver", "winePrefix": "/prefix" }]]),
        ),
        (
            json!({ "wineVersion": { "type": "proton" } }),
            json!(["run_shutdown_helper",
                   [{ "commandParts": ["wineboot", "-k"], "protonVerb": "run" }]]),
        ),
    ];
    for (settings, command) in shutdowns {
        let (id, mut golden) = cases()
            .into_iter()
            .find(|(id, _)| id == TRACER)
            .expect("the tracer case");
        golden["input"]["gameSettings"] = settings.clone();
        golden["input"]["engineOverlay"] = json!({});
        let (rig, _places, steps, real_case) = build_rig(&id, &golden);
        let app = real_case["input"]["call"]["appName"]
            .as_str()
            .unwrap()
            .to_string();
        gamelib_legendary::launch::shutdown_game_wine(&rig.ctx, &steps, &app).await;
        let ran = steps.rust_invocations();
        assert_eq!(ran.len(), 2, "{ran:?}");
        assert_eq!(ran[0][0], "engine_launch_settings_get");
        assert_eq!(ran[0][1][0]["key"], format!("legendary:{app}"));
        assert_eq!(ran[1], command);
    }
}
