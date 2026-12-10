//! T-28-04 (96.1-05, T-96.1-15): the bottle lifecycle module formats no path, setting or engine location into a log line.
//!
//! A capturing `log::Log` (every level, every thread) records while every op of the module runs over planted secrets in
//! every input: provision (CrossOver, a refused create, the built-in engine), stop, the deadline kill, both end-of-session
//! kills (a usable hint and an unusable one), discard, the typed reap (a report and a failure), the exit settle (a fired
//! one whose reap fails, and a cancel) and the shared-redist step (a reply, a rejection that begins with a path and a
//! reply that is not a pass outcome). No captured line may carry a planted value: the fake HOME, an engine path, a
//! hint bin, a DRM runner directory, a settings path (prefix and engine), the CrossOver location the engine answers, a
//! process name the engine reports. An app id, a bottle name (which is `GameLibSteamBridge-<appId>`), a status word and a
//! count are allowed, and the test shows the capture is not empty and sees the app id, so a logger that captured
//! nothing cannot pass.
//!
//! One test in its own binary: the capture is process-wide.
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottle::provision::{self, Fallback, ProvisionRequest};
use gamelib_steambridge::bottle::reap::{self, ReapScope};
use gamelib_steambridge::bottle::redist_step::redist_step;
use gamelib_steambridge::bottle::settle::{self, SettleTimer, TimerHandle};
use gamelib_steambridge::bottle::stop;
use gamelib_steambridge::bottle::{BottleCtx, BottleFacts};
use gamelib_steambridge::ports::BridgeEngine;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use serde_json::{json, Value};

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Captures every record at every level, from any thread.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {} {}", record.level(), record.target(), record.args());
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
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

const APP_ID: &str = "206060";
const BOTTLE: &str = "GameLibSteamBridge-206060";

// Planted secrets, each distinctive enough not to occur by chance. Compared case-insensitively.
const ENGINE_BIN: &str = "SECRETENGINE7f3a";
const HINT_BIN: &str = "SECRETHINT7f3a";
const RUNNER_DIR: &str = "SECRETRUNNER7f3a";
const PREFIX: &str = "SECRETPREFIX7f3a";
const CX_DIR: &str = "SECRETCX7f3a";
const PROCESS: &str = "SECRETPROC7f3a";
const CREATE_ERROR: &str = "SECRETCREATE7f3a";
const REJECTION: &str = "SECRETREJECT7f3a";

/// The engine: every answer carries a planted value somewhere a careless log line might copy it from.
struct Engine {
    /// What `engine_bottle_create_crossover` answers.
    create: Mutex<Value>,
    /// Whether `engine_bottle_reap_survivors` is refused (with a fixed word, as the engine's own errors are).
    reap_fails: AtomicBool,
}

impl BridgeEngine for Engine {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        match op {
            "engine_cx_resolve_bin_dir" => Ok(json!(format!("/{CX_DIR}/bin"))),
            "engine_bottle_kill_wineserver" => Ok(json!(true)),
            "engine_bottle_reap_survivors" if self.reap_fails.load(Ordering::SeqCst) => {
                Err("reap-refused".to_string())
            }
            "engine_bottle_reap_survivors" => Ok(json!({
                "found": [{ "pid": 1, "name": PROCESS }],
                "terminated": 1,
                "killed": 0,
                "kept": [PROCESS],
            })),
            "engine_bottle_create_crossover" => Ok(self.create.lock().unwrap().clone()),
            "engine_bottle_create_fallback" => Ok(json!({ "status": "done", "createdHere": true })),
            _ => Ok(json!(true)),
        }
    }
}

/// Holds every scheduled settle until the test runs them.
#[derive(Default)]
struct Held(Mutex<Vec<Box<dyn FnOnce() + Send>>>);

struct HeldHandle;

impl TimerHandle for HeldHandle {
    fn cancel(&self) {}
}

impl SettleTimer for Held {
    fn after(&self, _: u64, fire: Box<dyn FnOnce() + Send>) -> Box<dyn TimerHandle> {
        self.0.lock().unwrap().push(fire);
        Box::new(HeldHandle)
    }
}

fn facts(home: &std::path::Path) -> BottleFacts {
    BottleFacts {
        protected_names: Vec::new(),
        drm_runner_bin_dir: Some(format!("/{RUNNER_DIR}/bin")),
        registered_wineserver_bin: Some(format!("/{ENGINE_BIN}/bin/wineserver")),
        hint_wine_bins: vec![
            format!("/{HINT_BIN}/bin/wine"),
            home.join(HINT_BIN).to_string_lossy().into_owned(),
        ],
    }
}

fn request(create_timeout: Option<u64>, home: &std::path::Path) -> ProvisionRequest {
    ProvisionRequest {
        bottle_name: BOTTLE.to_string(),
        hint_wine_bins: vec![format!("/{HINT_BIN}/bin/wine")],
        create_timeout_ms: create_timeout,
        fallback_settings: json!({ "winePrefix": home.join(PREFIX).to_string_lossy() }),
        ..ProvisionRequest::default()
    }
}

#[test]
fn no_log_line_of_a_bottle_op_carries_a_path_a_setting_or_an_engine_location() {
    install_logger();
    let home = tempfile::tempdir().expect("a fake profile");
    fs::create_dir_all(bottle_dir(home.path(), BOTTLE)).expect("the game's bottle");
    // A hint binary that exists, so the usable arm of the end-of-session kill runs too.
    let hint_file: PathBuf = home.path().join(HINT_BIN);
    fs::write(&hint_file, b"").expect("a hint binary");

    let engine = Arc::new(Engine {
        create: Mutex::new(json!({ "status": "done", "createdHere": true })),
        reap_fails: AtomicBool::new(false),
    });
    let held = Arc::new(Held::default());
    let ctx = BottleCtx::new(engine.clone(), home.path().to_path_buf(), Shutdown::new())
        .with_settle_timer(held.clone());
    let facts = facts(home.path());

    // Provision: a good create, a create the engine refuses with its own text, the built-in engine, and a rejected engine.
    assert!(provision::provision(&ctx, &request(Some(5_000), home.path())).is_done());
    *engine.create.lock().unwrap() = json!({
        "status": "error",
        "errorCode": "crossover-create-failed",
        "error": format!("/{CREATE_ERROR}/cxbottle failed"),
    });
    assert!(!provision::provision(&ctx, &request(None, home.path())).is_done());
    let mut fallback = request(None, home.path());
    fallback.fallback = Some(Fallback {
        engine: json!({ "bin": format!("/{ENGINE_BIN}/bin/wine") }),
        pin_id: "pin".to_string(),
    });
    fallback.cancel_id = Some("hygiene-1".to_string());
    assert!(provision::provision(&ctx, &fallback).is_done());
    let mut foreign = request(None, home.path());
    foreign.wine_version_type = Some("wine".to_string());
    assert!(!provision::provision(&ctx, &foreign).is_done());
    assert!(!provision::discard(&ctx, "GameLibSteam"));

    // Stop, the deadline kill and both end-of-session kills.
    stop::stop(&ctx, APP_ID, &facts);
    stop::kill(&ctx, APP_ID, &facts, 5_000);
    let hint = hint_file.to_string_lossy().into_owned();
    stop::end_session(&ctx, APP_ID, Some(BOTTLE), &facts, 5_000, Some(&hint));
    stop::end_session(
        &ctx,
        APP_ID,
        Some(BOTTLE),
        &BottleFacts::default(),
        5_000,
        Some(&format!("relative/{HINT_BIN}/wineserver")),
    );
    stop::end_session_with(
        &ctx,
        APP_ID,
        Some(BOTTLE),
        &facts,
        Some(&format!("/{RUNNER_DIR}/bin")),
        5_000,
    );
    stop::stop(&ctx, "20x", &facts);

    // The typed reap: a report, then a refusal.
    assert!(reap::reap(engine.as_ref(), BOTTLE, ReapScope::Observe, Some(2_000)).is_some());
    engine.reap_fails.store(true, Ordering::SeqCst);
    assert!(reap::reap(engine.as_ref(), BOTTLE, ReapScope::All, None).is_none());

    // The exit settle: one that fires with its reap refused, one refused outright, and a cancel.
    assert!(settle::schedule(&ctx, APP_ID, BOTTLE, None));
    assert!(!settle::schedule(
        &ctx,
        APP_ID,
        "GameLibSteamBridge-1",
        None
    ));
    let fires: Vec<_> = held.0.lock().unwrap().drain(..).collect();
    for fire in fires {
        fire();
    }
    assert!(settle::cancel(&ctx, APP_ID));
    engine.reap_fails.store(false, Ordering::SeqCst);

    // The shared-redist step: a settled reply, a rejection that begins with a path, and a reply that is no pass outcome.
    let settings = json!({
        "wineCrossoverBottle": BOTTLE,
        "winePrefix": home.path().join(PREFIX).to_string_lossy(),
        "wineVersion": { "bin": format!("/{ENGINE_BIN}/bin/wine"), "type": "crossover" },
    });
    let runner = format!("/{RUNNER_DIR}/bin");
    let settled =
        |_: &Value| Ok(json!({ "status": "settled", "installed": ["228990"], "failed": [] }));
    redist_step(&settled, APP_ID, settings.clone(), true, Some(&runner));
    let rejected = |_: &Value| Err(format!("/{REJECTION}/engine failed"));
    redist_step(&rejected, APP_ID, settings.clone(), false, Some(&runner));
    let bad = |_: &Value| Ok(json!({ "status": format!("/{REJECTION}/x") }));
    redist_step(&bad, APP_ID, settings, false, None);

    let lines = records();
    assert!(
        lines.iter().any(|l| l.contains(&format!("Steam {APP_ID}"))),
        "the capture saw no op: {lines:?}"
    );
    for needle in ["provision", "stop", "settle", "redist step", "reap"] {
        assert!(
            lines.iter().any(|l| l.to_lowercase().contains(needle)),
            "the capture holds no {needle} line: {lines:?}"
        );
    }
    let mut secrets: Vec<String> = [
        ENGINE_BIN,
        HINT_BIN,
        RUNNER_DIR,
        PREFIX,
        CX_DIR,
        PROCESS,
        CREATE_ERROR,
        REJECTION,
    ]
    .into_iter()
    .map(str::to_lowercase)
    .collect();
    secrets.push(home.path().to_string_lossy().to_lowercase());
    for line in &lines {
        let lower = line.to_lowercase();
        for secret in &secrets {
            assert!(
                !lower.contains(secret.as_str()),
                "a log line carries {secret}: {line}"
            );
        }
    }
}
