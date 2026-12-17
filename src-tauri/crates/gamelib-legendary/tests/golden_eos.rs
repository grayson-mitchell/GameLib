//! The Rust replay of `golden/eos` (91-10 recorded 53 cases from the real `eos_overlay.ts` over the scripted legendary
//! runner and its abort hook, on macOS, Windows and Linux, D-13, D-06).
//!
//! A case names an optional seed, `golden/eos/seed/<seed>/`, a synthetic legendary config tree, files to write into the
//! profile (`input.setupFiles`), the per-game settings of the capture title (`input.gameSettings`) and the runner's script.
//! The replay copies the seed under a disposable profile and builds a context over it for the platform the case names,
//! with a `ScriptedRunner` (wrapped so each run's answer and the overlay's download size are observed), a scripted
//! per-game settings seam, a recording renderer emitter, a recording sidecar UI and a recording log sink. It runs the
//! one call the golden lists through `dispatch_sync` and compares what the TS recorded: the result, every runner call
//! (argv, env, abort id, log message prefix, whether it observes), the abort flag and error of each run, the ids
//! aborted, the renderer's messages, the progress frames, the log lines, the library state and the overlay's size.
//!
//! `golden/eos/deltas.json` names the differences:
//! - `eos-bus-events-are-observer-calls`: as in `golden/flows`, each backend bus `progressUpdate-<app>` is one
//!   install observer call, and the bus `gameStatusUpdate` is not sent;
//! - `eos-thrown-is-failed`: where the TS threw a `TypeError` (a proton game with no `winePrefix`; no recorded case throws now) the op answers
//!   `<op>:failed`;
//! - `eos-prefix-from-the-settings-seam`: the Linux prefix lookup reads the settings through the context's
//!   `GameSettingsSource` (D-07), not `getGame(app).getSettings()`;
//! - `eos-install-keeps-the-size-in-mib` (91.1-22): the install sets the probe's size in MiB, the field's unit, where the TS
//!   set bytes (`with_deltas` applies it to the cases it affects);
//! - `eos-latest-version-is-empty-when-not-installed` (91.1-22): a stale `overlay_version.json` is not answered for an overlay that
//!   is not installed;
//! - `eos-overlay-progress-has-a-fixed-title` (91.1-22): the overlay's progress lines are titled `EOS Overlay` and the library lookup
//!   that logged two false alarms before each is not made;
//! - `eos-install-ends-with-the-status-it-had` (91.1-22): a cancelled install ends `canceled`, a failed one `error`, and a probe
//!   that printed no size line stops the install, where the TS ended every one of them `done`;
//! - `legendary-eos-latest-version-missing-file-is-not-signed-in` (91.2-04, D-52b): an installed overlay whose version file is still
//!   missing after the refresh answers `legendary_eos_latest_version:not-signed-in`, where the TS answered an empty version;
//! - `legendary-eos-declined-prefix-is-reported` (91.2-04, D-54): a prefix folder without `user.reg` is logged (one fixed warning) and shown
//!   (one WARNING dialog), where the TS declined it without a word;
//! - `legendary-eos-missing-wine-version-uses-the-default` (91.2-04, D-54): a Linux game with no `wineVersion` is looked up under the
//!   default Wine (`default_wine_is_proton` of the settings seam) instead of answering `<op>:failed`;
//! - `legendary-eos-remove-logs-its-end` (91.2-04, D-54, 91-HUMAN-UAT's required literal): a remove that ran to its end logs
//!   `EOS Overlay removed`, where the TS logged nothing;
//! - `legendary-eos-enabled-probe-reads-its-line` (91.2-04, D-54): the enabled probe decides on the `Overlay enabled: (Yes|No)` line,
//!   so a `Yes` on another line of the same chunk no longer answers true.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingInstallObserver;
use gamelib_engine::testing::{RecordingEmitter, RecordingUi, UiEvent};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_legendary::ctx::{
    GameWineSettings, LegendaryCtx, LegendaryPaths, Platform, ProgressStates,
};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::eos::NO_INSTALL_SIZE_TEXT;
use gamelib_legendary::progress_sink::EOS_OVERLAY_TITLE;
use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::{
    golden_cases, golden_dir, manifest_of, state_snapshot, Chunk, Fragmentation,
    Pipe as TranscriptPipe, RunnerScriptStep, ScriptedGameSettings, ScriptedRunner, Transcript,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "eos";
/// The cases the committed `MANIFEST.json` counts (the TS oracle holds the same constant).
const EOS_FLOOR: usize = 53;
/// The capture title whose Wine prefix a per-game case asks about.
const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
/// `eosOverlayAppName`: the abort id of every overlay run.
const OVERLAY: &str = "98bc04bc842e4906993fd6d6644ffb8d";
const TRACER: &str = "eos--install--macos-fresh";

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

/// The scripted runner, watched: each run's abort flag and error text, the overlay's download size and the number of
/// ids aborted when each run began, and the file a stand-in legendary leaves once a `status` run ends.
struct Observing {
    inner: Arc<ScriptedRunner>,
    progress: ProgressStates,
    results: Mutex<Vec<(bool, Option<String>)>>,
    sizes_at_run: Mutex<Vec<Option<f64>>>,
    aborts_at_run: Mutex<Vec<usize>>,
    /// Written when a `status` run ends: the real legendary writes `overlay_version.json` for a signed-in account.
    writes_after_status: Vec<(PathBuf, String)>,
}

impl LegendaryRunner for Observing {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let size = self
                .progress
                .lock()
                .unwrap()
                .get(OVERLAY)
                .and_then(|state| state.current_download_size());
            self.sizes_at_run.lock().unwrap().push(size);
            self.aborts_at_run
                .lock()
                .unwrap()
                .push(self.inner.aborted_ids().len());
            let is_status = args.command_parts.first().map(String::as_str) == Some("status");
            let result = self.inner.run(args, host, sink).await;
            self.results
                .lock()
                .unwrap()
                .push((result.abort == Some(true), result.error.clone()));
            if is_status {
                for (path, text) in &self.writes_after_status {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, text).unwrap();
                }
            }
            result
        })
    }

    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }
}

fn launch_ctx(
    root: &Path,
    platform: &str,
    recorder: Arc<Recorder>,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
) -> Arc<LaunchCtx> {
    let (engine_platform, info_platform) = match platform {
        "windows" => (EnginePlatform::Windows, InfoPlatform::Windows),
        "linux" => (EnginePlatform::Linux, InfoPlatform::Linux),
        _ => (EnginePlatform::Mac, InfoPlatform::Mac),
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
    scripted: Arc<ScriptedRunner>,
    observing: Arc<Observing>,
    emitter: Arc<RecordingEmitter>,
    ui: Arc<RecordingUi>,
}

impl Rig {
    /// A golden placeholder as a real path text. The default install location is the one the context derives.
    fn expand(&self, text: &str) -> String {
        text.replace(
            "<TOOLS>/eos_overlay",
            &self.ctx.paths.default_eos_overlay_dir.to_string_lossy(),
        )
        .replace("<HOME>", &self.root.join("home").to_string_lossy())
        .replace("<TOOLS>", &self.root.join("tools").to_string_lossy())
        .replace("<CONFIG>", &self.ctx.paths.config_dir.to_string_lossy())
    }

    /// [`Rig::expand`] over every string of a JSON value.
    fn expand_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.expand(text)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|i| self.expand_value(i)).collect())
            }
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.expand_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// A golden placeholder inside the text of a JSON file: a path with a backslash must stay valid JSON.
    fn expand_in_json_text(&self, text: &str) -> String {
        let escaped = |real: String| {
            let quoted = serde_json::to_string(&real).unwrap();
            quoted[1..quoted.len() - 1].to_string()
        };
        text.replace(
            "<TOOLS>/eos_overlay",
            &escaped(
                self.ctx
                    .paths
                    .default_eos_overlay_dir
                    .to_string_lossy()
                    .into_owned(),
            ),
        )
        .replace(
            "<HOME>",
            &escaped(self.root.join("home").to_string_lossy().into_owned()),
        )
        .replace(
            "<TOOLS>",
            &escaped(self.root.join("tools").to_string_lossy().into_owned()),
        )
        .replace(
            "<CONFIG>",
            &escaped(self.ctx.paths.config_dir.to_string_lossy().into_owned()),
        )
    }
}

fn exit_of(value: &Value) -> Value {
    json!({ "code": value["code"], "signal": value["signal"] })
}

/// How a step of the golden's script answers: `status` by subcommand, the two install runs by their exact argv (so the
/// probe and the `-y` run cannot be swapped), the other overlay actions by subcommand.
fn step_of(step: &Value, default_path: &str) -> RunnerScriptStep {
    let desc = step["step"].as_str().expect("a step's description");
    let mut out = if desc.starts_with("status") {
        RunnerScriptStep::for_subcommand("status", "x")
    } else if desc.starts_with("eos-overlay install --path <default>, no -y") {
        RunnerScriptStep::new(&["eos-overlay", "install", "--path", default_path], "x")
    } else if desc.starts_with("eos-overlay install -y --path <default>") {
        RunnerScriptStep::new(
            &["eos-overlay", "install", "-y", "--path", default_path],
            "x",
        )
    } else {
        RunnerScriptStep::for_subcommand("eos-overlay", "x")
    };
    out = match &step["transcript"] {
        Value::String(name) => {
            out.transcript = name.clone();
            out
        }
        Value::Object(inline) => {
            let chunks = inline["chunks"]
                .as_array()
                .expect("an inline transcript's chunks")
                .iter()
                .map(|c| Chunk {
                    pipe: match c["pipe"].as_str() {
                        Some("stdout") => TranscriptPipe::Stdout,
                        _ => TranscriptPipe::Stderr,
                    },
                    text: c["text"].as_str().unwrap_or("").to_string(),
                })
                .collect();
            out.with_inline(Transcript {
                case_id: inline["caseId"].as_str().unwrap_or("inline").to_string(),
                chunks,
                meta: json!({ "source": inline["source"], "exit": exit_of(&inline["exit"]) }),
            })
        }
        other => panic!("a transcript of {other}"),
    };
    out.fragmented(match step["fragment"].as_str() {
        Some("whole") => Fragmentation::Whole,
        Some("line") => Fragmentation::Line,
        Some("split-mid-line") => Fragmentation::SplitMidLine,
        _ => Fragmentation::Recorded,
    })
}

/// A rig over the case's seed, files and settings. `hold_install` holds the `-y` install run after its first piece,
/// so a cancel from the renderer lands while that run is delivering.
fn build_rig(top: &Value, hold_install: bool) -> Rig {
    let input = &top["input"];
    let platform = top["platform"].as_str().expect("a platform");
    let home = FakeHome::new("legendary-eos-");
    let root = home.root().to_path_buf();
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();

    let recorder = Arc::new(Recorder::default());
    let emitter = Arc::new(RecordingEmitter::new());
    let ui = Arc::new(RecordingUi::new());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let default_path = paths.default_eos_overlay_dir.to_string_lossy().into_owned();
    let script: Vec<RunnerScriptStep> = input["runnerScript"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|step| {
            let step = step_of(step, &default_path);
            if hold_install
                && step
                    .argv
                    .as_ref()
                    .is_some_and(|a| a.contains(&"-y".to_string()))
            {
                step.held_after_first_piece()
            } else {
                step
            }
        })
        .collect();
    let scripted = ScriptedRunner::new(
        script,
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );

    let launch = launch_ctx(
        &root,
        platform,
        recorder.clone(),
        emitter.clone(),
        ui.clone(),
    );
    let mut writes = Vec::new();
    for (path, text) in top
        .get("legendaryWrites")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        writes.push((
            PathBuf::from(path.replace("<CONFIG>", &paths.config_dir.to_string_lossy())),
            text.as_str().expect("a written text").to_string(),
        ));
    }
    let base = LegendaryCtx::new(
        launch,
        paths,
        match platform {
            "windows" => Platform::Windows,
            "linux" => Platform::Linux,
            _ => Platform::Mac,
        },
        false,
    );
    let observing = Arc::new(Observing {
        inner: scripted.clone(),
        progress: base.progress().clone(),
        results: Mutex::new(Vec::new()),
        sizes_at_run: Mutex::new(Vec::new()),
        aborts_at_run: Mutex::new(Vec::new()),
        writes_after_status: writes,
    });
    let mut ctx = base.with_runner(observing.clone());

    let mut rig = Rig {
        _home: home,
        root,
        ctx: ctx.clone(),
        recorder,
        scripted,
        observing,
        emitter,
        ui,
    };

    // The per-game settings of the capture title, through the seam (D-07).
    let mut settings = ScriptedGameSettings::new();
    if let Some(game) = input["gameSettings"].as_object() {
        let wine_prefix = game
            .get("winePrefix")
            .and_then(Value::as_str)
            .map(|p| rig.expand(p));
        let proton = game
            .get("wineVersion")
            .and_then(Value::as_object)
            .map(|v| v.get("type").and_then(Value::as_str) == Some("proton"));
        settings = settings.with(
            APP,
            GameWineSettings {
                wine_prefix,
                proton,
            },
        );
    }
    ctx = ctx.with_game_settings(Arc::new(settings));
    rig.ctx = ctx;

    if let Some(seed) = top["seed"].as_str() {
        let seed_dir = golden_dir(SLICE).join("seed").join(seed);
        assert!(seed_dir.is_dir(), "no seed {seed}");
        copy_tree(&seed_dir, &rig.ctx.paths.config_dir);
    }
    for (path, text) in input["setupFiles"].as_object().into_iter().flatten() {
        let target = PathBuf::from(rig.expand(path));
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(
            &target,
            rig.expand_in_json_text(text.as_str().expect("a file's text")),
        )
        .unwrap();
    }
    gamelib_legendary::library::init(&rig.ctx);
    rig
}

fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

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

// ---------------------------------------------------------------------------------------------------------
// The call a case makes
// ---------------------------------------------------------------------------------------------------------

/// The op and arguments of the golden's call label (`install()`, `remove('true')`, `enable(<app>)`).
fn parse_label(label: &str) -> Result<(&'static str, Vec<Value>), String> {
    let app = |inner: &str| json!({ "appName": inner });
    match label {
        "install()" => return Ok(("legendary_eos_install", vec![host()])),
        "getStatus()" => return Ok(("legendary_eos_status", vec![])),
        "getLatestVersion()" => return Ok(("legendary_eos_latest_version", vec![host()])),
        "updateInfo()" => return Ok(("legendary_eos_update_info", vec![host()])),
        "isEnabled()" => return Ok(("legendary_eos_is_enabled", vec![json!({}), host()])),
        _ => {}
    }
    let (name, rest) = label
        .split_once('(')
        .ok_or_else(|| format!("no arguments in {label:?}"))?;
    let inner = rest
        .strip_suffix(')')
        .ok_or_else(|| format!("no closing bracket in {label:?}"))?;
    match name {
        "enable" => Ok(("legendary_eos_enable", vec![app(inner), host()])),
        "disable" => Ok(("legendary_eos_disable", vec![app(inner), host()])),
        "isEnabled" => Ok(("legendary_eos_is_enabled", vec![app(inner), host()])),
        "remove" => {
            // The renderer's raw confirmation, as the TS label printed it.
            let confirmation = match inner {
                "true" => Some(json!(true)),
                "false" => Some(json!(false)),
                "1" => Some(json!(1)),
                "'true'" => Some(json!("true")),
                "{}" => Some(json!({})),
                "undefined" => None,
                other => return Err(format!("a confirmation this replay does not know: {other}")),
            };
            let wire = match confirmation {
                Some(value) => json!({ "confirmed": value }),
                None => json!({}),
            };
            Ok(("legendary_eos_remove", vec![wire, host()]))
        }
        other => Err(format!("a call this replay does not know: {other}")),
    }
}

/// The install cases whose `-y` run printed no `Download size:` line, so the size the install set is also the size it left.
const SIZE_LEFT_BY_THE_INSTALL: [&str; 1] = ["eos--install--macos-install-error-is-returned"];

/// The install cases whose `-y` run was ended from outside: the renderer is told `canceled`, where the TS said `done`.
const INSTALL_CANCELED: [&str; 1] = ["eos--install--macos-aborted-during-the-install-run"];
/// The install cases whose `-y` run failed: the renderer is told `error`, where the TS said `done`.
const INSTALL_FAILED: [&str; 1] = ["eos--install--macos-install-error-is-returned"];
/// The install case whose size probe printed no `Download size:` line: the install stops there.
const PROBE_WITHOUT_A_SIZE: &str = "eos--install--macos-probe-without-a-size-line";

/// The case whose overlay is installed but whose `overlay_version.json` is still missing after the refresh: the TS answered an empty version.
const MISSING_VERSION_FILE: &str =
    "eos--getLatestVersion--macos-installed-file-still-missing-logs-an-error";

/// The cases that decline a prefix folder with no `user.reg`: the TS said nothing, the Rust op logs one warning and raises one dialog.
const DECLINED_PREFIX: [&str; 4] = [
    "eos--enable--linux-invalid-prefix-answers-not-enabled",
    "eos--disable--linux-invalid-prefix-runs-nothing",
    "eos--isEnabled--linux-invalid-prefix-is-false-with-no-run",
    // The game has no `wineVersion` and no `winePrefix` either: it uses the default Wine (below), and its prefix is declined.
    NO_WINE_VERSION,
];

/// The case whose game settings have no `wineVersion`: the TS threw on its `.type`, the Rust op uses the default Wine.
const NO_WINE_VERSION: &str = "eos--enable--linux-game-without-settings-throws";

/// The log line of a declined prefix (fixed, no path), and the dialog the UI is sent with it: the window is raised, then one WARNING.
const DECLINED_PREFIX_LOG: &str = "EOS overlay: the game's Wine prefix is not set up yet";
const DECLINED_PREFIX_TITLE: &str = "Warning";
const DECLINED_PREFIX_BODY: &str =
    "The game's Wine prefix is not set up yet. Run the game once, then try again.";

/// The remove cases whose run ended cleanly: the Rust op logs `EOS Overlay removed` after them, the TS logged nothing.
const REMOVE_RAN: [&str; 2] = [
    "eos--remove--macos-confirmed-true-runs-remove",
    "eos--remove--windows-confirmed-true-runs-remove",
];

/// The case whose output arrives as one chunk: `Overlay enabled: No` shares it with a `present: Yes` line, and the TS read true.
const ENABLED_YES_ON_ANOTHER_LINE: &str =
    "eos--isEnabled--windows-registry-lines-in-one-chunk-read-a-yes-from-another-line";

/// The case whose overlay is not installed but whose `overlay_version.json` is still there: the TS answered the file's version.
const STALE_VERSION_FILE: &str = "eos--getLatestVersion--macos-version-file-present-not-installed";

/// The install cases that send progress: their log lines hold the title lookup's two false alarms and an empty title.
const INSTALL_WITH_PROGRESS: [&str; 4] = [
    "eos--install--linux-fresh",
    "eos--install--macos-fresh",
    "eos--install--macos-update-when-installed",
    "eos--install--windows-fresh",
];

/// Sets the status of the last `gameStatusUpdate` the renderer was sent, in the golden's `frontend` and in its `bus` (which repeats it).
fn end_status(golden: &mut Value, status: &str) {
    for facet in ["frontend", "bus"] {
        let last = golden[facet]
            .as_array_mut()
            .and_then(|messages| {
                messages
                    .iter_mut()
                    .rev()
                    .find(|m| m["channel"] == "gameStatusUpdate")
            })
            .expect("a status message");
        last["payload"]["status"] = json!(status);
    }
}

/// The golden as the fixed Rust behaviour answers it (91.1-22): each fix is named in `deltas.json` and applied here, to exactly the
/// cases it affects and nowhere else, so every other facet of every case is still compared as the TS recorded it.
///
/// - `eos-install-keeps-the-size-in-mib`: the size the install sets on the overlay is the probe's size in MiB, the unit of the
///   `Download size:` line and of the parser's field, where the TS set bytes. The golden's byte figures are divided by 1024 twice.
/// - `eos-install-ends-with-the-status-it-had`: the install's last status is `canceled` for a run ended from outside and `error` for a
///   run that failed, where the TS said `done` for both; and a probe that printed no size line stops the install (the `-y` run is not
///   made, no size is set, the answer is the fixed text and the status `error`).
/// - `eos-latest-version-is-empty-when-not-installed`: an overlay that is not installed answers an empty version, where the TS answered the
///   version a stale `overlay_version.json` still held.
/// - `legendary-eos-latest-version-missing-file-is-not-signed-in`: an installed overlay whose version file is still missing after the
///   refresh answers the error text `legendary_eos_latest_version:not-signed-in` (the golden's `error`), where the TS answered an empty version.
/// - `legendary-eos-declined-prefix-is-reported`: each declined-prefix case logs the fixed warning (the golden's logs gain it) and the
///   replay expects the dialog (see `declined_prefix_dialogs`), where the TS logged and showed nothing.
/// - `legendary-eos-missing-wine-version-uses-the-default`: the case whose game has no `wineVersion` answers `{ wasEnabled: false }` (the
///   golden's `threw` is removed), its prefix being declined like any other with no `user.reg` (see the delta above for its log and dialog).
/// - `legendary-eos-remove-logs-its-end`: each remove that ran logs `EOS Overlay removed` (Info, Legendary) as its last line.
/// - `legendary-eos-enabled-probe-reads-its-line`: the probe answers what its `Overlay enabled` line says, so the one-chunk case whose
///   `Yes` is on another line answers false, where the TS answered true.
/// - `eos-overlay-progress-has-a-fixed-title`: the overlay's progress lines are titled `EOS Overlay` and the title lookup that logged a
///   warning and an error before every one of them is not made, where the TS wrote `Progress for : ...` after both.
fn with_deltas(id: &str, golden: &Value) -> Value {
    let mut out = golden.clone();
    if INSTALL_WITH_PROGRESS.contains(&id) {
        let lookup = [
            format!("Requested game {OVERLAY} was not found in library"),
            format!(
                "Could not get game info for {OVERLAY}, returning empty object. Something is probably gonna go wrong soon"
            ),
        ];
        let logs = out["logs"].as_array_mut().expect("logs");
        logs.retain(|line| {
            !line["text"]
                .as_str()
                .is_some_and(|text| lookup.iter().any(|l| l == text))
        });
        for line in logs.iter_mut() {
            if let Some(rest) = line["text"]
                .as_str()
                .and_then(|text| text.strip_prefix("Progress for : "))
            {
                line["text"] = json!(format!("Progress for {EOS_OVERLAY_TITLE}: {rest}"));
            }
        }
    }
    if id == STALE_VERSION_FILE {
        out["calls"][0]["result"] = json!("");
    }
    if id == NO_WINE_VERSION {
        out["calls"][0] =
            json!({ "call": out["calls"][0]["call"].clone(), "result": { "wasEnabled": false } });
    }
    if DECLINED_PREFIX.contains(&id) {
        out["logs"].as_array_mut().expect("logs").push(
            json!({ "level": "warning", "prefix": "Legendary", "text": DECLINED_PREFIX_LOG }),
        );
    }
    if REMOVE_RAN.contains(&id) {
        out["logs"]
            .as_array_mut()
            .expect("logs")
            .push(json!({ "level": "info", "prefix": "Legendary", "text": "EOS Overlay removed" }));
    }
    if id == ENABLED_YES_ON_ANOTHER_LINE {
        out["calls"][0]["result"] = json!(false);
    }
    if id == MISSING_VERSION_FILE {
        out["calls"][0]
            .as_object_mut()
            .expect("a call")
            .remove("result");
        out["calls"][0]["error"] = json!("legendary_eos_latest_version:not-signed-in");
    }
    if INSTALL_CANCELED.contains(&id) {
        end_status(&mut out, "canceled");
    }
    if INSTALL_FAILED.contains(&id) {
        end_status(&mut out, "error");
    }
    if id == PROBE_WITHOUT_A_SIZE {
        for (facet, keep) in [("runnerCalls", 1), ("runnerResults", 1)] {
            out[facet].as_array_mut().expect(facet).truncate(keep);
        }
        out["input"]["runnerScript"]
            .as_array_mut()
            .expect("a runner script")
            .truncate(1);
        out.as_object_mut().expect("a case").remove("overlayGame");
        out["calls"][0]["result"] = json!(NO_INSTALL_SIZE_TEXT);
        end_status(&mut out, "error");
    }
    if let Some(game) = out.get_mut("overlayGame") {
        let mib = |value: &mut Value| {
            if let Some(bytes) = value.as_f64() {
                *value = json!(bytes / 1024f64.powi(2));
            }
        };
        for call in game
            .get_mut("setCurrentDownloadSizeCalls")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            mib(call);
        }
        if SIZE_LEFT_BY_THE_INSTALL.contains(&id) {
            if let Some(left) = game.get_mut("currentDownloadSize") {
                mib(left);
            }
        }
    }
    out
}

/// The UI events that are dialogs, in the order the op sent them: the window raised, then the notice, for a declined prefix and nothing
/// for any other case (the TS showed no dialog from an EOS op).
fn declined_prefix_dialogs(id: &str) -> Vec<UiEvent> {
    if !DECLINED_PREFIX.contains(&id) {
        return Vec::new();
    }
    vec![
        UiEvent::RaiseMainWindow,
        UiEvent::ShowDialog {
            title: DECLINED_PREFIX_TITLE.to_string(),
            body: DECLINED_PREFIX_BODY.to_string(),
            kind: "WARNING".to_string(),
            ack_id: String::new(),
        },
    ]
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, recorded: &Value) -> Result<(), String> {
    let golden = &with_deltas(id, recorded);
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 18] = [
        "case",
        "op",
        "seed",
        "platform",
        "input",
        "meta",
        "calls",
        "runnerCalls",
        "rustInvocations",
        "storeWrites",
        "frontend",
        "bus",
        "logs",
        "state",
        "runnerResults",
        "abortCalls",
        "overlayGame",
        "legendaryWrites",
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
    check(
        golden["rustInvocations"] == json!([]) && golden["storeWrites"] == json!([]),
        || "the golden records a rust invocation or a store write".to_string(),
    )?;

    let observed = RecordingInstallObserver::on_this_thread();
    let calls = golden["calls"].as_array().ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let label = calls[0]["call"].as_str().ok_or("a call's label")?;
    let (op, args) = parse_label(label)?;

    // A cancel from the renderer during the `-y` run: the golden's second run was ended and two ids were aborted.
    let cancelled_mid_install = op == "legendary_eos_install"
        && golden["abortCalls"]
            .as_array()
            .is_some_and(|a| a.len() == 2)
        && golden["runnerResults"][1]["abort"] == true;
    let rig = build_rig(golden, cancelled_mid_install);

    let outcome = if cancelled_mid_install {
        // Waits for the `-y` run to be held mid-delivery, then cancels it as the renderer does.
        std::thread::scope(|scope| {
            let canceller = scope.spawn(|| {
                let started = std::time::Instant::now();
                while rig.scripted.held_runs() == 0 {
                    assert!(
                        started.elapsed() < std::time::Duration::from_secs(20),
                        "the install run was never held"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                rig.scripted.abort(OVERLAY);
            });
            let outcome = dispatch_sync(op, &args, &rig.ctx);
            canceller.join().unwrap();
            outcome
        })
    } else {
        dispatch_sync(op, &args, &rig.ctx)
    };

    // The result. A TS exception is `<op>:failed` (`eos-thrown-is-failed`).
    let want = match (calls[0].get("threw"), calls[0].get("error")) {
        (Some(_), _) => Err(format!("{op}:failed")),
        // A distinct answer a delta names (`legendary-eos-latest-version-missing-file-is-not-signed-in`).
        (None, Some(error)) => Err(error.as_str().ok_or("a call's error text")?.to_string()),
        (None, None) => Ok(rig.expand_value(calls[0].get("result").unwrap_or(&Value::Null))),
    };
    check(outcome == want, || {
        format!("{label}: Rust answered {outcome:?}, golden {want:?}")
    })?;

    // Every call the runner saw, in order, in the shape the TS recorded; and every scripted step used.
    check(rig.scripted.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.scripted.misses())
    })?;
    check(rig.scripted.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", rig.scripted.unconsumed())
    })?;
    // The env keeps its `<CONFIG>` placeholder (the scripted runner records it so); only the argv names real paths.
    let mut want_calls = golden["runnerCalls"].clone();
    for call in want_calls.as_array_mut().into_iter().flatten() {
        call["commandParts"] = rig.expand_value(&call["commandParts"]);
    }
    let got_calls = Value::Array(rig.scripted.calls());
    check(got_calls == want_calls, || {
        format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
    })?;

    // What each run answered (the abort flag and the error text the flows read) and the ids aborted.
    let got_results = Value::Array(
        rig.observing
            .results
            .lock()
            .unwrap()
            .iter()
            .map(|(abort, error)| json!({ "abort": abort, "error": error }))
            .collect(),
    );
    check(got_results == golden["runnerResults"], || {
        format!(
            "run results differ.\nRust:   {got_results}\ngolden: {}",
            golden["runnerResults"]
        )
    })?;
    let want_aborts = golden.get("abortCalls").cloned().unwrap_or(json!([]));
    let got_aborts = json!(rig.scripted.aborted_ids());
    check(got_aborts == want_aborts, || {
        format!("aborted ids differ.\nRust:   {got_aborts}\ngolden: {want_aborts}")
    })?;

    // What the renderer was sent.
    let want_frontend = golden["frontend"].as_array().ok_or("no frontend")?.clone();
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

    // The bus emits `progressUpdate-<app>` are the install observer's payloads, one to one; the bus
    // `gameStatusUpdate` entries repeat the renderer's and are not sent (`eos-bus-events-are-observer-calls`).
    let bus = golden["bus"].as_array().ok_or("no bus")?;
    let bus_statuses: Vec<&Value> = bus
        .iter()
        .filter(|m| m["channel"] == "gameStatusUpdate")
        .map(|m| &m["payload"])
        .collect();
    let frontend_statuses: Vec<&Value> = want_frontend
        .iter()
        .filter(|m| m["channel"] == "gameStatusUpdate")
        .map(|m| &m["payload"])
        .collect();
    check(bus_statuses == frontend_statuses, || {
        "the golden's bus gameStatusUpdate entries differ from the renderer's".to_string()
    })?;
    let want_observed: Vec<Value> = bus
        .iter()
        .filter(|m| {
            m["channel"]
                .as_str()
                .is_some_and(|c| c.starts_with("progressUpdate-"))
        })
        .map(|m| m["payload"].clone())
        .collect();
    let got_observed = observed.progress_payloads();
    check(got_observed == want_observed, || {
        format!("observed progress differs.\nRust:   {got_observed:?}\ngolden: {want_observed:?}")
    })?;
    // The library's own mirror frames (91.1-14) are Rust-only and have no TS golden: the recorded frames are the
    // progress ones.
    let (got_dialogs, got_frames): (Vec<UiEvent>, Vec<UiEvent>) = rig
        .ui
        .events()
        .into_iter()
        .filter(|e| {
            !matches!(e, UiEvent::SendToSidecar { channel, .. }
                if channel == gamelib_legendary::mirror::LEGENDARY_MIRROR_FRAME_CHANNEL)
        })
        .partition(|e| matches!(e, UiEvent::RaiseMainWindow | UiEvent::ShowDialog { .. }));
    let want_dialogs = declined_prefix_dialogs(id);
    check(got_dialogs == want_dialogs, || {
        format!("dialogs differ.\nRust:   {got_dialogs:?}\ngolden: {want_dialogs:?}")
    })?;
    check(got_frames.is_empty(), || {
        format!("the run sent the sidecar a frame: {got_frames:?}")
    })?;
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

    // The log lines, in order; none names a path (Prohibition 1).
    let want_logs = golden["logs"].as_array().ok_or("no logs")?;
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
        check(!text.contains(&root_text), || {
            format!("a log line names a path: {text:?}")
        })?;
    }

    // The library state (the overlay has no game info of its own).
    let got_state = state_snapshot(&rig.ctx).to_value();
    check(got_state == golden["state"], || {
        format!(
            "state differs.\nRust:   {got_state}\ngolden: {}",
            golden["state"]
        )
    })?;

    // The size the install set on the overlay's progress state, and what the `-y` run left there.
    if let Some(game) = golden.get("overlayGame") {
        let sizes = rig.observing.sizes_at_run.lock().unwrap().clone();
        check(sizes.len() == 2 && sizes[0].is_none(), || {
            format!("the overlay's size before the probe or the run count: {sizes:?}")
        })?;
        let set: Vec<f64> = sizes[1].into_iter().collect();
        let want_set: Vec<f64> = game["setCurrentDownloadSizeCalls"]
            .as_array()
            .ok_or("setCurrentDownloadSizeCalls")?
            .iter()
            .map(|n| n.as_f64().ok_or("a size"))
            .collect::<Result<_, _>>()?;
        check(set == want_set, || {
            format!("the size set on the overlay was {set:?}, golden {want_set:?}")
        })?;
        if let Some(want_final) = game.get("currentDownloadSize") {
            let got_final = rig
                .ctx
                .progress()
                .lock()
                .unwrap()
                .get(OVERLAY)
                .and_then(|state| state.current_download_size());
            check(got_final == want_final.as_f64(), || {
                format!("the overlay's size after the run is {got_final:?}, golden {want_final}")
            })?;
        }
    }
    Ok(())
}

/// Every case of the slice (`deltas.json` is not one).
fn eos_cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(name, _)| name.starts_with("eos--"))
        .collect()
}

fn install_cases() -> Vec<(String, Value)> {
    eos_cases()
        .into_iter()
        .filter(|(name, _)| name.starts_with("eos--install--"))
        .collect()
}

#[test]
fn the_tracer_install_runs_the_probe_aborted_from_its_sink_then_the_install() {
    let (id, golden) = eos_cases()
        .into_iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    replay_case(&id, &golden).unwrap_or_else(|e| panic!("{id}: {e}"));

    // Exactly one abort, with the overlay's app name, and it landed before the `-y` run began.
    let top = &golden;
    let rig = build_rig(top, false);
    let (op, args) = parse_label("install()").unwrap();
    dispatch_sync(op, &args, &rig.ctx).unwrap();
    assert_eq!(rig.scripted.aborted_ids(), vec![OVERLAY.to_string()]);
    assert_eq!(*rig.observing.aborts_at_run.lock().unwrap(), vec![0, 1]);
    let calls = rig.scripted.calls();
    assert_eq!(calls.len(), 2);
    assert!(!calls[0]["commandParts"]
        .as_array()
        .unwrap()
        .contains(&json!("-y")));
    assert!(calls[1]["commandParts"]
        .as_array()
        .unwrap()
        .contains(&json!("-y")));
    // The probe is the only run that was ended from a sink; the install ran to its end.
    let results = rig.observing.results.lock().unwrap().clone();
    assert_eq!(results, vec![(true, None), (false, None)]);
}

/// The size the install sets on the overlay is the probe's size in MiB, one unit in the one field (91.1-22): 247.00 MiB is 247, never
/// 258998272, and a run that printed no size line of its own leaves exactly that figure.
#[test]
fn the_install_sets_the_probes_size_in_mib_and_a_run_with_no_size_line_leaves_it() {
    for (id, want_set, want_left) in [
        (TRACER, 247.0, 247.0),
        (
            "eos--install--macos-install-error-is-returned",
            247.0,
            247.0,
        ),
    ] {
        let golden = golden_named(id);
        // The recorded golden holds the TS's bytes; the delta turns them into what the fixed op sets.
        assert_eq!(
            golden["overlayGame"]["setCurrentDownloadSizeCalls"][0].as_f64(),
            Some(258_998_272.0),
            "{id}: the golden records bytes"
        );
        let rig = build_rig(&with_deltas(id, &golden), false);
        let (op, args) = parse_label("install()").unwrap();
        let _ = dispatch_sync(op, &args, &rig.ctx);
        let sizes = rig.observing.sizes_at_run.lock().unwrap().clone();
        assert_eq!(
            sizes[1],
            Some(want_set),
            "{id}: the size set before the run"
        );
        let left = rig
            .ctx
            .progress()
            .lock()
            .unwrap()
            .get(OVERLAY)
            .and_then(|state| state.current_download_size());
        assert_eq!(left, Some(want_left), "{id}: the size after the run");
    }
}

/// A probe that prints no size line stops the install (91.1-22): the `-y` run is never made, no size is set, the renderer is told `installing`
/// and then `error`, and the answer is the fixed text. A cancel and a failure end with their own status, and nothing else ends `done` but a
/// finished install.
#[test]
fn a_probe_with_no_size_line_stops_the_install_and_each_ending_has_its_own_status() {
    let golden = golden_named(PROBE_WITHOUT_A_SIZE);
    let rig = build_rig(&with_deltas(PROBE_WITHOUT_A_SIZE, &golden), false);
    let (op, args) = parse_label("install()").unwrap();
    assert_eq!(
        dispatch_sync(op, &args, &rig.ctx),
        Ok(json!(NO_INSTALL_SIZE_TEXT))
    );
    let calls = rig.scripted.calls();
    assert_eq!(calls.len(), 1, "only the probe ran: {calls:?}");
    assert!(!calls[0]["commandParts"]
        .as_array()
        .unwrap()
        .contains(&json!("-y")));
    assert!(
        rig.ctx.progress().lock().unwrap().get(OVERLAY).is_none(),
        "no size was set"
    );
    let statuses: Vec<String> = rig
        .emitter
        .pushed()
        .into_iter()
        .filter(|(channel, _)| channel == "gameStatusUpdate")
        .map(|(_, args)| args[0]["status"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(statuses, ["installing", "error"]);

    // The last status of every other install case is the one its ending names.
    for (id, golden) in install_cases() {
        if id == PROBE_WITHOUT_A_SIZE {
            continue;
        }
        let want = if INSTALL_CANCELED.contains(&id.as_str()) {
            "canceled"
        } else if INSTALL_FAILED.contains(&id.as_str()) {
            "error"
        } else {
            "done"
        };
        let last = with_deltas(&id, &golden)["frontend"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|m| m["channel"] == "gameStatusUpdate")
            .map(|m| m["payload"]["status"].as_str().unwrap().to_string());
        assert_eq!(last.as_deref(), Some(want), "{id}");
    }
}

/// An overlay that is not installed answers an empty version whatever `overlay_version.json` holds (91.1-22), and runs nothing; an installed one
/// still answers the file's `buildVersion`.
#[test]
fn the_latest_version_of_an_overlay_that_is_not_installed_is_empty_whatever_the_file_holds() {
    let golden = golden_named(STALE_VERSION_FILE);
    assert_eq!(
        golden["calls"][0]["result"],
        json!("3.4.5-oracle"),
        "the golden records the stale file's version"
    );
    assert_eq!(replay_case(STALE_VERSION_FILE, &golden), Ok(()));
    let rig = build_rig(&with_deltas(STALE_VERSION_FILE, &golden), false);
    let (op, args) = parse_label("getLatestVersion()").unwrap();
    assert_eq!(dispatch_sync(op, &args, &rig.ctx), Ok(json!("")));
    assert!(rig.scripted.calls().is_empty(), "nothing was run");
    // Installed with the file there: the version, as recorded.
    let installed = golden_named("eos--getLatestVersion--macos-installed-with-version-file");
    assert_eq!(installed["calls"][0]["result"], json!("3.4.5-oracle"));
    assert_eq!(
        replay_case(
            "eos--getLatestVersion--macos-installed-with-version-file",
            &installed
        ),
        Ok(())
    );
}

/// The overlay's progress lines are titled `EOS Overlay` and make no library lookup (91.1-22): the install writes no warning and no error, and
/// every `Progress for` line names the overlay. The four cases that send progress are the ones the delta rewrites, and no other install case
/// logs anything.
#[test]
fn the_overlays_progress_lines_have_a_fixed_title_and_log_no_false_alarm() {
    let cases = install_cases();
    let with_progress: Vec<&str> = cases
        .iter()
        .filter(|(_, golden)| {
            golden["logs"]
                .as_array()
                .is_some_and(|logs| !logs.is_empty())
        })
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(
        with_progress.to_vec(),
        INSTALL_WITH_PROGRESS,
        "the delta is applied to exactly the cases that log progress"
    );
    let golden = golden_named(TRACER);
    let rig = build_rig(&with_deltas(TRACER, &golden), false);
    let (op, args) = parse_label("install()").unwrap();
    dispatch_sync(op, &args, &rig.ctx).unwrap();
    let lines = rig.recorder.lines.lock().unwrap().clone();
    assert!(!lines.is_empty(), "the install logged its progress");
    for (level, _, text) in &lines {
        assert_eq!(*level, Level::Info, "{text}");
        assert!(text.starts_with("Progress for EOS Overlay: "), "{text}");
    }
}

#[test]
fn every_install_case_replays() {
    let cases = install_cases();
    assert!(
        cases.len() >= 7,
        "{} install cases, the oracle recorded 7",
        cases.len()
    );
    for (id, golden) in &cases {
        replay_case(id, golden).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

#[test]
fn the_floor_equals_the_manifest() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(floor, EOS_FLOOR, "MANIFEST floor");
    assert_eq!(count, EOS_FLOOR, "MANIFEST count");
}

// ---------------------------------------------------------------------------------------------------------
// The comparison can fail (82 D-05)
// ---------------------------------------------------------------------------------------------------------

/// `golden` with the value at `path` (object keys and array indices) replaced, or added when the last key is absent.
fn planted(golden: &Value, path: &[&str], with: Value) -> Value {
    let mut edited = golden.clone();
    let (last, parents) = path.split_last().expect("a path");
    let mut at = &mut edited;
    for step in parents {
        at = match step.parse::<usize>() {
            Ok(index) => at.get_mut(index),
            Err(_) => at.get_mut(*step),
        }
        .unwrap_or_else(|| panic!("no {step} in the golden at {path:?}"));
    }
    match last.parse::<usize>() {
        Ok(index) => *at.get_mut(index).expect("an index of the golden") = with,
        Err(_) => {
            at.as_object_mut()
                .expect("an object of the golden")
                .insert((*last).to_string(), with);
        }
    }
    edited
}

fn golden_named(id: &str) -> Value {
    eos_cases()
        .into_iter()
        .find(|(name, _)| name == id)
        .unwrap_or_else(|| panic!("no case {id}"))
        .1
}

#[test]
fn a_planted_mismatch_in_any_part_of_the_install_tracer_fails_the_replay() {
    let golden = golden_named(TRACER);
    assert_eq!(replay_case(TRACER, &golden), Ok(()));
    let edits: Vec<(&str, Vec<&str>, Value)> = vec![
        ("the answer", vec!["calls", "0", "result"], json!("oops")),
        (
            "the probe's argv",
            vec!["runnerCalls", "0", "commandParts", "1"],
            json!("update"),
        ),
        (
            "the install's argv (-y)",
            vec!["runnerCalls", "1", "commandParts", "2"],
            json!("--path"),
        ),
        (
            "the probe's abort id",
            vec!["runnerCalls", "0", "abortId"],
            json!("other"),
        ),
        (
            "a log message prefix",
            vec!["runnerCalls", "1", "logMessagePrefix"],
            json!("Installing"),
        ),
        (
            "whether the probe observes",
            vec!["runnerCalls", "0", "observes"],
            json!(false),
        ),
        (
            "the probe's abort flag",
            vec!["runnerResults", "0", "abort"],
            json!(false),
        ),
        (
            "the ids aborted",
            vec!["abortCalls"],
            json!([OVERLAY, OVERLAY]),
        ),
        (
            "the first status message",
            vec!["frontend", "0", "payload", "status"],
            json!("updating"),
        ),
        (
            "a progress payload",
            vec!["frontend", "1", "payload", "progress", "percent"],
            json!(4.04),
        ),
        (
            "a bus payload (the frame)",
            vec!["bus", "1", "payload", "progress", "eta"],
            json!("00:00:12"),
        ),
        ("a log line", vec!["logs", "2", "text"], json!("Progress")),
        (
            "the size set on the overlay",
            vec!["overlayGame", "setCurrentDownloadSizeCalls", "0"],
            json!(247),
        ),
        (
            "the size the run left",
            vec!["overlayGame", "currentDownloadSize"],
            json!(258998272),
        ),
        ("the library state", vec!["state", "allGames"], json!(["x"])),
    ];
    for (what, path, with) in edits {
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// Every case, and the other branches
// ---------------------------------------------------------------------------------------------------------

#[test]
fn every_eos_case_replays_at_the_floor() {
    let cases = eos_cases();
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(cases.len(), count, "cases on disk against MANIFEST.count");
    assert!(
        cases.len() >= EOS_FLOOR,
        "{} cases, the floor is {EOS_FLOOR}",
        cases.len()
    );
    let mut failures = Vec::new();
    for (id, golden) in &cases {
        if let Err(error) = replay_case(id, golden) {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // `--show-output` prints this line for the plan's verify.
    println!("golden eos: compared {} floor {EOS_FLOOR}", cases.len());
    assert!(floor <= cases.len());
}

/// The corpus holds every op, and the four ops whose command differs by platform hold a case on each platform.
#[test]
fn the_corpus_covers_every_op_and_the_platform_branches() {
    let cases = eos_cases();
    for op in [
        "install",
        "getStatus",
        "getLatestVersion",
        "updateInfo",
        "remove",
        "enable",
        "disable",
        "isEnabled",
    ] {
        assert!(cases.iter().any(|(_, g)| g["op"] == op), "no {op} case");
    }
    for op in ["install", "enable", "disable", "isEnabled"] {
        for platform in ["mac", "windows", "linux"] {
            assert!(
                cases
                    .iter()
                    .any(|(_, g)| g["op"] == op && g["platform"] == platform),
                "no {op} case on {platform}"
            );
        }
    }
}

#[test]
fn a_planted_mismatch_in_the_other_branches_fails_the_replay() {
    let edits: Vec<(&str, &str, Vec<&str>, Value)> = vec![
        (
            "eos--getStatus--macos-installed-elsewhere-warns",
            "the status answer",
            vec!["calls", "0", "result", "version"],
            json!("9.9.9"),
        ),
        (
            "eos--getStatus--macos-installed-elsewhere-warns",
            "the not-default-location warning",
            vec!["logs", "0", "text"],
            json!("EOS Overlay is not installed in default location"),
        ),
        (
            "eos--getLatestVersion--macos-installed-update-info-writes-the-file",
            "the status run's message prefix",
            vec!["runnerCalls", "0", "logMessagePrefix"],
            json!("Updating"),
        ),
        (
            "eos--getLatestVersion--macos-installed-file-still-missing-logs-an-error",
            "the error line",
            vec!["logs", "0", "level"],
            json!("warning"),
        ),
        (
            "eos--remove--macos-confirmed-true-runs-remove",
            "the remove argv",
            vec!["runnerCalls", "0", "commandParts", "2"],
            json!("--keep"),
        ),
        (
            "eos--remove--macos-string-true-is-refused",
            "a refusal that ran",
            vec!["runnerCalls"],
            json!([{
                "commandParts": ["eos-overlay", "remove", "-y"], "runner": {}, "env": {},
                "abortId": OVERLAY, "logMessagePrefix": null, "logWriters": [], "observes": false
            }]),
        ),
        (
            "eos--enable--linux-proton-prefix-uses-pfx",
            "the prefix folder",
            vec!["runnerCalls", "0", "commandParts", "3"],
            json!("<HOME>/prefixes/proton"),
        ),
        (
            "eos--enable--macos-installed-has-no-prefix",
            "a macOS prefix",
            vec!["runnerCalls", "0", "commandParts"],
            json!([
                "eos-overlay",
                "enable",
                "--prefix",
                "<HOME>/prefixes/oracle"
            ]),
        ),
        (
            "eos--enable--linux-not-installed-answers-install-now",
            "the install-now answer",
            vec!["calls", "0", "result", "installNow"],
            json!(false),
        ),
        (
            "eos--disable--linux-invalid-prefix-runs-nothing",
            "a run for an invalid prefix",
            vec!["runnerResults"],
            json!([{ "abort": false, "error": null }]),
        ),
        (
            "eos--isEnabled--macos-yes-aborts-the-probe",
            "the enabled answer",
            vec!["calls", "0", "result"],
            json!(false),
        ),
        (
            "eos--isEnabled--macos-no-overlay-line-is-false-and-never-aborts",
            "an abort the probe never made",
            vec!["abortCalls"],
            json!([OVERLAY]),
        ),
        (
            "eos--isEnabled--windows-registry-lines-in-one-chunk-read-a-yes-from-another-line",
            // The answer is the delta's (`with_deltas` sets it), so the planted mismatch is the probe's end: it still aborts.
            "the abort the probe makes on its line",
            vec!["abortCalls"],
            json!([]),
        ),
        (
            "eos--enable--linux-game-without-settings-throws",
            // The answer and the warning are the delta's (`with_deltas` sets them); the planted mismatch is a run the declined prefix never makes.
            "a run for a game with no wineVersion and no prefix",
            vec!["runnerResults"],
            json!([{ "abort": false, "error": null }]),
        ),
    ];
    for (id, what, path, with) in edits {
        let golden = golden_named(id);
        assert_eq!(replay_case(id, &golden), Ok(()), "{id} replays as recorded");
        let edited = planted(&golden, &path, with);
        assert!(
            replay_case(id, &edited).is_err(),
            "a planted mismatch in {what} ({id}) was not seen"
        );
    }
}

#[test]
fn deltas_names_the_differences() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&String> = deltas.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "eos-bus-events-are-observer-calls",
            "eos-install-ends-with-the-status-it-had",
            "eos-install-keeps-the-size-in-mib",
            "eos-latest-version-is-empty-when-not-installed",
            "eos-overlay-progress-has-a-fixed-title",
            "eos-prefix-from-the-settings-seam",
            "eos-thrown-is-failed",
            "legendary-eos-declined-prefix-is-reported",
            "legendary-eos-enabled-probe-reads-its-line",
            "legendary-eos-latest-version-missing-file-is-not-signed-in",
            "legendary-eos-missing-wine-version-uses-the-default",
            "legendary-eos-remove-logs-its-end"
        ]
    );
    assert!(deltas
        .as_object()
        .unwrap()
        .values()
        .all(|v| v.as_str().is_some_and(|t| t.len() > 80)));
}
