//! T-28-04 (97.1-11, T-97.1-42, SC2): no DRM log line carries the user's home, a path, an env value, a Valve or GitHub URL or
//! response text, except the one named exception: the `[bridge-drm]` launch anchor's `trace=` field (its byte contract, which the
//! census reads back).
//!
//! A capturing `log::Log` (every level, every thread) records while every DRM module runs over planted secrets:
//!
//! - **the setup and the prefetch**: every recorded `drm_setup` case (every failure arm of the setup, the success and every
//!   prefetch arm) through `run_setup` and `ensure_downloads` over the recorded scripted sub-steps, with a notice port that logs
//!   what the production one logs;
//! - **the stage**: every recorded `drm_stage` case through the real bottle stage, held to the stage golden's named deltas
//!   (`STAGE_CASE_DELTAS`: wine's stderr is no part of a cause, WR-04); then the failing `reg add` case once more with a
//!   hostile stderr (a `/Users` path, the tool-output marker, the HOME marker), through the stage and then through
//!   `notify_drm_mode_failed` as `setup::fail` sends it, so neither the warn line nor the `[bridge-notice]` cause token can
//!   carry it;
//! - **the Valve client**: every refusal of its network (each transport code, a manifest body that is not a manifest and carries a
//!   planted path and URL) and an invalid app folder, over a fake HOME whose path holds a marker word;
//! - **the component**: a failed fetch, an archive that is not the pinned one (planted text), an unknown and an invalid build;
//! - **the clone build**: a runner directory that fails verification, then a clone whose every tool answers with a planted path,
//!   URL and text;
//! - **the launch preparation**: the missing `steamclient.dylib` stop and the trace-file stop, each with its notice line, and the
//!   `[bridge-drm]` anchor itself.
//!
//! No captured line may hold the fake HOME (either spelling), its marker, a `/Users/`, `/private/`, `/var/`, `/tmp/` or `/home/`
//! path, an `http` URL, a Valve, Steam CDN or GitHub host, a planted value (the response body, the tool output, the planted URL
//! and path, the `GAMELIB_DRM_WINEDEBUG` value) or a recorded path. The anchor line is matched by its own shape and only its
//! `trace=` tail may hold the home; the line before `trace=` is held to the same rules as every other. The test shows the capture
//! is not empty and sees each module's own line, so a logger that captured nothing cannot pass.
//!
//! The source half (`no_drm_log_call_names_a_path_or_url_value`) is the backstop for what no scenario reaches: every log call in
//! `drm/` and `clone/` may format only an identifier that is not a path, directory, URL or home value.
//!
//! One capture test in its own binary: the capture is process-wide.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

use common::drm_setup::{args_of, downloads_input_of, ScriptedSteps};
use common::drm_stage::STAGE_CASE_DELTAS;
use common::{load_family_in, GOLDEN_ROOT};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::clone::build::{ensure_runner, runner_input, CloneOutcome};
use gamelib_steambridge::clone::detect::CrossoverAllowed;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::clone::{CloneCtx, Policy};
use gamelib_steambridge::drm::component::{
    ensure_component, ComponentCtx, ComponentFetch, ComponentFlights,
};
use gamelib_steambridge::drm::env::{build_drm_launch_environment, DrmEnvInput};
use gamelib_steambridge::drm::launch::{prepare_drm_launch, report_stop, DrmLaunchPorts};
use gamelib_steambridge::drm::mode::{format_bridge_drm_anchor, BridgeDrmAnchorFields, DrmStep};
use gamelib_steambridge::drm::paths::build_drm_paths;
use gamelib_steambridge::drm::setup::{
    ensure_downloads, run_setup, DrmSetupCtx, DrmSetupResult, SetupFlights,
};
use gamelib_steambridge::drm::valve_client::{
    ensure_valve_client, Downloaded, NetCode, ValveClientFlights, ValveNet,
};
use gamelib_steambridge::head::notices::notify_drm_mode_failed;
use gamelib_steambridge::head::ports::{DrmSetupArgs as HeadArgs, NoticePorts};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::helper::cloud_sync::CloudVerdict;
use serde_json::{Map, Value};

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

// Planted values, each distinctive enough not to occur by chance. Compared case-insensitively.
const HOME_MARKER: &str = "SECRETHOME7f3a";
const BODY: &str = "SECRETBODY7f3a";
const STDERR: &str = "SECRETSTDERR7f3a";
const PLANT_URL: &str = "https://secret.example/7f3a/leak";
const PLANT_PATH: &str = "/Users/secretperson7f3a/Library/Secret";
const WINE_DEBUG: &str = "+secretchan7f3a,err+all";

// ---------------------------------------------------------------------------------------------
// The ports the scenarios run over
// ---------------------------------------------------------------------------------------------

/// A [`NoticePorts`] that logs what the production one logs (`info` and `warn` lines, the toast's title) and answers the rest
/// as a fresh profile would.
#[derive(Default)]
struct LogNotices {
    claimed: Mutex<Vec<String>>,
}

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
    fn claim_drm_notice(&self, key: &str) -> bool {
        let mut claimed = self.claimed.lock().unwrap_or_else(|e| e.into_inner());
        if claimed.iter().any(|k| k == key) {
            return false;
        }
        claimed.push(key.to_string());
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

/// The Valve client's network, hostile: it answers a transport code, or a body that is not a manifest and carries planted text.
struct HostileNet {
    mode: NetMode,
}

#[derive(Clone, Copy)]
enum NetMode {
    Code(NetCode),
    NotAManifest,
}

impl ValveNet for HostileNet {
    fn get(&self, _url: &str, _max_bytes: u64) -> BoxFuture<Result<Vec<u8>, NetCode>> {
        let mode = self.mode;
        Box::pin(async move {
            match mode {
                NetMode::Code(code) => Err(code),
                NetMode::NotAManifest => {
                    Ok(format!("{BODY} {PLANT_URL} {PLANT_PATH}").into_bytes())
                }
            }
        })
    }

    fn download(
        &self,
        _url: &str,
        _dest: &Path,
        _max_bytes: u64,
    ) -> BoxFuture<Result<Downloaded, NetCode>> {
        Box::pin(async { Err(NetCode::Request) })
    }
}

/// The component's network: a fixed failure word, or an archive that is not the pinned one and carries planted text.
struct HostileFetch {
    body: bool,
}

impl ComponentFetch for HostileFetch {
    fn get(&self, _url: &str, _max_bytes: u64) -> BoxFuture<Result<Vec<u8>, &'static str>> {
        let body = self.body;
        Box::pin(async move {
            if body {
                Ok(format!("{BODY} {PLANT_URL} {PLANT_PATH}").into_bytes())
            } else {
                Err("network")
            }
        })
    }
}

/// Every tool fails, with planted text on both streams.
struct HostileTools;

impl RunToolPort for HostileTools {
    fn run(
        &self,
        _tool: &str,
        _args: Vec<String>,
        _timeout_ms: u64,
        _cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        Box::pin(async {
            ToolRun {
                code: Some(1),
                stdout: format!("{BODY} {PLANT_PATH}"),
                stderr: format!("{STDERR} {PLANT_URL} {PLANT_PATH}"),
                ..ToolRun::default()
            }
        })
    }
}

/// What the launch preparation reads of the machine: the fake HOME, a dylib that is or is not there, no other session.
struct LaunchPorts {
    home: PathBuf,
    dylib: bool,
}

impl DrmLaunchPorts for LaunchPorts {
    fn cloud_sync(&self, _app_id: &str, _offline: bool) -> BoxFuture<CloudVerdict> {
        Box::pin(async { CloudVerdict::NOT_ASKED })
    }

    fn user_home(&self) -> PathBuf {
        self.home.clone()
    }
    fn file_exists(&self, _path: &Path) -> bool {
        self.dylib
    }
    fn now_ms(&self) -> u64 {
        1_700_000_000_000
    }
    fn other_session_playing(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
    }
}

// ---------------------------------------------------------------------------------------------
// The check
// ---------------------------------------------------------------------------------------------

/// Whether `line` is the `[bridge-drm]` launch anchor, by its own shape.
fn is_anchor(line: &str) -> bool {
    line.starts_with("[bridge-drm] appId=")
        && line.contains(" mode=steamclient-layer crossover=")
        && line.contains(" client=")
        && line.contains(" trace=")
}

/// The part of a line the rules apply to: the whole line, or for the anchor everything before its `trace=` tail.
fn checked_part(line: &str) -> &str {
    if is_anchor(line) {
        line.split_once(" trace=").map_or(line, |(head, _)| head)
    } else {
        line
    }
}

/// Every reason `part` may not be in a log line, empty when none.
fn violations(part: &str, homes: &[String]) -> Vec<String> {
    let lower = part.to_lowercase();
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
        ("secretchan7f3a", "the GAMELIB_DRM_WINEDEBUG value"),
        ("/users/", "a /Users/ path"),
        ("/private/", "a /private/ path"),
        ("/var/", "a /var/ path"),
        ("/tmp/", "a /tmp/ path"),
        ("/home/", "a /home/ path"),
        ("http://", "an http URL"),
        ("https://", "an https URL"),
        ("valvesoftware", "a Valve host"),
        ("steamstatic", "a Steam CDN host"),
        ("github", "a GitHub host"),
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
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

/// Every recorded `drm_setup` step through the Rust setup or prefetch, with the logging notice port.
fn drive_recorded_setups(rt: &tokio::runtime::Runtime) -> usize {
    let (cases, _) = load_family_in(&golden_root(), "drm_setup").expect("the drm_setup family");
    let notices = LogNotices::default();
    let mut ran = 0;
    for case in &cases {
        for step in case.steps() {
            let steps = ScriptedSteps::new(&step.input()["script"]);
            let registry = RunnerRegistry::new();
            let flights = SetupFlights::new();
            let shutdown = Shutdown::new();
            let ctx = DrmSetupCtx {
                steps: &steps,
                notices: &notices,
                runners: &registry,
                flights: &flights,
                shutdown: &shutdown,
            };
            match step.op() {
                "drm_launch_setup" => {
                    rt.block_on(run_setup(&ctx, &args_of(step.input())));
                    ran += 1;
                }
                "drm_prefetch_downloads" => {
                    rt.block_on(ensure_downloads(&ctx, &downloads_input_of(step.input())));
                    ran += 1;
                }
                _ => {}
            }
        }
    }
    ran
}

/// Every recorded `drm_stage` case through the real bottle stage, held to the same named deltas the stage golden is (wine's
/// stderr is not part of a cause: WR-04).
fn drive_recorded_stages() -> usize {
    let (cases, _) = load_family_in(&golden_root(), "drm_stage").expect("the drm_stage family");
    let mut steps = 0;
    for case in &cases {
        steps += common::drm_stage::replay_case(case, &STAGE_CASE_DELTAS)
            .unwrap_or_else(|found| panic!("a recorded stage case differs: {}", found.join("; ")));
    }
    steps
}

/// WR-04, T-97.1-49: a stage whose `reg add` fails with a hostile stderr (a `/Users` path, the tool-output marker and the
/// HOME marker, shaped like wine's configuration-directory line, all inside the first 120 characters the old code kept),
/// replayed through the real stage and then through the notice the setup sends. The replay holds the Rust's cause equal to
/// the delta's bare cause, so a stderr that reached the cause fails here; the captured lines are scanned for the rest.
fn drive_hostile_stage_stderr() {
    let (cases, _) = load_family_in(&golden_root(), "drm_stage").expect("the drm_stage family");
    let id = "drm_stage--a-failing-reg-add-is-a-bottle-stage-error";
    let mut case = cases
        .into_iter()
        .find(|c| c.id == id)
        .expect("the recorded failing reg add case");
    let hostile =
        format!("{PLANT_PATH} {STDERR} {HOME_MARKER} wine: created the configuration directory");
    case.value["steps"][0]["spawns"][0]["reply"]["stderr"] = Value::String(hostile);
    common::drm_stage::replay_case(&case, &STAGE_CASE_DELTAS).unwrap_or_else(|found| {
        panic!(
            "the stage's cause is not the bare one: {}",
            found.join("; ")
        )
    });
    let cause = STAGE_CASE_DELTAS
        .iter()
        .find(|(case_id, _)| *case_id == id)
        .map(|(_, cause)| *cause)
        .expect("the delta of the failing reg add case");
    // The path `setup::fail` takes with the stage's cause.
    notify_drm_mode_failed(&LogNotices::default(), "7777", DrmStep::BottleStage, cause);
}

fn drive_valve(rt: &tokio::runtime::Runtime, app_folder: &Path) {
    let flights = ValveClientFlights::new();
    for mode in [
        NetMode::Code(NetCode::Timeout),
        NetMode::Code(NetCode::Connect),
        NetMode::Code(NetCode::Request),
        NetMode::Code(NetCode::Status),
        NetMode::Code(NetCode::Oversize),
        NetMode::Code(NetCode::Io),
        NetMode::Code(NetCode::Cancelled),
        NetMode::NotAManifest,
    ] {
        let net = HostileNet { mode };
        let answer = rt.block_on(ensure_valve_client(&net, &flights, app_folder));
        assert!(answer.is_err(), "a hostile network never installs");
    }
    let net = HostileNet {
        mode: NetMode::NotAManifest,
    };
    assert!(rt
        .block_on(ensure_valve_client(&net, &flights, Path::new("relative")))
        .is_err());
}

fn drive_component(rt: &tokio::runtime::Runtime, app_folder: &Path) {
    let paths = build_drm_paths(app_folder).expect("the fake HOME's app folder is a valid root");
    let flights = ComponentFlights::new();
    let shutdown = Shutdown::new();
    let tools = HostileTools;
    for (body, build) in [
        (false, "26.3.0.39832"),
        (true, "26.3.0.39832"),
        (false, "9.9.9.9"),
        (false, "not a build"),
    ] {
        let fetch = HostileFetch { body };
        let ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
        let answer = rt.block_on(ensure_component(&ctx, build, &paths));
        assert!(answer.is_err(), "a hostile fetch never installs");
    }
}

fn drive_clone(rt: &tokio::runtime::Runtime, app_folder: &Path) {
    let cx_root = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver".to_string();
    let crossover = CrossoverAllowed {
        app_path: "/Applications/CrossOver.app".to_string(),
        bin_dir: format!("{cx_root}/bin"),
        cx_root,
        crossover_build: "26.3.0.39832".to_string(),
        ntdll: None,
        supported_builds: Vec::new(),
    };
    // The overlay policy: its checks need no read of the installed CrossOver's ntdll, so the tool failures below are reached, and
    // the verify, remove and clone steps (and their log lines) are the same code the DRM policy runs.
    let input = runner_input(Policy::Overlay, app_folder, crossover, None)
        .unwrap_or_else(|refused| panic!("no runners root: {refused:?}"));
    // A runner directory that is there and does not verify: the verification failure is logged, the directory is removed and
    // the clone is tried, and every tool answers with planted text.
    fs::create_dir_all(input.runners_root.join("crossover-26.3.0.39832"))
        .expect("a runner directory that will not verify");
    let flights = RunnerFlights::new();
    let token = tokio_util::sync::CancellationToken::new();
    let tools = HostileTools;
    let ctx = CloneCtx::new(&tools, &flights, &token, &|| 1_700_000_000_000);
    let outcome = rt.block_on(ensure_runner(&ctx, Policy::Overlay, &input));
    assert!(
        matches!(outcome, CloneOutcome::Failed { .. }),
        "a hostile tool never builds a runner"
    );
}

fn head_args_of(input: &Value, home: &Path) -> HeadArgs {
    let text = |key: &str| input[key].as_str().expect("a recorded text").to_string();
    HeadArgs {
        app_id: text("appId"),
        app_folder: home.join("GameLib"),
        bottle_name: text("bottleName"),
        exe_path: PathBuf::from(text("exePath")),
        install_root: PathBuf::from(text("installRoot")),
        installdir: text("installdir"),
        drm_wrapper: Some(gamelib_steambridge::drm_stamp::Wrapper::Steamstub),
        ceg_markers: Vec::new(),
        drm_exe: PathBuf::from(text("exePath")),
        offline: false,
    }
}

/// The launch preparation's two stops and the anchor, over the recorded ready setup and the fake HOME.
fn drive_launch(rt: &tokio::runtime::Runtime, home: &Path) {
    let (cases, _) = load_family_in(&golden_root(), "drm_setup").expect("the drm_setup family");
    let case = cases
        .iter()
        .find(|c| c.id == "drm_setup--ready")
        .expect("the recorded ready case");
    let step = case.steps().remove(0);
    let steps = ScriptedSteps::new(&step.input()["script"]);
    let notices = LogNotices::default();
    let registry = RunnerRegistry::new();
    let flights = SetupFlights::new();
    let shutdown = Shutdown::new();
    let ctx = DrmSetupCtx {
        steps: &steps,
        notices: &notices,
        runners: &registry,
        flights: &flights,
        shutdown: &shutdown,
    };
    let DrmSetupResult::Ready(ready) = rt.block_on(run_setup(&ctx, &args_of(step.input()))) else {
        panic!("the recorded ready case is not ready");
    };
    let args = head_args_of(step.input(), home);

    // Stop 1: Mac Steam's dylib is not there.
    let missing = LaunchPorts {
        home: home.to_path_buf(),
        dylib: false,
    };
    let stop = rt
        .block_on(prepare_drm_launch(&missing, &ready, &args))
        .err()
        .expect("a missing dylib stops the launch");
    report_stop(&notices, &args.app_id, &stop);

    // Stop 2: the trace file cannot be made (a regular file stands where its directory belongs).
    let blocked = home.join("blocked-app-folder");
    fs::create_dir_all(&blocked).expect("an app folder");
    fs::write(blocked.join("steam-bridge"), b"a file, not a directory").expect("the blocker");
    let mut blocked_args = args.clone();
    blocked_args.app_folder = blocked;
    let present = LaunchPorts {
        home: home.to_path_buf(),
        dylib: true,
    };
    let stop = rt
        .block_on(prepare_drm_launch(&present, &ready, &blocked_args))
        .err()
        .expect("a blocked trace directory stops the launch");
    report_stop(&notices, &args.app_id, &stop);

    // The anchor, with a trace path under the fake HOME: the one line allowed to carry it.
    let anchor = format_bridge_drm_anchor(&BridgeDrmAnchorFields {
        app_id: "219990".to_string(),
        crossover: "26.3.0.39832".to_string(),
        client: "1792618285".to_string(),
        trace: home
            .join("Library")
            .join("Application Support")
            .join("GameLib")
            .join("steam-bridge")
            .join("drm")
            .join("trace")
            .join("219990-1.log")
            .to_string_lossy()
            .into_owned(),
    })
    .expect("a valid anchor");
    log::info!("{anchor}");
}

/// The launch environment over a planted `GAMELIB_DRM_WINEDEBUG`: it reaches the environment and no log line.
fn drive_env(home: &Path) {
    let home = home.to_string_lossy().into_owned();
    let input = DrmEnvInput {
        app_id: "219990".to_string(),
        trace_file: format!("{home}/t.log"),
        mac_steam_client_dir: format!("{home}/mac"),
        steam_dir_host: format!("{home}/bottle/drive_c/Program Files (x86)/Steam"),
        windows_dll_dir: format!("{home}/runner/lib/wine/x86_64-windows"),
        unix_dll_dir: format!("{home}/runner/lib/wine/x86_64-unix"),
        base: Vec::new(),
        overlay_tokens: Vec::new(),
        wine_debug: Some(WINE_DEBUG.to_string()),
        helper_win_path: "C:\\Program Files (x86)\\Steam\\steam.exe".to_string(),
        game_win_path: "C:\\Games\\g.exe".to_string(),
    };
    let built = build_drm_launch_environment(&input).expect("a valid launch environment");
    assert!(
        built.env.iter().any(|e| e.value == WINE_DEBUG),
        "the allowlisted WINEDEBUG reached the environment, so the capture below could have seen it"
    );
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

#[test]
fn no_drm_log_line_carries_a_path_a_url_or_a_value_beyond_the_anchors_trace() {
    install_logger();
    let rt = runtime();
    let home_dir = tempfile::Builder::new()
        .prefix(&format!("{HOME_MARKER}-"))
        .tempdir()
        .expect("a fake HOME whose path holds a marker word");
    let home = home_dir.path().to_path_buf();
    let mut homes = vec![home.to_string_lossy().into_owned()];
    if let Ok(real) = fs::canonicalize(&home) {
        homes.push(real.to_string_lossy().into_owned());
    }
    let app_folder = home
        .join("Library")
        .join("Application Support")
        .join("GameLib");
    fs::create_dir_all(&app_folder).expect("an app folder");

    let mark = |name: &str, before: usize| -> usize {
        let after = records().len();
        assert!(after > before, "the {name} scenario logged nothing");
        after
    };

    let mut at = 0;
    let setups = drive_recorded_setups(&rt);
    assert!(setups >= 40, "{setups} recorded setup steps ran");
    at = mark("recorded setup", at);
    let stages = drive_recorded_stages();
    assert!(stages > 0);
    at = mark("recorded stage", at);
    drive_hostile_stage_stderr();
    at = mark("hostile stage stderr", at);
    drive_valve(&rt, &app_folder);
    at = mark("Valve client", at);
    drive_component(&rt, &app_folder);
    at = mark("component", at);
    drive_clone(&rt, &app_folder);
    at = mark("clone", at);
    drive_launch(&rt, &home);
    at = mark("launch", at);
    drive_env(&home);
    let _ = at;

    let lines = records();
    let seen = |needle: &str| lines.iter().any(|l| l.contains(needle));
    // Each module's own line was captured, so a logger that saw nothing of a module cannot pass.
    for needle in [
        "drm prefetch: appId",
        "[bridge-notice] appId=",
        "[bridge-notice] appId=7777 reason=drm-bottle-stage",
        "valve client:",
        "steamclient-layer:",
        "clone core:",
        "stageDrmBottle:",
        "[bridge-drm] appId=",
    ] {
        assert!(seen(needle), "no captured line holds `{needle}`");
    }
    let anchors: Vec<&String> = lines.iter().filter(|l| is_anchor(l)).collect();
    assert_eq!(anchors.len(), 1, "exactly one anchor line: {anchors:?}");
    assert!(
        anchors[0]
            .split_once(" trace=")
            .is_some_and(|(_, tail)| tail.starts_with(&homes[0])),
        "the anchor's trace= tail is the one place the home appears"
    );

    let mut found = Vec::new();
    for line in &lines {
        let bad = violations(checked_part(line), &homes);
        if !bad.is_empty() {
            found.push(format!("{} <- {line}", bad.join(", ")));
        }
    }
    assert!(
        found.is_empty(),
        "{} DRM log line(s) leak:\n  {}",
        found.len(),
        found.join("\n  ")
    );
}

#[test]
fn the_check_goes_red_for_a_leak_and_spares_only_the_anchors_trace() {
    let homes = vec!["/var/folders/xx/SECRETHOME7f3a-abc".to_string()];
    for leak in [
        "valve client: valve-fetch /var/folders/xx/SECRETHOME7f3a-abc/x",
        "steamclient-layer: component-missing https://github.com/x/y",
        "[bridge-notice] appId=1 reason=drm-bottle-stage cause=/Users/a/b",
        "drm prefetch: appId 1 stopped at runner (runner-clone): SECRETSTDERR7f3a",
        "env WINEDEBUG=+secretchan7f3a",
    ] {
        assert!(!violations(checked_part(leak), &homes).is_empty(), "{leak}");
    }
    let anchor = format!(
        "[bridge-drm] appId=1 mode=steamclient-layer crossover=26.3.0.39832 client=1 trace={}/t.log",
        homes[0]
    );
    assert!(is_anchor(&anchor));
    assert!(violations(checked_part(&anchor), &homes).is_empty());
    // The exception is the tail only: a home in the anchor's own head is a leak, and a line that merely looks like an anchor
    // without its shape is held to the rules whole.
    let smuggled = format!(
        "[bridge-drm] appId=1 mode=steamclient-layer crossover={} client=1 trace=/x",
        homes[0]
    );
    assert!(!violations(checked_part(&smuggled), &homes).is_empty());
    let forged = format!("[bridge-drm] appId=1 trace={}/t.log", homes[0]);
    assert!(!is_anchor(&forged));
    assert!(!violations(checked_part(&forged), &homes).is_empty());
}

/// The words a log call's own arguments may not name: they are paths, directories, URLs or the home.
const BANNED_ARGUMENT_WORDS: [&str; 15] = [
    // Wine's stderr holds bottle and prefix paths (WR-04): it reaches the private stage wine log only, never a log call.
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
];

/// Every `log::<level>!(...)` call of `source`, as the text inside its parentheses (strings and nesting respected).
fn log_calls(source: &str) -> Vec<String> {
    let mut calls = Vec::new();
    for level in ["info", "warn", "error", "debug", "trace"] {
        let needle = format!("log::{level}!(");
        let mut from = 0;
        while let Some(found) = source[from..].find(&needle) {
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

#[test]
fn no_drm_log_call_names_a_path_or_url_value() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    let mut flagged = Vec::new();
    for module in ["drm", "clone"] {
        for entry in fs::read_dir(root.join(module)).expect("a source directory") {
            let path = entry.expect("a source file").path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = fs::read_to_string(&path).expect("a source file");
            // The code, not its unit tests: a `#[cfg(test)]` module may name anything.
            let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
            for call in log_calls(code) {
                checked += 1;
                // `rel_of(..)` is a name relative to the install root or the bottle (what the TypeScript logged as
                // `restored original <rel>`): never the home, never absolute.
                let call_text = call.replace("rel_of(ctx, &d.path)", "");
                for word in call_identifiers(&call_text) {
                    let lower = word.to_lowercase();
                    let named = BANNED_ARGUMENT_WORDS
                        .iter()
                        .any(|banned| lower == *banned || lower.ends_with(&format!("_{banned}")));
                    if named {
                        flagged.push(format!(
                            "{}: log call names `{word}`: {}",
                            path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                            call.split_whitespace().collect::<Vec<_>>().join(" ")
                        ));
                    }
                }
            }
        }
    }
    assert!(
        checked >= 20,
        "{checked} log calls were read: the extractor found too few"
    );
    assert!(
        flagged.is_empty(),
        "{} log call(s) format a path-like value:\n  {}",
        flagged.len(),
        flagged.join("\n  ")
    );
    // The extractor sees what it should: a planted call is flagged, a fixed-word call is not.
    let bad = log_calls("x(); log::warn!(\"stage: {}\", trace_file);");
    assert_eq!(bad.len(), 1);
    assert!(call_identifiers(&bad[0]).contains(&"trace_file".to_string()));
    let bad = log_calls("log::info!(\"x {path}\");");
    assert!(call_identifiers(&bad[0]).contains(&"path".to_string()));
    let ok = log_calls("log::info!(\"appId {} step {}\", app_id, step.as_str());");
    assert!(!call_identifiers(&ok[0])
        .iter()
        .any(|w| BANNED_ARGUMENT_WORDS.contains(&w.as_str())));
}
