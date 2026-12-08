//! T-28-04 (95.1-16): the shared-redist runner formats no path, installer argument, registry key, engine
//! location or depot key into a log line.
//!
//! A capturing `log::Log` (every level, every thread) records while the whole pass runs over planted secrets in
//! every input: the happy path, an installer that times out, an entry rejected by the containment rules, an
//! installer that fails, and a user cancel. No captured line may carry a planted value; the fake HOME path, the
//! installer's file name and its switch, the bottle settings' prefix and engine paths, a HasRunKey path, the
//! engine's CrossOver location and a depot key riding in the download's answer are each planted. An app id, a
//! depot id, a count and a status word are allowed, and the test shows the capture is not empty and sees the
//! app id, so a logger that captured nothing cannot pass.
//!
//! One test in its own binary: the capture is process-wide.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::ports::{
    BridgeEngine, RedistDownload, RedistOptIn, WineOutcome, WineRunner,
};
use gamelib_steambridge::redist::{self, RedistCtx, RedistInstallArgs};
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::Frontend;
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

const APP_ID: &str = "1000000";
const BOTTLE: &str = "GameLibSteamBridge-1000000";

// Planted secrets, each distinctive enough not to occur by chance. Compared case-insensitively.
const INSTALLER: &str = "SECRETINSTALLER7f3a";
const SWITCH: &str = "secretswitch7f3a";
const PREFIX: &str = "SECRETPREFIX7f3a";
const ENGINE_BIN: &str = "SECRETENGINE7f3a";
const HAS_RUN_KEY: &str = "SECRETHASRUN7f3a";
const CX_DIR: &str = "SECRETCX7f3a";
const DEPOT_KEY: &str = "SECRETDEPOTKEYdeadbeefcafef00d";

/// What the installer's wine step does in a scenario.
#[derive(Clone, Copy)]
enum Installer {
    Succeeds,
    TimesOut,
    Fails,
    Cancelled,
}

/// Answers a `reg query` as "no such value", a `reg add` or `reg delete` as done, and the installer as the
/// scenario says.
struct Wine(Installer);

impl WineRunner for Wine {
    fn run(&self, command: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
        let first = command["commandParts"][0].as_str().unwrap_or_default();
        let second = command["commandParts"][1].as_str().unwrap_or_default();
        if first == "reg" {
            return WineOutcome {
                code: Some(if second == "query" { 1 } else { 0 }),
                ..WineOutcome::default()
            };
        }
        match self.0 {
            Installer::Succeeds => WineOutcome {
                code: Some(0),
                ..WineOutcome::default()
            },
            Installer::TimesOut => WineOutcome {
                timed_out: true,
                ..WineOutcome::default()
            },
            Installer::Fails => WineOutcome {
                code: Some(1),
                ..WineOutcome::default()
            },
            Installer::Cancelled => WineOutcome {
                cancelled: true,
                ..WineOutcome::default()
            },
        }
    }
}

/// The session end finds a CrossOver install at a planted location and ends the server.
struct Engine;

impl BridgeEngine for Engine {
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        match op {
            "engine_cx_resolve_bin_dir" => Ok(json!(format!("/{CX_DIR}/bin"))),
            "engine_bottle_kill_wineserver" => Ok(json!(true)),
            _ => Ok(Value::Null),
        }
    }
}

/// A download answering one vcredist depot; `process` is the installer script's entry, so a scenario can plant a
/// contained installer or one that escapes `_CommonRedist`. The depot key rides in members the pass never reads.
struct Download {
    process: String,
}

impl RedistDownload for Download {
    fn download(
        &self,
        _: &Value,
        _: &CancelToken,
        on_component: &dyn Fn(&str),
    ) -> Result<Value, String> {
        on_component("vcredist 2010");
        Ok(json!({
            "status": "ok",
            "depotKey": DEPOT_KEY,
            "depots": [{
                "depotId": "228983",
                "gid": "gid-228983",
                "kind": "vcredist",
                "label": "vcredist 2010",
                "installDirHost": "/cache/steamapps/common/Steamworks Shared",
                "depotKey": DEPOT_KEY,
                "entries": [{
                    "name": "x86",
                    "hasRunKey": format!("HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\{HAS_RUN_KEY}"),
                    "minimumHasRunValue": 1,
                    "processes": [{
                        "process": self.process,
                        "command": format!("/{SWITCH} /quiet"),
                    }],
                    "requirementOs": null
                }]
            }],
            "failed": [],
            "skipped": []
        }))
    }
}

struct NoOptIn;

impl RedistOptIn for NoOptIn {
    fn steam_shared_redists(&self, _: &str) -> Option<Value> {
        None
    }
}

struct Quiet;

impl Frontend for Quiet {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

/// One pass over a fresh profile; the op's answer.
fn run_scenario(home: &Path, installer: Installer, process: String) -> Value {
    fs::create_dir_all(bottle_dir(home, BOTTLE)).expect("a bottle folder");
    let ctx = RedistCtx {
        wine: Arc::new(Wine(installer)),
        engine: Arc::new(Engine),
        download: Arc::new(Download { process }),
        opt_in: Arc::new(NoOptIn),
        frontend: Arc::new(Quiet),
        clock: Arc::new(SystemClock),
        cache_steamapps_dir: home.join("cache"),
        user_home: home.to_path_buf(),
        platform: "darwin",
        shutdown: Shutdown::new(),
    };
    let args: RedistInstallArgs = serde_json::from_value(json!({
        "appId": APP_ID,
        "bottleSettings": {
            "wineCrossoverBottle": BOTTLE,
            "winePrefix": home.join(PREFIX).to_string_lossy(),
            "wineVersion": {
                "bin": home.join(ENGINE_BIN).join("bin").join("wine").to_string_lossy(),
                "name": "stand-in",
                "type": "crossover",
            },
        },
    }))
    .expect("the op's arguments");
    redist::install_op_with(&ctx, &args).expect("the op answered")
}

fn contained(name: &str) -> String {
    format!("%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\{name}.exe")
}

#[test]
fn no_log_line_of_a_redist_pass_carries_a_path_an_argument_a_key_or_a_secret() {
    install_logger();
    let mut homes = Vec::new();
    let mut answers = Vec::new();
    let scenarios = [
        ("happy", Installer::Succeeds, contained(INSTALLER)),
        ("timeout", Installer::TimesOut, contained(INSTALLER)),
        ("failure", Installer::Fails, contained(INSTALLER)),
        ("cancel", Installer::Cancelled, contained(INSTALLER)),
        (
            "reject",
            Installer::Succeeds,
            format!("%INSTALLDIR%\\_CommonRedist\\..\\..\\{INSTALLER}.exe"),
        ),
    ];
    for (name, installer, process) in scenarios {
        let home = tempfile::tempdir().expect("a fake profile");
        answers.push((name, run_scenario(home.path(), installer, process)));
        homes.push(home);
    }

    let status = |name: &str| {
        answers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, a)| a["status"].as_str().unwrap_or_default().to_string())
            .expect("a scenario")
    };
    assert_eq!(status("happy"), "settled");
    assert_eq!(status("timeout"), "unsettled");
    assert_eq!(status("failure"), "unsettled");
    assert_eq!(status("cancel"), "cancelled");
    assert_eq!(status("reject"), "settled");

    let lines = records();
    assert!(
        lines.iter().any(|l| l.contains(&format!("Steam {APP_ID}"))),
        "the capture saw no pass: {lines:?}"
    );
    let mut secrets: Vec<String> = vec![
        INSTALLER,
        SWITCH,
        PREFIX,
        ENGINE_BIN,
        HAS_RUN_KEY,
        CX_DIR,
        DEPOT_KEY,
        "depotkey",
    ]
    .into_iter()
    .map(str::to_lowercase)
    .collect();
    for home in &homes {
        secrets.push(home.path().to_string_lossy().to_lowercase());
    }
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
