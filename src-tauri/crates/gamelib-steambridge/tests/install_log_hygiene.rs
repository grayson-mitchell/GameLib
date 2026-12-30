//! T-28-04 (95.2-09): the bridge install op formats no path, executable name, bottle setting, removal fact,
//! engine location, placement or depot error text, title or CEG marker into a log line.
//!
//! A capturing `log::Log` (every level, every thread) records while `ops::dispatch("steambridge_install", ...)`
//! (and `steambridge_install_finish` where the install owes it) runs over fakes that plant a distinct marker in
//! every input: the fake HOME path, the resolved exe's path and file name, every member of `bottleSettings`,
//! `wineserverBinDir`, each removal fact, the redist skip reason (a long non-word string), the redist's own
//! error text and answer, a placement error text, a depot error text, an engine refusal's reason, a CEG marker
//! and the owner's title. Ten runs cover the success (the redist settles), a skipped and a failed redist, a
//! placement error, the win64 dead end, the CEG dead end with a refused removal and with an engine failure, a
//! depot error and a depot port failure, and a library that refuses both writes. No captured line may carry a
//! planted value. The capture is shown not to be empty and to name the app ids of the runs that log by id, so
//! a logger that captured nothing cannot pass.
//!
//! One test in its own binary: the capture and the install slot are process-wide.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, Once};

use common::{build_ctx, Case, FakeHome, Scripted};
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::{self, InstallCtx};
use gamelib_steambridge::ops;
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, PeScans};
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};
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

// Planted secrets, each distinctive enough not to occur by chance. Compared case-insensitively.
const GAME_DIR: &str = "SECRETGAMEDIR7f3a";
const EXE_NAME: &str = "SECRETEXE7f3a.exe";
const PREFIX: &str = "SECRETPREFIX7f3a";
const ENGINE_BIN: &str = "SECRETENGINE7f3a";
const ENGINE_NAME: &str = "SECRETENGINENAME7f3a";
const WINESERVER_BIN: &str = "SECRETWSBIN7f3a";
const KNOWN_INSTALL: &str = "SECRETKNOWN7f3a";
const SELF_KEY: &str = "SECRETSELFKEY7f3a";
const PROTECTED_ROOT: &str = "SECRETPROTROOT7f3a";
const PROTECTED_NAME: &str = "SECRETPROTNAME7f3a";
const SKIP_REASON: &str = "SECRETSKIP7f3a: The Engine Is Missing At /Users/someone/Library/CrossOver, so no redist runs here";
/// The op's own error is a fixed word (`install/ports.rs`), and the flow logs the whole string only when it is one;
/// a message that carries anything else, a secret-shaped word first included, must never reach a line.
const REDIST_ERROR: &str = "SECRETREDISTERR7f3a failed";
const REDIST_STATUS: &str = "SECRETREDISTSTATUS7f3a /path";
const REDIST_ITEM: &str = "SECRETREDISTITEM7f3a";
const PLACE_ERROR: &str = "SECRETPLACEERR7f3a /Users/someone/game/steam_api.dll";
const DEPOT_ERROR: &str = "SECRETDEPOTERR7f3a /Users/someone/steamapps";
const DEPOT_PORT: &str = "SECRETDEPOTPORT7f3a";
const ENGINE_REASON: &str = "SECRETREASON7f3a /Users/someone/Bottles";
const ENGINE_ERROR: &str = "SECRETENGINEERR7f3a";
const CEG_MARKER: &str = "SECRETCEGMARKER7f3a";
const TITLE: &str = "SECRETTITLE7f3a Deluxe Edition";
const LIBRARY_ERROR: &str = "SECRETLIBERR7f3a /Users/someone/library.json";
const POLL_ERROR: &str = "SECRETPOLL7f3a";
const NOTIFY_BODY: &str = "SECRETTOAST7f3a";
/// A folder a bridge bottle holds beyond its game (quick 261231-cdj).
const FOUND_FOLDER: &str = "SECRETFOUND7f3a";

/// What one run's fakes answer.
#[derive(Clone)]
struct Scenario {
    name: &'static str,
    app_id: String,
    /// The depot port's answer.
    depot: Result<Value, String>,
    /// Placement's answer.
    place: Value,
    /// The redist pass's answer.
    redist: Result<Value, String>,
    /// The engine's answer to the bridge bottle removal.
    engine: Result<Value, String>,
    /// Whether the caller skips the redist pass (and why), else it sends bottle settings.
    skip_redist: bool,
    /// Whether the library refuses both writes.
    library_fails: bool,
    /// Whether the bottle holds a folder beyond its game, so that a dead end keeps it.
    other_folder: bool,
}

fn done() -> Result<Value, String> {
    Ok(json!({ "result": { "status": "done" } }))
}

fn placed() -> Value {
    json!({
        "status": "placed",
        "shimPath": format!("/{PLACE_ERROR}"),
        "verdict": { "status": "clean", "arch": "x86", "missingSymbols": [], "scannedAt": "2026-12-09T00:00:00Z" },
    })
}

fn settled() -> Result<Value, String> {
    Ok(json!({
        "status": "settled",
        "installed": [REDIST_ITEM],
        "failed": [],
    }))
}

fn removed() -> Result<Value, String> {
    Ok(json!({ "outcome": "removed" }))
}

fn scenarios() -> Vec<Scenario> {
    let base = |name: &'static str, n: u32| Scenario {
        name,
        app_id: format!("{}", 1_000_100 + n),
        depot: done(),
        place: placed(),
        redist: settled(),
        engine: removed(),
        skip_redist: false,
        library_fails: false,
        other_folder: false,
    };
    vec![
        base("success", 0),
        Scenario {
            skip_redist: true,
            ..base("success-redist-skipped", 1)
        },
        Scenario {
            redist: Err(REDIST_ERROR.to_string()),
            ..base("success-redist-error", 2)
        },
        Scenario {
            redist: Ok(
                json!({ "status": REDIST_STATUS, "installed": [REDIST_ITEM], "failed": [REDIST_ITEM] }),
            ),
            ..base("success-redist-unreadable-status", 3)
        },
        Scenario {
            place: json!({ "status": "error", "error": PLACE_ERROR }),
            ..base("placement-error", 4)
        },
        Scenario {
            place: json!({ "status": "shim-not-built", "arch": "x64" }),
            ..base("win64-dead-end", 5)
        },
        Scenario {
            place: json!({ "status": "shim-not-built", "arch": "x64" }),
            other_folder: true,
            ..base("win64-dead-end-bottle-kept", 20)
        },
        Scenario {
            place: json!({
                "status": "placed",
                "verdict": { "status": "clean", "arch": "x86", "missingSymbols": [], "scannedAt": "2026-12-09T00:00:00Z" },
                "drm": { "kind": "ceg", "markers": [CEG_MARKER] },
            }),
            engine: Ok(json!({ "outcome": "refused", "reason": ENGINE_REASON })),
            ..base("ceg-dead-end-removal-refused", 6)
        },
        Scenario {
            place: json!({
                "status": "placed",
                "drm": { "kind": "ceg", "markers": [CEG_MARKER] },
            }),
            engine: Err(ENGINE_ERROR.to_string()),
            ..base("ceg-dead-end-engine-failure", 7)
        },
        Scenario {
            depot: Ok(
                json!({ "result": { "status": "error", "error": DEPOT_ERROR, "errorAction": "retry" } }),
            ),
            ..base("depot-error", 8)
        },
        Scenario {
            depot: Err(DEPOT_PORT.to_string()),
            ..base("depot-port-failure", 9)
        },
        Scenario {
            library_fails: true,
            ..base("library-refuses-writes", 10)
        },
    ]
}

/// The fakes of one run: every port answers the scenario, and every input they could echo is planted.
struct World {
    scenario: Scenario,
    exe: String,
}

impl DepotInstall for World {
    fn install(&self, _: Value) -> Result<Value, String> {
        self.scenario.depot.clone()
    }
}

impl InstallPollOps for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err(POLL_ERROR.to_string())
    }
}

impl InstallLibrary for World {
    fn bridge_installed(&self, _: &str, _: &str) -> Result<(), String> {
        if self.scenario.library_fails {
            Err(LIBRARY_ERROR.to_string())
        } else {
            Ok(())
        }
    }
    fn bridge_failed(&self, _: &str, _: bool) -> Result<(), String> {
        if self.scenario.library_fails {
            Err(LIBRARY_ERROR.to_string())
        } else {
            Ok(())
        }
    }
    fn title(&self, _: &str) -> Option<String> {
        Some(TITLE.to_string())
    }
}

impl InstallSteps for World {
    fn resolve_launch_exe(&self, _: &str) -> Option<String> {
        Some(self.exe.clone())
    }
    fn place_shim(&self, _: &PlaceArgs) -> Value {
        self.scenario.place.clone()
    }
    fn redist(&self, _: &RedistInstallArgs) -> Result<Value, String> {
        self.scenario.redist.clone()
    }
}

impl BridgeEngine for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        self.scenario.engine.clone()
    }
}

impl FixReporter for World {
    fn report_ceg(&self, _: &str) {}
}

impl Notifier for World {
    fn notify(&self, _: Option<&str>, _: &'static str, _: &'static str) {
        let _ = NOTIFY_BODY;
    }
}

impl Frontend for World {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

/// The post-placement DRM reads: the launch exe is a SteamStub one carrying a planted CEG marker, so the mode
/// leg of the flow reads both scans.
struct Scans;

impl PeScans for Scans {
    fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
        Err("unused".to_string())
    }
    fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
        Ok(json!({ "real": path.to_string_lossy() }))
    }
    fn steam_drm(&self, _: &Path) -> Result<Value, String> {
        Ok(json!({ "parsed": true, "readError": null, "cegMarkers": [CEG_MARKER] }))
    }
    fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
        Ok(json!({ "drmWrapper": "steamstub" }))
    }
}

/// One run over a fresh profile: the op's answer and whether the finish was settled.
fn run_scenario(home: &FakeHome, scenario: &Scenario) -> Result<Value, String> {
    let app = scenario.app_id.as_str();
    let bottle = bridge_bottle_name_for(app).expect("a numeric app id names a bottle");
    let game = bottle_dir(home.path(), &bottle)
        .join("drive_c/Program Files (x86)/Steam/steamapps/common")
        .join(GAME_DIR);
    fs::create_dir_all(&game).expect("a game folder");
    let exe = game.join(EXE_NAME);
    fs::write(&exe, b"MZ").expect("an exe");
    // The manifest a `done` download leaves: the bottle holds its game and nothing else.
    let steamapps = game
        .parent()
        .and_then(Path::parent)
        .expect("the steamapps folder");
    let manifest = format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\"{app}\"\n\t\"installdir\"\t\"{GAME_DIR}\"\n\t\"StateFlags\"\t\"4\"\n}}\n"
    );
    fs::write(steamapps.join(format!("appmanifest_{app}.acf")), manifest).expect("a manifest");
    if scenario.other_folder {
        let folder = bottle_dir(home.path(), &bottle)
            .join("drive_c")
            .join(FOUND_FOLDER);
        fs::create_dir_all(&folder).expect("a folder in the bottle");
        fs::write(folder.join("a"), "x").expect("a file in it");
    }

    let case = Case {
        id: scenario.name.to_string(),
        text: String::new(),
        value: json!({ "seed": {}, "steps": [] }),
    };
    let scripted = Scripted::new(&case, home);
    let bridge = BridgeCtx {
        scans: Arc::new(Scans),
        ..build_ctx(&scripted, home)
    };
    let world = Arc::new(World {
        scenario: scenario.clone(),
        exe: exe.to_string_lossy().into_owned(),
    });
    install::install_for_test(Arc::new(InstallCtx {
        depot: world.clone(),
        poll: world.clone(),
        library: world.clone(),
        steps: world.clone(),
        engine: world.clone(),
        fixes: world.clone(),
        notifier: world.clone(),
        frontend: world.clone(),
        user_home: home.path().to_path_buf(),
        platform: "darwin",
        shutdown: gamelib_core::shutdown::global().clone(),
    }));

    let mut args = json!({
        "appId": app,
        "installArgs": { "installPath": home.path().join(PREFIX).to_string_lossy() },
        "removal": {
            "knownInstalls": { (SELF_KEY): { "path": home.path().join(KNOWN_INSTALL).to_string_lossy() } },
            "selfKey": SELF_KEY,
            "protectedRoots": [home.text(), format!("/{PROTECTED_ROOT}")],
            "protectedNames": [PROTECTED_NAME],
        },
    });
    if scenario.skip_redist {
        args["redistSkipped"] = json!(SKIP_REASON);
    } else {
        args["bottleSettings"] = json!({
            "wineCrossoverBottle": bottle,
            "winePrefix": home.path().join(PREFIX).to_string_lossy(),
            "wineVersion": {
                "bin": home.path().join(ENGINE_BIN).join("bin").join("wine").to_string_lossy(),
                "name": ENGINE_NAME,
                "type": "crossover",
            },
        });
    }

    let before = install::finish::owed_count_for(app);
    let answer = ops::dispatch("steambridge_install", Some(&bridge), &[args]);
    if install::finish::owed_count_for(app) > before {
        let finished = ops::dispatch(
            "steambridge_install_finish",
            Some(&bridge),
            &[json!({ "appId": app })],
        );
        assert_eq!(
            finished,
            Ok(json!({ "sent": true })),
            "{}: the finish",
            scenario.name
        );
    }
    install::reset_for_test();
    answer
}

#[test]
fn no_log_line_of_a_bridge_install_carries_a_path_a_name_a_setting_a_fact_or_an_error_text() {
    install_logger();
    let mut homes = Vec::new();
    let mut answers = Vec::new();
    for scenario in scenarios() {
        let home = FakeHome::new();
        let answer = run_scenario(&home, &scenario)
            .unwrap_or_else(|e| panic!("{}: the op answered an error word: {e}", scenario.name));
        answers.push((scenario.clone(), answer));
        homes.push(home);
    }

    // The runs ran the paths they name: the success installs, every dead end answers its error.
    let status = |name: &str| {
        answers
            .iter()
            .find(|(s, _)| s.name == name)
            .map(|(_, a)| {
                a["result"]["status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .expect("a scenario")
    };
    for name in [
        "success",
        "success-redist-skipped",
        "success-redist-error",
        "success-redist-unreadable-status",
        "library-refuses-writes",
    ] {
        assert_eq!(status(name), "done", "{name}");
    }
    for name in [
        "placement-error",
        "win64-dead-end",
        "win64-dead-end-bottle-kept",
        "ceg-dead-end-removal-refused",
        "ceg-dead-end-engine-failure",
        "depot-error",
        "depot-port-failure",
    ] {
        assert_eq!(status(name), "error", "{name}");
    }

    let lines = records();
    assert!(!lines.is_empty(), "the capture saw nothing");
    for name in [
        "success",
        "win64-dead-end",
        "win64-dead-end-bottle-kept",
        "ceg-dead-end-removal-refused",
    ] {
        let app = &answers
            .iter()
            .find(|(s, _)| s.name == name)
            .expect("a scenario")
            .0
            .app_id;
        assert!(
            lines.iter().any(|l| l.contains(app.as_str())),
            "the capture saw no line naming {app} ({name}): {lines:?}"
        );
    }

    let mut secrets: Vec<String> = [
        GAME_DIR,
        EXE_NAME,
        PREFIX,
        ENGINE_BIN,
        ENGINE_NAME,
        WINESERVER_BIN,
        KNOWN_INSTALL,
        SELF_KEY,
        FOUND_FOLDER,
        PROTECTED_ROOT,
        PROTECTED_NAME,
        "SECRETSKIP7f3a",
        "the engine is missing",
        "SECRETREDISTERR7f3a",
        "SECRETREDISTSTATUS7f3a",
        REDIST_ITEM,
        "SECRETPLACEERR7f3a",
        "SECRETDEPOTERR7f3a",
        DEPOT_PORT,
        "SECRETREASON7f3a",
        ENGINE_ERROR,
        CEG_MARKER,
        "SECRETTITLE7f3a",
        "SECRETLIBERR7f3a",
        POLL_ERROR,
        NOTIFY_BODY,
        "/users/someone",
    ]
    .into_iter()
    .map(str::to_lowercase)
    .collect();
    for home in &homes {
        secrets.push(home.text().to_lowercase());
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
