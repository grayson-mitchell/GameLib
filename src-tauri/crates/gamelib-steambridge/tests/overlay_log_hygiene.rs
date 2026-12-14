//! T-28-04 (97.2-09, T-97.2-31, SC1 and SC2): no overlay or session-reaction log line carries the user's home, a path, an env
//! value, the raw Mac Steam console line, a marker or a URL.
//!
//! A capturing `log::Log` (every level, every thread) records while the overlay runs over planted secrets. The shape is
//! `drm_log_hygiene.rs`'s, widened to the 97.2 surface. This file drives:
//!
//! - **the TCP preparation** (`prepare_tcp`): the recorded `step-clone-both-copies-fail` case, rebuilt over a fake HOME whose path
//!   holds a marker word, with the overlay on, the input fix variable and the probe armed (`GAMELIB_OVERLAY_INPUT_PROBE=1`)
//!   beside a planted experiment, and every `cp` of the clone answering a planted `/Users/...` path, URL and text on both
//!   streams; the same case once more with the engine refusing the in-app push.
//!
//! No captured line may hold the fake HOME (either spelling), its marker, a `/Users/`, `/private/`, `/var/`, `/tmp/` or `/home/`
//! path, an `http` URL, or a planted value (the response text, the tool output, the planted URL, path and variable values). The
//! test shows the capture is not empty and sees each module's own line, so a logger that captured nothing cannot pass.
//!
//! The one place a hygiene finding is fixed is the line's source: a fixed word, no path, no text. This file never widens a rule
//! or names an exemption to make a line pass.
//!
//! One capture test in its own binary: the capture is process-wide.
#![cfg(unix)]

mod common;

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

use common::overlay_steps::{
    seed_clone_tree, FixedSource, Recorder, RecordingOverlayState, ScriptedOverlaySteps,
    ScriptedTools, StepScript,
};
use common::{load_family_in, Case, FakeHome, BASE_MS, GOLDEN_ROOT};
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::head::ports::{NoticePorts, SettingsSource};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::overlay::prepare::{
    prepare_tcp, OverlayContext, OverlayEnv, OverlayPrepareCtx, RegisteredSelection,
    TcpPrepareInput,
};
use gamelib_wine::wine_cmd::env::GameSettingsView;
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

/// The recorded case `id` of `family`, as a copy a scenario may rewrite.
fn recorded_case(family: &str, id: &str) -> Case {
    let (cases, _) = load_family_in(&golden_root(), family).expect("the family");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("the recorded case {id} is not in {family}"))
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
        platform: "darwin".to_string(),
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

/// Rewrites a recorded `prepare_tcp` case into a hostile one: the probe armed beside a planted experiment and a planted input
/// fix value, every `cp` of the clone answering planted text on both streams, and the engine's push answering `push`.
fn hostile_prepare_case(mut case: Case, push: Value) -> Case {
    let step = &mut case.value["steps"][0];
    step["input"]["env"] = json!({
        "inputFix": PLANT_ENV,
        "probe": "1",
        "experiment": PLANT_EXPERIMENT,
    });
    let hostile = format!("{STDERR} {PLANT_URL} {PLANT_PATH}");
    for call in step["result"]["calls"]
        .as_array_mut()
        .expect("recorded calls")
    {
        match call["kind"].as_str() {
            Some("tool") if call["argv"][0] == "/bin/cp" => {
                call["reply"]["stderr"] = Value::String(hostile.clone());
                call["reply"]["stdout"] = Value::String(format!("{BODY} {PLANT_PATH}"));
            }
            Some("publish-notice") => call["reply"] = push.clone(),
            _ => {}
        }
    }
    case
}

/// One `prepare_tcp` over the recorded case's world, rebuilt in `home`, with the logging notice port.
fn run_prepare(rt: &tokio::runtime::Runtime, case: &Case, home: &FakeHome) {
    let steps = case.steps();
    let step = &steps[0];
    let input = home.expand(step.input());
    let calls: Vec<Value> = step.result()["calls"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let app_id = text(&input, "appId").to_string();
    let recorder = Recorder::new();
    let state = RecordingOverlayState::new(recorder.clone(), &calls);
    let tools = ScriptedTools::new(recorder.clone(), &calls, home);
    let steps_port =
        ScriptedOverlaySteps::new(recorder.clone(), StepScript::of(&input, &calls, home));
    let crossover = json!({
        "bin": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine").to_string_lossy(),
        "name": "CrossOver",
        "type": "crossover",
        "wineserver": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver").to_string_lossy(),
    });
    let source: Arc<dyn SettingsSource> = Arc::new(FixedSource {
        global: input["settings"].clone(),
        crossover: Some(crossover),
    });
    let settings: GameSettingsView =
        serde_json::from_value(input["settings"].clone()).expect("the recorded settings read");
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
        steps: steps_port,
        notices: Arc::new(LogNotices),
        state,
        runners: Arc::new(RunnerRegistry::new()),
        settings: source,
        tools,
        flights: Arc::new(RunnerFlights::new()),
        shutdown: gamelib_core::shutdown::Shutdown::new(),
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
        previous_runner: None,
        selection,
        overlay_off: false,
        facts,
    };
    let answer = rt.block_on(prepare_tcp(&ctx, request));
    assert!(
        answer.overlay.is_none(),
        "a clone whose every copy failed leaves the launch without the overlay"
    );
}

/// The TCP preparation over hostile steps: the failing clone's notice, the probe and the input fix lines, with the engine
/// answering the push and then refusing it.
fn drive_hostile_prepare(rt: &tokio::runtime::Runtime) {
    let id = "overlay_prepare--step-clone-both-copies-fail";
    for push in [json!(true), json!({ "reject": "planted refusal" })] {
        let case = hostile_prepare_case(recorded_case("overlay_prepare", id), push);
        let home = marker_home(&case);
        run_prepare(rt, &case, &home);
    }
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
    drive_hostile_prepare(&rt);
    at = mark("hostile preparation", at);
    let _ = at;

    let lines = records();
    let seen = |needle: &str| lines.iter().any(|l| l.contains(needle));
    // Each module's own line was captured, so a logger that saw nothing of a module cannot pass.
    for needle in [
        "overlay=on source=",
        "overlay input probe=on",
        "[bridge-notice] appId=206060 reason=overlay-clone",
        "overlay notice surface=in-app pushed=",
        "overlay notice could not be pushed",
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
    ] {
        assert!(!violations(leak, &homes).is_empty(), "{leak}");
    }
    assert!(violations(
        "SteamGame: appId 206060 overlay attach: attached gameoverlayui pid=4 game pid=5 after 12ms",
        &homes
    )
    .is_empty());
}
