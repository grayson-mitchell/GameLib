//! T-28-04 (97.2-09, T-97.2-31, SC1 and SC2): no overlay or session-reaction log line carries the user's home, a path, an env
//! value, the raw Mac Steam console line, a marker or a URL.
//!
//! A capturing `log::Log` (every level, every thread) records while the whole 97.2 surface runs over planted secrets. The shape
//! is `drm_log_hygiene.rs`'s, widened to the overlay and the session reactions. This file drives:
//!
//! - **the TCP preparation** (`prepare_tcp`): every recorded `prepare_tcp` case of the `overlay_prepare` family, rebuilt over a
//!   fake HOME whose path holds a marker word, twice: once with the input fix variable and the probe armed
//!   (`GAMELIB_OVERLAY_INPUT_PROBE=1`) beside a planted experiment and the engine refusing the in-app push, once with the
//!   recorded variables plus a planted experiment and input-fix value; in both, every tool of the clone answers a planted
//!   `/Users/...` path, URL and text on both streams, so every step's cause (`crossover-detect`, `clone`, `resign`, `env`,
//!   `shim`, `steam-dylibs`) is held to words;
//! - **the wine log** (`prepare_overlay_wine_log`): the trace root as a symlink and as a file (the refusal lines), a bad appId
//!   and a relative app folder;
//! - **the attach watch** (`watch_overlay_attach`): a console tail whose attach line names a `/Users/...` path, and a watch that
//!   finds nothing;
//! - **the launch merge** (`ProdOverlaySeam::merge_for_launch`): a changed runner whose restore is refused, a changed runner
//!   whose restore answers and whose tokens the merge refuses, and the two arms that inject (the wine-log line);
//! - **the DRM token route** (`prepare_drm_tokens`): an un-re-signed wineloader, a missing shim, and the route that answers;
//! - **the session reactions** (`Reactions` over `ProdReactionEffects`): an overlay exit the engine refuses to push (the notice
//!   line, the refused push, the pushed line), the attach watch it starts, the DRM trace relogged from a hostile file and from a
//!   missing one, the without-Steam early exit and failure notices, and the DRM launch-failed notice with a path-bearing
//!   failure word.
//!
//! No captured line may hold the fake HOME (either spelling), its marker, a `/Users/`, `/private/`, `/var/`, `/tmp/` or `/home/`
//! path, an `http` URL, the raw console line, or a planted value (the response text, the tool output, the planted URL, path and
//! variable values). The test shows the capture is not empty and sees each module's own line, so a logger that captured nothing
//! cannot pass.
//!
//! The source half (`no_overlay_log_call_names_a_path_or_env_value`) is the backstop for what no scenario reaches: every log call
//! in `overlay/` and `session/reactions.rs` may format only an identifier that is not a path, directory, home or env value.
//!
//! The one place a hygiene finding is fixed is the line's source: a fixed word, no path, no text. This file never widens a rule
//! or names an exemption to make a line pass.
//!
//! One capture test in its own binary: the capture is process-wide.
#![cfg(unix)]

mod common;

use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use common::overlay_steps::{
    seed_clone_tree, FixedSource, Recorder, RecordingOverlayState, ScriptedOverlaySteps,
    ScriptedTools, StepScript,
};
use common::{load_family_in, Case, FakeHome, BASE_MS, GOLDEN_ROOT};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::runner_settings::{drm_runner_entry, DrmBridgeRunner};
use gamelib_steambridge::head::ports::{
    DrmOverlayRequest, NoticePorts, OverlayLaunch, OverlayMergeRequest, OverlaySeam,
    SettingsSource, TcpOverlay,
};
use gamelib_steambridge::head::settings::{RunnerKind, RunnerRegistry};
use gamelib_steambridge::head::wine_log::trace_roots;
use gamelib_steambridge::overlay::attach_watch::{
    mac_steam_console_log_path, watch_overlay_attach, AttachOutcome, AttachWatchPorts,
    AttachWatchRequest,
};
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::prepare::{
    prepare_drm_tokens, prepare_tcp, OverlayContext, OverlayEnv, OverlayPrepareCtx,
    RegisteredSelection, TcpPrepareInput,
};
use gamelib_steambridge::overlay::seam::{ProdOverlaySeam, ProdOverlaySeamParts};
use gamelib_steambridge::overlay::steps::{OverlayStatePort, PushRefused};
use gamelib_steambridge::overlay::wine_log::prepare_overlay_wine_log;
use gamelib_steambridge::session::reactions::{ProdReactionEffects, ReactionPlan, Reactions};
use gamelib_steambridge::session::registry::RunEvidence;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use serde_json::{json, Map, Value};

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Captures every record at every level, from any thread.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        RECORDS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(record.args().to_string());
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn records() -> Vec<String> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Waits until a captured line holds `needle`: a task the scenario started runs on the runtime's own threads.
fn wait_for_line(needle: &str) {
    let began = Instant::now();
    while !records().iter().any(|l| l.contains(needle)) {
        assert!(
            began.elapsed() < Duration::from_secs(15),
            "no line holding `{needle}` was logged"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Every fake HOME a scenario made, in both spellings: no captured line may hold any of them.
static HOMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A fresh fake HOME whose path holds the marker word, recorded in [`HOMES`].
fn new_home() -> FakeHome {
    let home = FakeHome::with_prefix(&format!("{HOME_MARKER}-"));
    let canonical = fs::canonicalize(home.path())
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    let mut homes = HOMES.lock().unwrap_or_else(|e| e.into_inner());
    for spelling in [Some(home.text()), canonical].into_iter().flatten() {
        if !homes.contains(&spelling) {
            homes.push(spelling);
        }
    }
    home
}

// Planted values, each distinctive enough not to occur by chance. Compared case-insensitively.
const HOME_MARKER: &str = "SECRETHOME7f3a";
const BODY: &str = "SECRETBODY7f3a";
const STDERR: &str = "SECRETSTDERR7f3a";
const PLANT_URL: &str = "https://secret.example/7f3a/leak";
const PLANT_PATH: &str = "/Users/secretperson7f3a/Library/Secret";
const PLANT_ENV: &str = "SECRETENV7f3a";
const PLANT_EXPERIMENT: &str = "/Users/secretperson7f3a/experiment";
const APP: &str = "206060";

// ---------------------------------------------------------------------------------------------
// The ports the scenarios run over
// ---------------------------------------------------------------------------------------------

/// A [`NoticePorts`] that logs what the production one logs (`info` and `warn` lines, the toast's title) and answers the rest
/// as a fresh profile would.
#[derive(Default)]
struct LogNotices;

impl NoticePorts for LogNotices {
    fn copy(&self, _key: &str, default: &str, params: &Map<String, Value>) -> String {
        let mut out = default.to_string();
        for (name, value) in params {
            out = out.replace(
                &format!("{{{{{name}}}}}"),
                value.as_str().unwrap_or_default(),
            );
        }
        out
    }
    fn info(&self, line: &str) {
        log::info!("{line}");
    }
    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }
    fn notify(&self, title: &str, _body: &str) {
        log::info!("notify(): \"{title}\" handed to the toast");
    }
    fn raise_main_window(&self) {}
    fn new_ack_id(&self) -> String {
        "ack-1".to_string()
    }
    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        true
    }
    fn claim_drm_notice(&self, _key: &str) -> bool {
        true
    }
    fn send_frame(&self, _channel: &str, _payload: Value) {}
    fn send_status(&self, _payload: Value) {}
    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("none".to_string())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

/// The engine's two overlay pushes, answering or refusing.
struct HostileState {
    refuse: bool,
}

impl HostileState {
    fn answer(&self) -> BoxFuture<Result<bool, PushRefused>> {
        let refuse = self.refuse;
        Box::pin(async move {
            if refuse {
                Err(PushRefused)
            } else {
                Ok(true)
            }
        })
    }
}

impl OverlayStatePort for HostileState {
    fn publish_overlay_notice(
        &self,
        _app_id: String,
        _step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        self.answer()
    }

    fn publish_overlay_exit_notice(&self, _app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        self.answer()
    }
}

struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// Mac Steam's console log tail: one line the watch reads whatever the path it is asked for.
struct ConsoleTail {
    text: String,
}

impl AttachWatchPorts for ConsoleTail {
    fn read_tail(&self, _path: &Path, _max: u64) -> String {
        self.text.clone()
    }

    fn zone(&self) -> &dyn LocalZone {
        &Utc
    }
}

/// The attach line of Mac Steam's console log, naming a `/Users/...` path and two pids.
fn hostile_console_line() -> String {
    format!(
        "[2026-12-14 10:00:00] GameOverlay: started '{PLANT_PATH}/gameoverlayui' (pid 4242) for game process 99"
    )
}

// ---------------------------------------------------------------------------------------------
// The check
// ---------------------------------------------------------------------------------------------

/// Every reason `line` may not be in a log line, empty when none.
fn violations(line: &str, homes: &[String]) -> Vec<String> {
    let lower = line.to_lowercase();
    let mut bad = Vec::new();
    for home in homes {
        if lower.contains(&home.to_lowercase()) {
            bad.push("the fake HOME".to_string());
        }
    }
    for (word, why) in [
        (HOME_MARKER, "the HOME marker"),
        (BODY, "planted response text"),
        (STDERR, "planted tool output"),
        ("secret.example", "a planted host"),
        ("secretperson7f3a", "a planted path"),
        (PLANT_ENV, "a planted variable value"),
        ("gameoverlay: started", "the raw console line"),
        ("/users/", "a /Users/ path"),
        ("/private/", "a /private/ path"),
        ("/var/", "a /var/ path"),
        ("/tmp/", "a /tmp/ path"),
        ("/home/", "a /home/ path"),
        ("http://", "an http URL"),
        ("https://", "an https URL"),
    ] {
        if lower.contains(&word.to_lowercase()) {
            bad.push(why.to_string());
        }
    }
    bad
}

// ---------------------------------------------------------------------------------------------
// The scenarios
// ---------------------------------------------------------------------------------------------

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("member `{key}` is not text"))
}

/// Every recorded case of `family`.
fn family(name: &str) -> Vec<Case> {
    load_family_in(&golden_root(), name).expect("the family").0
}

/// The recorded case `id` of `family`.
fn recorded_case(name: &str, id: &str) -> Case {
    family(name)
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("the recorded case {id} is not in {name}"))
}

/// A fresh fake HOME whose path holds the marker word, holding the case's seed tree.
fn marker_home(case: &Case) -> FakeHome {
    let home = new_home();
    home.write_files(&case.seed_files());
    seed_clone_tree(case, &home);
    home
}

/// The machine and the install a case ran as, from its input, over `home`.
fn context_of(home: &FakeHome, input: &Value) -> OverlayContext {
    let env = &input["env"];
    let opt = |v: &Value| v.as_str().map(str::to_string);
    OverlayContext {
        platform: input["platform"].as_str().unwrap_or("darwin").to_string(),
        app_folder: home.path().join("Library/Application Support/GameLib"),
        user_home: home.path().to_path_buf(),
        shim: home.path().join(text(&input["paths"], "shim")),
        input_dylib: home.path().join(text(&input["paths"], "input")),
        probe_dylib: home.path().join(text(&input["paths"], "probe")),
        env: OverlayEnv {
            input_fix: opt(&env["inputFix"]),
            input_probe: opt(&env["probe"]),
            release_experiment: opt(&env["experiment"]),
        },
    }
}

fn runner_of(v: &Value) -> DrmBridgeRunner {
    let t = |key: &str| text(v, key).to_string();
    DrmBridgeRunner {
        crossover_build: t("crossoverBuild"),
        runner_dir: t("runnerDir"),
        cx_root: t("cxRoot"),
        wrapper_bin: t("wrapperBin"),
        wineloader_bin: t("wineloaderBin"),
        wineserver_bin: t("wineserverBin"),
        windows_dll_dir: t("windowsDllDir"),
        unix_dll_dir: t("unixDllDir"),
    }
}

/// Rewrites a recorded `prepare_tcp` case into a hostile one: every tool of the clone answers planted text on both streams (the
/// text is appended, so a parse of a real answer still finds it), the experiment and the input fix variable are planted, the
/// probe is armed when `arm_probe`, and the engine's push answers `push` when one is given.
fn hostile_prepare_case(mut case: Case, arm_probe: bool, push: Option<Value>) -> Case {
    let step = &mut case.value["steps"][0];
    let env = &mut step["input"]["env"];
    if !env.is_object() {
        *env = json!({});
    }
    env["inputFix"] = json!(PLANT_ENV);
    env["experiment"] = json!(PLANT_EXPERIMENT);
    if arm_probe {
        env["probe"] = json!("1");
    }
    let hostile = format!("{STDERR} {PLANT_URL} {PLANT_PATH}");
    for call in step["result"]["calls"]
        .as_array_mut()
        .expect("recorded calls")
    {
        match call["kind"].as_str() {
            Some("tool") => {
                let reply = &mut call["reply"];
                let failed = reply["code"].as_i64() != Some(0);
                let stderr = reply["stderr"].as_str().unwrap_or_default();
                reply["stderr"] = Value::String(format!("{stderr}\n{hostile}"));
                if failed {
                    let stdout = reply["stdout"].as_str().unwrap_or_default();
                    reply["stdout"] = Value::String(format!("{stdout}\n{BODY} {PLANT_PATH}"));
                }
            }
            Some("publish-notice") => {
                if let Some(push) = &push {
                    call["reply"] = push.clone();
                }
            }
            _ => {}
        }
    }
    case
}

/// What a recorded `prepare_tcp` case needs to run: the preparation's context and the head's request.
struct World {
    ctx: OverlayPrepareCtx,
    request: TcpPrepareInput,
    input: Value,
}

/// Rebuilds the recorded case's world in `home`, with the logging notice port.
fn world_of(case: &Case, home: &FakeHome) -> World {
    let steps = case.steps();
    let step = &steps[0];
    let input = home.expand(step.input());
    let calls: Vec<Value> = step.result()["calls"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let app_id = text(&input, "appId").to_string();
    let recorder = Recorder::new();
    let crossover = json!({
        "bin": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine").to_string_lossy(),
        "name": "CrossOver",
        "type": "crossover",
        "wineserver": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver").to_string_lossy(),
    });
    let mut global = input["settings"].clone();
    if input["refuseRegistration"].as_bool() == Some(true) {
        global["enviromentOptions"] = json!("refused");
    }
    let source: Arc<dyn SettingsSource> = Arc::new(FixedSource {
        global,
        crossover: Some(crossover),
    });
    let settings: GameSettingsView =
        serde_json::from_value(input["settings"].clone()).expect("the recorded settings read");
    let previous_runner = input
        .get("previousRunner")
        .filter(|v| !v.is_null())
        .map(|p| {
            let kind = match text(p, "kind") {
                "overlay" => RunnerKind::Overlay,
                _ => RunnerKind::Drm,
            };
            drm_runner_entry(&*source, &app_id, &runner_of(&p["runner"]), kind)
                .expect("the previous runner registers")
        });
    let facts: Option<BottleFacts> = input
        .get("facts")
        .filter(|v| !v.is_null())
        .map(|f| serde_json::from_value(f.clone()).expect("the recorded facts read"));
    let selection = input
        .get("selection")
        .filter(|v| !v.is_null())
        .map(|s| RegisteredSelection {
            non_crossover: s["nonCrossover"].as_bool() == Some(true),
            reason: s["reason"].as_str().unwrap_or_default().to_string(),
        });
    let suffixes: Mutex<VecDeque<String>> = Mutex::new(
        input["suffixes"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    );
    let ctx = OverlayPrepareCtx {
        context: context_of(home, &input),
        steps: ScriptedOverlaySteps::new(recorder.clone(), StepScript::of(&input, &calls, home)),
        notices: Arc::new(LogNotices),
        state: RecordingOverlayState::new(recorder.clone(), &calls),
        runners: Arc::new(RunnerRegistry::new()),
        settings: source,
        tools: ScriptedTools::new(recorder, &calls, home),
        flights: Arc::new(RunnerFlights::new()),
        shutdown: Shutdown::new(),
        clock: Arc::new(|| BASE_MS),
        partial_suffix: Some(Arc::new(move || {
            suffixes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .unwrap_or_else(|| "ZzZzZz".to_string())
        })),
    };
    let request = TcpPrepareInput {
        app_id,
        settings,
        previous_runner,
        selection,
        overlay_off: input["overlayOff"].as_bool() == Some(true),
        facts,
    };
    World {
        ctx,
        request,
        input,
    }
}

/// One `prepare_tcp` over the recorded case's world, rebuilt in a marker home.
fn run_prepare(rt: &tokio::runtime::Runtime, case: &Case) -> TcpOverlay {
    let home = marker_home(case);
    let world = world_of(case, &home);
    rt.block_on(prepare_tcp(&world.ctx, world.request))
}

/// The TCP preparation over hostile steps: every recorded `prepare_tcp` case, twice (see the module documentation), and the
/// clone's own failure held to no overlay.
fn drive_hostile_prepare(rt: &tokio::runtime::Runtime) -> usize {
    let id = "overlay_prepare--step-clone-both-copies-fail";
    let failed = run_prepare(
        rt,
        &hostile_prepare_case(
            recorded_case("overlay_prepare", id),
            true,
            Some(json!(true)),
        ),
    );
    assert!(
        failed.overlay.is_none(),
        "a clone whose every copy failed leaves the launch without the overlay"
    );
    let mut ran = 0;
    for case in family("overlay_prepare") {
        let steps = case.steps();
        if steps.len() != 1 || steps[0].op() != "prepare_tcp" {
            continue;
        }
        // The engine refuses the push, the probe is armed.
        run_prepare(
            rt,
            &hostile_prepare_case(
                case.clone(),
                true,
                Some(json!({ "reject": "planted refusal" })),
            ),
        );
        // The recorded variables (and their input fix lines), with planted values beside them.
        run_prepare(rt, &hostile_prepare_case(case, false, None));
        ran += 1;
    }
    ran
}

/// The overlay's wine log: a trace root that is a link, one that is a file, a bad appId and a relative app folder.
fn drive_wine_log() {
    let home = new_home();
    let app = |name: &str| home.path().join(name);
    // A link where the trace root belongs.
    let linked = app("linked");
    let [_, root] = trace_roots(&linked);
    fs::create_dir_all(root.parent().expect("a parent")).expect("the root's parent");
    fs::create_dir_all(app("elsewhere")).expect("a directory to link to");
    symlink(app("elsewhere"), &root).expect("a link at the trace root");
    assert!(prepare_overlay_wine_log(&linked, APP, BASE_MS).is_none());
    // A file there.
    let filed = app("filed");
    let [_, root] = trace_roots(&filed);
    fs::create_dir_all(root.parent().expect("a parent")).expect("the root's parent");
    fs::write(&root, "a file, not a directory").expect("a file at the trace root");
    assert!(prepare_overlay_wine_log(&filed, APP, BASE_MS).is_none());
    // An appId that could leave the trace root, an app folder that is not absolute.
    assert!(prepare_overlay_wine_log(&app("fine"), "../../x", BASE_MS).is_none());
    assert!(prepare_overlay_wine_log(Path::new("relative/app"), APP, BASE_MS).is_none());
    // The path that is made is answered, and nothing is said.
    assert!(prepare_overlay_wine_log(&app("fine"), APP, BASE_MS).is_some());
}

/// The attach watch over a console tail that names a path, and over one that holds nothing.
fn drive_attach_watch(rt: &tokio::runtime::Runtime) {
    let home = new_home();
    let request = |timeout_ms: u64| AttachWatchRequest {
        app_id: APP.to_string(),
        console_log: mac_steam_console_log_path(home.path()),
        launch_started_ms: 0,
        game_pid: None,
        timeout_ms: Some(timeout_ms),
    };
    let attached = rt.block_on(watch_overlay_attach(
        request(5_000),
        Arc::new(ConsoleTail {
            text: hostile_console_line(),
        }),
        Shutdown::new(),
    ));
    assert!(
        matches!(attached, AttachOutcome::Attached { .. }),
        "{attached:?}"
    );
    rt.block_on(watch_overlay_attach(
        request(1_000),
        Arc::new(ConsoleTail {
            text: format!("{PLANT_PATH} {BODY}"),
        }),
        Shutdown::new(),
    ));
}

/// The `tcp-clone-cached` case's world: CrossOver, Mac Steam's dylibs and the built dylibs, all in a marker home.
fn cached_world() -> (FakeHome, World) {
    let case = recorded_case("overlay_prepare", "overlay_prepare--tcp-clone-cached");
    let home = marker_home(&case);
    let world = world_of(&case, &home);
    (home, world)
}

fn overlay_seam(ctx: &OverlayPrepareCtx) -> ProdOverlaySeam {
    ProdOverlaySeam::new(ProdOverlaySeamParts {
        context: ctx.context.clone(),
        steps: ctx.steps.clone(),
        state: ctx.state.clone(),
        notices: ctx.notices.clone(),
        settings: ctx.settings.clone(),
        runners: ctx.runners.clone(),
        tools: ctx.tools.clone(),
        flights: ctx.flights.clone(),
        shutdown: ctx.shutdown.clone(),
        clock_ms: ctx.clock.clone(),
        partial_suffix: None,
    })
}

/// The steps' script for a merge: the overlay on, and these answers to the bridge settings read.
fn merge_script(settings: Vec<Value>) -> StepScript {
    StepScript {
        stored_override: Some(json!("on")),
        known_fix_off: false,
        policy_throws: false,
        cx_bin_dir: None,
        settings,
        killed: Vec::new(),
    }
}

/// The launch merge: a changed runner whose restore is refused, one whose restore answers and whose tokens the merge refuses
/// (with the engine refusing the push too), and the two arms that inject.
fn drive_merge(rt: &tokio::runtime::Runtime) {
    let (home, mut world) = cached_world();
    let settings: GameSettingsView = serde_json::from_value(world.input["settings"].clone())
        .expect("the recorded settings read");
    let own_bin = settings.wine_version.bin.clone();
    let request = |tokens: Vec<String>, runner_bin: &str| OverlayMergeRequest {
        app_id: APP.to_string(),
        settings: settings.clone(),
        overlay: Some(OverlayLaunch::CxEnv {
            tokens,
            runner_bin: runner_bin.to_string(),
        }),
    };
    let dylib = format!(
        "DYLD_INSERT_LIBRARIES='{}'",
        home.path().join("x.dylib").display()
    );
    let recorder = Recorder::new();

    // The restore of the clone runner is refused (the settings read throws).
    world.ctx.steps = ScriptedOverlaySteps::new(
        recorder.clone(),
        merge_script(vec![json!({ "threw": true })]),
    );
    let merged = rt.block_on(overlay_seam(&world.ctx).merge_for_launch(request(
        vec![dylib.clone()],
        &format!("{PLANT_PATH}/CrossOver/bin/wine"),
    )));
    assert!(!merged.injected);

    // The restore answers, and a token that closes its quoted value early is refused (with the push refused too).
    world.ctx.steps = ScriptedOverlaySteps::new(
        recorder.clone(),
        merge_script(vec![json!({ "result": world.input["settings"] })]),
    );
    world.ctx.state = Arc::new(HostileState { refuse: true });
    let merged = rt.block_on(overlay_seam(&world.ctx).merge_for_launch(request(
        vec![format!("X='{PLANT_PATH}/a'b' {BODY}")],
        &format!("{PLANT_PATH}/CrossOver/bin/wine"),
    )));
    assert!(!merged.injected);

    // The two arms that inject: the clone runner's tokens, and the fallback engine's variables.
    let merged =
        rt.block_on(overlay_seam(&world.ctx).merge_for_launch(request(vec![dylib], &own_bin)));
    assert!(merged.injected);
    let merged = rt.block_on(
        overlay_seam(&world.ctx).merge_for_launch(OverlayMergeRequest {
            app_id: APP.to_string(),
            settings: settings.clone(),
            overlay: Some(OverlayLaunch::Env {
                vars: vec![EnvEntry {
                    key: "DYLD_INSERT_LIBRARIES".to_string(),
                    value: home.path().join("y.dylib").to_string_lossy().into_owned(),
                }],
            }),
        }),
    );
    assert!(merged.injected);
}

/// The DRM token route: an un-re-signed wineloader, a missing shim, and the route that answers (probe armed).
fn drive_drm_tokens(rt: &tokio::runtime::Runtime) {
    let (home, mut world) = cached_world();
    world.ctx.steps = ScriptedOverlaySteps::new(Recorder::new(), merge_script(Vec::new()));
    world.ctx.state = Arc::new(HostileState { refuse: false });
    let request = |ctx: &OverlayPrepareCtx, resigned: bool| DrmOverlayRequest {
        app_id: APP.to_string(),
        wineloader_resigned: resigned,
        mac_steam_client_dir: ctx.context.steam_bin_dir().into(),
    };
    // An un-re-signed wineloader.
    let asked = request(&world.ctx, false);
    assert!(rt
        .block_on(prepare_drm_tokens(&world.ctx, &asked))
        .is_empty());
    // A shim that is not there.
    let built = world.ctx.context.shim.clone();
    world.ctx.context.shim = home.path().join("no-such-shim.dylib");
    let asked = request(&world.ctx, true);
    assert!(rt
        .block_on(prepare_drm_tokens(&world.ctx, &asked))
        .is_empty());
    // The route that answers, with the probe armed beside a planted experiment.
    world.ctx.context.shim = built;
    world.ctx.context.env = OverlayEnv {
        input_fix: Some(PLANT_ENV.to_string()),
        input_probe: Some("1".to_string()),
        release_experiment: Some(PLANT_EXPERIMENT.to_string()),
    };
    let asked = request(&world.ctx, true);
    assert!(
        !rt.block_on(prepare_drm_tokens(&world.ctx, &asked))
            .is_empty(),
        "the route answers its tokens"
    );
}

/// The session reactions over the production effects: an overlay exit the engine refuses to push, the attach watch it starts,
/// the DRM trace relogged from a hostile file and from a missing one, the without-Steam notices, and the DRM launch-failed
/// notice with a path-bearing failure word.
fn drive_reactions(rt: &tokio::runtime::Runtime) {
    let home = new_home();
    let shutdown = Shutdown::new();
    let effects: Arc<ProdReactionEffects> = Arc::new(ProdReactionEffects {
        notices: Arc::new(LogNotices),
        state: Arc::new(HostileState { refuse: true }),
        watch: Arc::new(ConsoleTail {
            text: hostile_console_line(),
        }),
        user_home: home.path().to_path_buf(),
        shutdown: shutdown.clone(),
        handle: rt.handle().clone(),
    });
    let trace = home.path().join("trace").join("206060-1.log");
    fs::create_dir_all(trace.parent().expect("a parent")).expect("the trace directory");
    fs::write(
        &trace,
        format!(
            "[drm-trace] appId={APP} pid=4242 role=game event=create-interface iface=SteamClient021\n\
             {PLANT_PATH} {BODY} {PLANT_URL}\n\
             [bridge-drm] appId={APP} mode=steamclient-layer crossover=1 client=1 trace={PLANT_PATH}\n"
        ),
    )
    .expect("a hostile trace file");
    let plan = |drm_trace: Option<PathBuf>, overlay: bool, without_steam: bool| ReactionPlan {
        drm_trace,
        overlay,
        without_steam,
        launch_started_ms: 0,
    };
    let reactions = |plan: ReactionPlan| {
        Reactions::new(
            APP,
            plan,
            effects.clone(),
            shutdown.clone(),
            rt.handle().clone(),
        )
    };

    // A DRM launch with the overlay on: the watch starts, the game is seen and gone within the window, and the wrapper's
    // non-zero settle makes the exit abnormal (the notice line, the refused push, the pushed line, the toast).
    let overlay_exit = reactions(plan(Some(trace.clone()), true, false));
    rt.block_on(async {
        overlay_exit.on_spawned(0, false);
        overlay_exit.on_first_match(1_000);
        overlay_exit
            .on_stopped(5_000, true, None, RunEvidence::default())
            .await;
        overlay_exit.on_launcher_settled(Some(1)).await;
    });
    wait_for_line("overlay attach: attached");
    wait_for_line("relogged events=");

    // A trace that is not there.
    let missing = home.path().join("trace").join("no-such-trace.log");
    rt.block_on(reactions(plan(Some(missing), false, false)).on_stopped(
        100,
        true,
        None,
        RunEvidence::default(),
    ));
    wait_for_line("not relogged (missing");

    // The without-Steam arm: the early exit, then a failure.
    let direct = reactions(plan(None, false, true));
    rt.block_on(async {
        direct
            .on_stopped(100, true, Some(1_500), RunEvidence::default())
            .await;
        direct.on_launch_failed("wine-launch-failed").await;
    });

    // The DRM launch-failed notice, with a failure word that is a path and a URL.
    let failing = reactions(plan(Some(trace), false, false));
    rt.block_on(failing.on_launch_failed(&format!("{PLANT_PATH} {PLANT_URL}")));
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

#[test]
fn no_overlay_log_line_carries_a_path_a_url_or_a_value() {
    install_logger();
    let rt = runtime();

    let mark = |name: &str, before: usize| -> usize {
        let after = records().len();
        assert!(after > before, "the {name} scenario logged nothing");
        after
    };

    let mut at = 0;
    let prepared = drive_hostile_prepare(&rt);
    assert!(prepared >= 55, "{prepared} recorded preparations ran");
    at = mark("hostile preparation", at);
    drive_wine_log();
    at = mark("wine log", at);
    drive_attach_watch(&rt);
    at = mark("attach watch", at);
    drive_merge(&rt);
    at = mark("launch merge", at);
    drive_drm_tokens(&rt);
    at = mark("DRM token route", at);
    drive_reactions(&rt);
    let _ = mark("session reactions", at);

    let lines = records();
    let seen = |needle: &str| lines.iter().any(|l| l.contains(needle));
    // Each module's own line was captured, so a logger that saw nothing of a module cannot pass.
    for needle in [
        // the preparation and its input fix, probe and notices
        "overlay=on source=",
        "overlay input probe=on",
        "overlay input fix=",
        "[bridge-notice] appId=206060 reason=overlay-clone",
        "[bridge-notice] appId=206060 reason=overlay-crossover-detect",
        "overlay notice surface=in-app pushed=",
        "overlay notice could not be pushed",
        // the wine log
        "overlay wine log unavailable (root-not-directory)",
        "overlay wine log unavailable (root-unavailable)",
        "overlay wine log unavailable (invalid-app-id)",
        "overlay wine log unavailable (root-not-absolute)",
        // the attach watch
        "overlay attach: attached gameoverlayui pid=4242 game pid=99",
        "overlay attach: not attached within",
        // the merge
        "a launch step changed the wine runner",
        "the overlay clone runner could not be restored",
        "reason=overlay-env",
        "wine log ready",
        // the DRM token route
        "reason=overlay-resign",
        "reason=overlay-shim",
        // the reactions
        "reason=overlay-exit-abnormal",
        "overlay exit notice could not be pushed",
        "overlay exit notice surface=in-app pushed=false",
        "bridge drm [206060]: [drm-trace]",
        "DRM trace for appId 206060 relogged events=1 rejected=2",
        "DRM trace for appId 206060 not relogged (missing",
        "reason=drm-bottle-stage",
    ] {
        assert!(seen(needle), "no captured line holds `{needle}`");
    }

    // Every scenario's home, in both spellings, and the marker word every one of them holds.
    let homes = HOMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert!(!homes.is_empty(), "no scenario made a home");
    let mut found = Vec::new();
    for line in &lines {
        let bad = violations(line, &homes);
        if !bad.is_empty() {
            found.push(format!("{} <- {line}", bad.join(", ")));
        }
    }
    found.sort();
    found.dedup();
    assert!(
        found.is_empty(),
        "{} overlay log line(s) leak:\n  {}",
        found.len(),
        found.join("\n  ")
    );
}

#[test]
fn the_check_goes_red_for_a_leak() {
    let homes = vec!["/var/folders/xx/SECRETHOME7f3a-abc".to_string()];
    for leak in [
        "SteamGame: appId 1 overlay wine log unavailable (/var/folders/xx/SECRETHOME7f3a-abc/x)",
        "[bridge-notice] appId=1 reason=overlay-clone cause=/Users/a/b",
        "SteamGame: appId 1 overlay attach: attached /Users/a/gameoverlayui",
        "SteamGame: appId 1 overlay input probe=on experiment=/Users/secretperson7f3a/experiment",
        "env CX_ENV=SECRETENV7f3a",
        "drm: https://secret.example/x",
        "[2026-12-14 10:00:00] GameOverlay: started 'x/gameoverlayui' (pid 1) for game process 2",
    ] {
        assert!(!violations(leak, &homes).is_empty(), "{leak}");
    }
    assert!(violations(
        "SteamGame: appId 206060 overlay attach: attached gameoverlayui pid=4 game pid=5 after 12ms",
        &homes
    )
    .is_empty());
}

/// The words a log call's own arguments may not name: they are paths, directories, URLs, the home, an env value, or one of the
/// overlay's path-valued members.
const BANNED_ARGUMENT_WORDS: [&str; 21] = [
    "stderr",
    "path",
    "dir",
    "url",
    "home",
    "folder",
    "root",
    "exe",
    "file",
    "uri",
    "host",
    "trace_file",
    "dest",
    "cwd",
    "env",
    // The overlay's own path-valued names (97.2-09).
    "shim",
    "steam_bin_dir",
    "console_log",
    "trace_root",
    "dylib",
    "probe",
];

/// Every call of `source` that opens with `needle`, as the text inside its parentheses (strings and nesting respected).
fn calls_after(source: &str, needle: &str) -> Vec<String> {
    let mut calls = Vec::new();
    let mut from = 0;
    while let Some(found) = source[from..].find(needle) {
        let start = from + found + needle.len();
        let mut depth = 1;
        let mut in_string = false;
        let mut escaped = false;
        let mut end = start;
        for (offset, ch) in source[start..].char_indices() {
            end = start + offset;
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        calls.push(source[start..end].to_string());
        from = end;
    }
    calls
}

/// Every log call of `source`: a `log::<level>!(..)` macro, or a `NoticePorts` `info` or `warn` call.
fn log_calls(source: &str) -> Vec<String> {
    let mut calls = Vec::new();
    for level in ["info", "warn", "error", "debug", "trace"] {
        calls.extend(calls_after(source, &format!("log::{level}!(")));
    }
    for method in ["info", "warn"] {
        calls.extend(calls_after(source, &format!("notices.{method}(")));
    }
    calls
}

/// The identifiers a log call's arguments (everything outside its string literals) and its inline `{name}` captures use.
fn call_identifiers(call: &str) -> Vec<String> {
    let mut outside = String::new();
    let mut inline = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut capture = String::new();
    let mut in_capture = false;
    for ch in call.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            } else if ch == '{' {
                in_capture = true;
                capture.clear();
            } else if ch == '}' && in_capture {
                in_capture = false;
                inline.push_str(capture.split(':').next().unwrap_or_default());
                inline.push(' ');
            } else if in_capture {
                capture.push(ch);
            }
        } else if ch == '"' {
            in_string = true;
        } else {
            outside.push(ch);
        }
    }
    outside
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .chain(inline.split_whitespace())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The banned identifiers a log call names, after the one member that is not a path: `probe.experiment` is one of three
/// validated words (`is_valid_release_experiment`), where the whole `probe` (or its `dylib_path` or `log_path`) is not.
fn named_banned_words(call: &str) -> Vec<String> {
    let call = call.replace("probe.experiment", "");
    call_identifiers(&call)
        .into_iter()
        .filter(|word| {
            let lower = word.to_lowercase();
            BANNED_ARGUMENT_WORDS
                .iter()
                .any(|banned| lower == *banned || lower.ends_with(&format!("_{banned}")))
        })
        .collect()
}

#[test]
fn no_overlay_log_call_names_a_path_or_env_value() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<PathBuf> = fs::read_dir(root.join("overlay"))
        .expect("the overlay source directory")
        .map(|entry| entry.expect("a source file").path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.push(root.join("session").join("reactions.rs"));
    let mut checked = 0;
    let mut flagged = Vec::new();
    for path in &files {
        let text = fs::read_to_string(path).expect("a source file");
        // The code, not its unit tests: a `#[cfg(test)]` module may name anything.
        let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
        for call in log_calls(code) {
            checked += 1;
            for word in named_banned_words(&call) {
                flagged.push(format!(
                    "{}: log call names `{word}`: {}",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                    call.split_whitespace().collect::<Vec<_>>().join(" ")
                ));
            }
        }
    }
    assert!(
        files.iter().any(|f| f.ends_with("session/reactions.rs")),
        "the reactions are scanned"
    );
    assert!(
        checked >= 25,
        "{checked} log calls were read: the extractor found too few"
    );
    assert!(
        flagged.is_empty(),
        "{} log call(s) format a path-like value:\n  {}",
        flagged.len(),
        flagged.join("\n  ")
    );

    // The extractor sees what it should: a planted call is flagged, a fixed-word call is not.
    let planted = [
        "x(); log::warn!(\"stage: {}\", trace_root);",
        "log::info!(\"x {path}\");",
        "notices.warn(&format!(\"{}\", probe.log_path));",
        "notices.info(&format!(\"probe {probe:?}\"));",
        "notices.info(&format!(\"{}\", ctx.context.shim.display()));",
        "log::warn!(\"{}\", console_log);",
        "notices.warn(&format!(\"{}\", steam_bin_dir));",
        "notices.info(&format!(\"{}\", probe_dylib));",
    ];
    for source in planted {
        let calls = log_calls(source);
        assert_eq!(calls.len(), 1, "{source}");
        assert!(!named_banned_words(&calls[0]).is_empty(), "{source}");
    }
    let fixed = [
        "log::info!(\"appId {} step {}\", app_id, step.as_str());",
        "notices.info(&format!(\"experiment={}\", probe.experiment.as_deref().unwrap_or(\"off\")));",
    ];
    for source in fixed {
        let calls = log_calls(source);
        assert_eq!(calls.len(), 1, "{source}");
        assert!(named_banned_words(&calls[0]).is_empty(), "{source}");
    }
}
