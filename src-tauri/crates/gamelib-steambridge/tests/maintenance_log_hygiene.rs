//! T-28-04 (95.3-11): the bridge update, verify and uninstall ops format no path, executable name, bottle
//! setting, removal fact, observation root, engine location, placement, depot or engine error text, branch,
//! build, depot id or title into a log line.
//!
//! A capturing `log::Log` (every level, every thread) records while `ops::dispatch(...)` runs each op over fakes
//! that plant a distinct marker in every input: the fake HOME path, the resolved exe's path and file name, the
//! context's `steamappsDir`, `installdir` and branch, every member of `bottleSettings`, `wineserverBinDir`, each
//! removal fact, the uninstall's `observe.roots`, the redist skip reason (a long non-word string), every error
//! text the depot, the redist, the placement, the engine, the library and the store can answer, a CEG marker, a
//! skipped depot id, a build id and the owner's title. Each op is driven through every outcome it has:
//!
//! - update: refused (running), error (context, estimate, job), abort (the job's token cancelled), a short disk,
//!   an unresolved branch, done (with the owed finish settled, the redist settled, skipped, or failing);
//! - verify: refused (running, busy), error (context, manifest, job, follow-ups), cancelled, verified;
//! - uninstall: removed, absent, refused, error (engine failure, engine `failed`), observe-failed.
//!
//! No captured line may carry a planted value. The capture is shown not to be empty and to name the app ids of
//! the runs that log by id, and a planted line is shown to trip the scan, so a logger that captured nothing or a
//! scan that matched nothing cannot pass.
//!
//! The capture, the install slot and the maintenance slot are process-wide, so each test takes the one turn and
//! clears the capture before it runs.
#![cfg(unix)]

mod install_ports;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, Once};

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::global;
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::{self, InstallCtx};
use gamelib_steambridge::maintenance::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use gamelib_steambridge::maintenance::{self, MaintenanceCtx};
use gamelib_steambridge::ops;
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{BridgeEngine, BridgeStore, PeScans};
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::Frontend;
use install_ports::bridge_ctx_with;
use serde_json::{json, Map, Value};

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TURN: Mutex<()> = Mutex::new(());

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

/// Takes the one turn (the capture and both slots are process-wide), installs the logger and clears the capture.
fn turn() -> MutexGuard<'static, ()> {
    let guard = TURN.lock().unwrap_or_else(|e| e.into_inner());
    install_logger();
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    guard
}

// Planted secrets, each distinctive enough not to occur by chance. Compared case-insensitively.
const HOME: &str = "/SECRETHOME7f3a";
const GAME_DIR: &str = "SECRETGAMEDIR7f3a";
const EXE_NAME: &str = "SECRETEXE7f3a.exe";
const STEAMAPPS: &str = "SECRETSTEAMAPPS7f3a";
const INSTALLDIR: &str = "SECRETINSTALLDIR7f3a";
const BRANCH: &str = "SECRETBRANCH7f3a";
const BUILD: &str = "SECRETBUILD7f3a";
const SKIPPED_DEPOT: &str = "SECRETSKIPPEDDEPOT7f3a";
const PREFIX: &str = "SECRETPREFIX7f3a";
const ENGINE_BIN: &str = "SECRETENGINE7f3a";
const ENGINE_NAME: &str = "SECRETENGINENAME7f3a";
const WINESERVER_BIN: &str = "SECRETWSBIN7f3a";
const KNOWN_INSTALL: &str = "SECRETKNOWN7f3a";
const SELF_KEY: &str = "SECRETSELFKEY7f3a";
const PROTECTED_ROOT: &str = "SECRETPROTROOT7f3a";
const PROTECTED_NAME: &str = "SECRETPROTNAME7f3a";
const ROOT_STEAM: &str = "SECRETROOTSTEAM7f3a";
const ROOT_BOTTLE: &str = "SECRETROOTBOTTLE7f3a";
const ROOT_BRIDGE: &str = "SECRETROOTBRIDGE7f3a";
const SKIP_REASON: &str = "SECRETSKIP7f3a: The Engine Is Missing At /Users/someone/Library/CrossOver, so no redist runs here";
const REDIST_ERROR: &str = "/Users/someone/engine SECRETREDISTERR7f3a failed";
const REDIST_ITEM: &str = "SECRETREDISTITEM7f3a";
const PLACE_ERROR: &str = "SECRETPLACEERR7f3a /Users/someone/game/steam_api.dll";
const CONTEXT_ERROR: &str = "SECRETCONTEXTERR7f3a /Users/someone/steamapps";
const ESTIMATE_ERROR: &str = "SECRETESTIMATEERR7f3a /Users/someone/steamapps";
const JOB_ERROR: &str = "SECRETJOBERR7f3a /Users/someone/steamapps";
const OTHER_BOTTLE: &str = "SECRETOTHERBOTTLE7f3a";
const ENGINE_REASON: &str = "SECRETREASON7f3a /Users/someone/Bottles";
const ENGINE_ERROR: &str = "SECRETENGINEERR7f3a";
const OTHER_KEY: &str = "SECRETOTHERKEY7f3a";
const OBSERVE_ERROR: &str = "SECRETOBSERVEERR7f3a /Users/someone/library.json";
const LIBRARY_ERROR: &str = "SECRETLIBERR7f3a /Users/someone/library.json";
const STORE_ERROR: &str = "SECRETSTOREERR7f3a /Users/someone/library.json";
const CEG_MARKER: &str = "SECRETCEGMARKER7f3a";
const TITLE: &str = "SECRETTITLE7f3a Deluxe Edition";
const POLL_ERROR: &str = "SECRETPOLL7f3a";
const NON_NUMERIC_APP: &str = "SECRETAPP7f3a";
/// A folder the bridge bottle holds beyond its game, as the bottle scan names it.
const FOUND_FOLDER: &str = "SECRETFOUND7f3a";

/// Every marker a log line must not carry, lower-cased.
fn secrets() -> Vec<String> {
    [
        HOME,
        GAME_DIR,
        EXE_NAME,
        STEAMAPPS,
        INSTALLDIR,
        BRANCH,
        BUILD,
        SKIPPED_DEPOT,
        PREFIX,
        ENGINE_BIN,
        ENGINE_NAME,
        WINESERVER_BIN,
        KNOWN_INSTALL,
        SELF_KEY,
        PROTECTED_ROOT,
        PROTECTED_NAME,
        ROOT_STEAM,
        ROOT_BOTTLE,
        ROOT_BRIDGE,
        "SECRETSKIP7f3a",
        "the engine is missing",
        "SECRETREDISTERR7f3a",
        REDIST_ITEM,
        "SECRETPLACEERR7f3a",
        "SECRETCONTEXTERR7f3a",
        "SECRETESTIMATEERR7f3a",
        "SECRETJOBERR7f3a",
        OTHER_BOTTLE,
        "SECRETREASON7f3a",
        ENGINE_ERROR,
        OTHER_KEY,
        "SECRETOBSERVEERR7f3a",
        "SECRETLIBERR7f3a",
        "SECRETSTOREERR7f3a",
        CEG_MARKER,
        "SECRETTITLE7f3a",
        POLL_ERROR,
        NON_NUMERIC_APP,
        FOUND_FOLDER,
        "/users/someone",
    ]
    .into_iter()
    .map(str::to_lowercase)
    .collect()
}

/// The first line that carries a planted value, with the value it carries.
fn first_leak(lines: &[String]) -> Option<(String, String)> {
    let secrets = secrets();
    lines.iter().find_map(|line| {
        let lower = line.to_lowercase();
        secrets
            .iter()
            .find(|secret| lower.contains(secret.as_str()))
            .map(|secret| (secret.clone(), line.clone()))
    })
}

/// What one run's fakes answer.
#[derive(Clone)]
struct Scenario {
    name: &'static str,
    app_id: String,
    /// The args the TS driver reads for the update and the verify.
    running: bool,
    busy: bool,
    unattended: bool,
    opt_in: bool,
    /// Whether the caller skips the redist pass (and why), else it sends bottle settings.
    skip_redist: bool,
    /// What the update context answers.
    context: Value,
    /// What the estimate answers.
    estimate: Value,
    /// The free bytes the disk read answers.
    disk_free: Option<f64>,
    /// The owner's cached update state.
    state: Option<Value>,
    /// What the delta job answers.
    update_job: Value,
    /// What the verify job answers.
    verify_job: Value,
    /// The job cancels its own op's token before it answers (a stop from the user).
    job_cancels: bool,
    /// What the installed-depots read answers.
    installed: Option<Value>,
    /// Placement's answer.
    place: Value,
    /// The redist pass's answer.
    redist: Result<Value, String>,
    /// The engine's answer to the bridge bottle removal.
    engine: Result<Value, String>,
    /// Whether the library refuses its writes (the update invalidation).
    library_fails: bool,
    /// Whether the owner's uninstall observation fails.
    observe_fails: bool,
    /// Whether the store refuses the verdict writes.
    store_fails: bool,
    /// The home the bridge bottle is looked for under.
    user_home: std::path::PathBuf,
}

fn good_context(app: &str) -> Value {
    json!({
        "bridgeBottleName": format!("GameLibSteamBridge-{app}"),
        "steamappsDir": format!("{HOME}/{STEAMAPPS}"),
        "installdir": INSTALLDIR,
        "branch": BRANCH,
        "oldGidByDepot": [["1001", "11"], ["1002", "22"]],
    })
}

fn good_estimate() -> Value {
    json!({
        "targetBuild": BUILD, "downloadBytes": 10, "peakBytes": 1000,
        "oldManifestAvailable": true, "computedAt": 0
    })
}

fn good_installed() -> Value {
    json!({
        "buildid": BUILD,
        "installedDepots": [
            { "depotId": "1001", "manifest": "11", "size": "0" },
            { "depotId": "1002", "manifest": "22", "size": "0" }
        ]
    })
}

fn committed_delta() -> Value {
    json!({
        "status": "done",
        "delta": {
            "mode": "chunk", "changedFiles": [PLACE_ERROR], "removedFiles": [ROOT_BRIDGE],
            "reusedBytes": 0, "cdnBytes": 0, "peakBytes": 0, "committed": true
        }
    })
}

fn placed() -> Value {
    json!({
        "status": "placed",
        "shimPath": format!("/{PLACE_ERROR}"),
        "verdict": { "status": "clean", "arch": "x86", "missingSymbols": [], "scannedAt": "2026-12-09T00:00:00Z" },
    })
}

fn settled() -> Result<Value, String> {
    Ok(json!({ "status": "settled", "installed": [REDIST_ITEM], "failed": [] }))
}

fn removed() -> Result<Value, String> {
    Ok(json!({ "outcome": "removed" }))
}

fn base(name: &'static str, n: u32) -> Scenario {
    let app_id = format!("{}", 1_000_200 + n);
    Scenario {
        name,
        context: good_context(&app_id),
        app_id,
        running: false,
        busy: false,
        unattended: false,
        opt_in: false,
        skip_redist: false,
        estimate: good_estimate(),
        disk_free: Some(1.0e12),
        state: None,
        update_job: committed_delta(),
        verify_job: json!({ "status": "done", "repaired": true, "skippedDepots": [SKIPPED_DEPOT] }),
        job_cancels: false,
        installed: Some(good_installed()),
        place: placed(),
        redist: settled(),
        engine: removed(),
        library_fails: false,
        observe_fails: false,
        store_fails: false,
        user_home: std::path::PathBuf::from(HOME),
    }
}

fn update_scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            unattended: true,
            ..base("update-done", 0)
        },
        Scenario {
            skip_redist: true,
            opt_in: true,
            ..base("update-done-redist-skipped-opt-in", 1)
        },
        Scenario {
            redist: Err(REDIST_ERROR.to_string()),
            ..base("update-done-redist-error", 2)
        },
        Scenario {
            place: json!({ "status": "error", "error": PLACE_ERROR }),
            library_fails: true,
            store_fails: true,
            ..base("update-done-placement-error-library-refuses", 3)
        },
        Scenario {
            running: true,
            ..base("update-refused-running", 4)
        },
        Scenario {
            context: json!({ "error": CONTEXT_ERROR }),
            unattended: true,
            ..base("update-error-context", 5)
        },
        Scenario {
            context: json!({
                "bridgeBottleName": OTHER_BOTTLE,
                "steamappsDir": format!("{HOME}/{STEAMAPPS}"),
                "installdir": INSTALLDIR,
                "branch": BRANCH,
                "oldGidByDepot": [],
            }),
            ..base("update-error-other-bottle-in-context", 6)
        },
        Scenario {
            estimate: json!({ "error": ESTIMATE_ERROR }),
            unattended: true,
            ..base("update-error-estimate", 7)
        },
        Scenario {
            update_job: json!({ "status": "error", "error": JOB_ERROR, "errorAction": "retry" }),
            unattended: true,
            ..base("update-error-job", 8)
        },
        Scenario {
            job_cancels: true,
            update_job: json!({ "status": "cancelled" }),
            ..base("update-abort", 9)
        },
        Scenario {
            disk_free: Some(1.0),
            unattended: true,
            ..base("update-not-enough-disk", 10)
        },
        Scenario {
            state: Some(json!({ "reason": "branch-unresolved" })),
            unattended: true,
            ..base("update-branch-unresolved", 11)
        },
        Scenario {
            update_job: json!({ "status": "done" }),
            ..base("update-done-no-delta-report", 12)
        },
    ]
}

fn verify_scenarios() -> Vec<Scenario> {
    vec![
        base("verify-verified", 20),
        Scenario {
            skip_redist: true,
            ..base("verify-verified-redist-skipped", 21)
        },
        Scenario {
            place: json!({ "status": "error", "error": PLACE_ERROR }),
            redist: Err(REDIST_ERROR.to_string()),
            store_fails: true,
            ..base("verify-followups-failed", 22)
        },
        Scenario {
            verify_job: json!({ "status": "error", "error": JOB_ERROR, "errorAction": "retry" }),
            ..base("verify-error-job", 23)
        },
        Scenario {
            job_cancels: true,
            verify_job: json!({ "status": "cancelled" }),
            ..base("verify-cancelled", 24)
        },
        Scenario {
            running: true,
            ..base("verify-refused-running", 25)
        },
        Scenario {
            busy: true,
            ..base("verify-refused-busy", 26)
        },
        Scenario {
            context: json!({ "error": CONTEXT_ERROR }),
            ..base("verify-error-context", 27)
        },
        Scenario {
            installed: None,
            ..base("verify-error-manifest-unreadable", 28)
        },
        Scenario {
            context: json!({
                "bridgeBottleName": OTHER_BOTTLE,
                "steamappsDir": format!("{HOME}/{STEAMAPPS}"),
                "installdir": INSTALLDIR,
                "branch": BRANCH,
                "oldGidByDepot": [],
            }),
            ..base("verify-error-other-bottle-in-context", 29)
        },
    ]
}

fn uninstall_scenarios() -> Vec<Scenario> {
    vec![
        base("uninstall-removed", 40),
        Scenario {
            engine: Ok(json!({ "outcome": "absent" })),
            ..base("uninstall-absent", 41)
        },
        Scenario {
            engine: Ok(
                json!({ "outcome": "refused", "reason": ENGINE_REASON, "otherKey": OTHER_KEY }),
            ),
            ..base("uninstall-refused", 42)
        },
        Scenario {
            engine: Err(ENGINE_ERROR.to_string()),
            ..base("uninstall-error-engine-failure", 43)
        },
        Scenario {
            engine: Ok(json!({ "outcome": "failed", "reason": ENGINE_REASON })),
            ..base("uninstall-error-engine-failed", 44)
        },
        Scenario {
            observe_fails: true,
            ..base("uninstall-observe-failed", 45)
        },
        Scenario {
            app_id: NON_NUMERIC_APP.to_string(),
            engine: Ok(json!({ "outcome": "invalid", "reason": ENGINE_REASON })),
            ..base("uninstall-error-non-numeric-app-id", 46)
        },
        base("uninstall-refused-contents", 47),
        // Keeping the bottle, with the poll ops failing: the game stays and one word says so.
        base("uninstall-keep-unverified", 48),
    ]
}

/// The fakes of one run: every port answers the scenario, and every input they could echo is planted.
struct World {
    s: Scenario,
    exe: String,
}

impl DepotInstall for World {
    fn install(&self, _: Value) -> Result<Value, String> {
        Err(POLL_ERROR.to_string())
    }
}

impl InstallPollOps for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err(POLL_ERROR.to_string())
    }
}

impl InstallLibrary for World {
    fn bridge_installed(&self, _: &str, _: &str) -> Result<(), String> {
        Err(LIBRARY_ERROR.to_string())
    }
    fn bridge_failed(&self, _: &str, _: bool) -> Result<(), String> {
        Err(LIBRARY_ERROR.to_string())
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
        self.s.place.clone()
    }
    fn redist(&self, _: &RedistInstallArgs) -> Result<Value, String> {
        self.s.redist.clone()
    }
}

impl BridgeEngine for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        self.s.engine.clone()
    }
}

impl FixReporter for World {
    fn report_ceg(&self, _: &str) {}
}

impl Notifier for World {
    fn notify(&self, _: Option<&str>, _: &'static str, _: &'static str) {}
}

impl Frontend for World {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

impl MaintenanceDepot for World {
    fn update_context(&self, _: &str) -> Value {
        self.s.context.clone()
    }
    fn estimate(&self, _: Value, _: &CancelToken) -> Value {
        self.s.estimate.clone()
    }
    fn download_depots(&self, _: Value, cancel: &CancelToken) -> Value {
        if self.s.job_cancels {
            cancel.cancel();
        }
        self.s.update_job.clone()
    }
    fn verify(&self, _: Value, cancel: &CancelToken) -> Value {
        if self.s.job_cancels {
            cancel.cancel();
        }
        self.s.verify_job.clone()
    }
    fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
        self.s.installed.clone()
    }
    fn disk_free_bytes(&self, _: &str) -> Option<f64> {
        self.s.disk_free
    }
    fn default_steam_path(&self) -> String {
        format!("{HOME}/{PREFIX}")
    }
}

/// The update and verify runs never reach the destructive-path guard (only the sweep does, 96.3-12): a call fails
/// closed.
impl gamelib_steaminstall::ports::SafetyOps for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("scripted:no-safety".to_string())
    }
}

impl MaintenanceLibrary for World {
    fn update_state(&self, _: &str) -> Option<Value> {
        self.s.state.clone()
    }
    fn update_invalidate(&self, _: &str) -> Result<(), String> {
        if self.s.library_fails {
            Err(LIBRARY_ERROR.to_string())
        } else {
            Ok(())
        }
    }
    fn uninstall_observe(&self, _: &str, _: &str, _: &Value, _: bool) -> Result<(), String> {
        if self.s.observe_fails {
            Err(OBSERVE_ERROR.to_string())
        } else {
            Ok(())
        }
    }
}

/// Places each `{{name}}` of `template` with its param's text, as the unescaped catalogue does.
fn fill(template: &str, params: &Map<String, Value>) -> String {
    let mut out = template.to_string();
    for (name, value) in params {
        let text = match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        out = out.replace(&format!("{{{{{name}}}}}"), &text);
    }
    out
}

impl Copies for World {
    fn t(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
    fn t_unescaped(&self, _: &str, default: &str, params: &Map<String, Value>) -> String {
        fill(default, params)
    }
}

struct ZeroClock;

impl Clock for ZeroClock {
    fn now_ms(&self) -> u64 {
        0
    }
}

/// A store that holds an entry for every app and, when told to, refuses every write with a planted error text.
struct Store {
    fails: bool,
}

impl BridgeStore for Store {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        if self.fails {
            Err(STORE_ERROR.to_string())
        } else {
            Ok(true)
        }
    }
}

/// The post-placement DRM reads: the launch exe is a SteamStub one carrying a planted CEG marker, so the mode leg
/// of the follow-ups reads both scans.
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

/// Installs the contexts of one run over `s`, and returns the bridge context to dispatch with.
fn setup(s: &Scenario) -> gamelib_steambridge::ports::BridgeCtx {
    let app = s.app_id.as_str();
    let exe = format!(
        "{HOME}/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-{app}/drive_c/Program Files (x86)/Steam/steamapps/common/{GAME_DIR}/{EXE_NAME}"
    );
    let world = Arc::new(World { s: s.clone(), exe });
    install::install_for_test(Arc::new(InstallCtx {
        depot: world.clone(),
        poll: world.clone(),
        library: world.clone(),
        steps: world.clone(),
        engine: world.clone(),
        fixes: world.clone(),
        notifier: world.clone(),
        frontend: world.clone(),
        user_home: s.user_home.clone(),
        platform: "darwin",
        shutdown: global().clone(),
    }));
    maintenance::install_for_test(Arc::new(MaintenanceCtx {
        depot: world.clone(),
        library: world.clone(),
        copies: world.clone(),
        clock: Arc::new(ZeroClock),
        safety: world,
    }));
    bridge_ctx_with(
        global().clone(),
        Arc::new(Store {
            fails: s.store_fails,
        }),
        Arc::new(Scans),
    )
}

fn teardown() {
    install::reset_for_test();
    maintenance::reset_for_test();
}

/// The bottle settings a caller that has an engine sends, every member planted.
fn bottle_settings(app: &str) -> Value {
    json!({
        "wineCrossoverBottle": format!("GameLibSteamBridge-{app}"),
        "winePrefix": format!("{HOME}/{PREFIX}"),
        "wineVersion": {
            "bin": format!("{HOME}/{ENGINE_BIN}/bin/wine"),
            "name": ENGINE_NAME,
            "type": "crossover",
        },
    })
}

/// Adds the redist members of a run: the bottle settings, or the skip reason.
fn with_redist(mut args: Value, s: &Scenario) -> Value {
    if s.skip_redist {
        args["redistSkipped"] = json!(SKIP_REASON);
    } else {
        args["bottleSettings"] = bottle_settings(&s.app_id);
    }
    args
}

fn run_update(s: &Scenario) -> Result<Value, String> {
    let bridge = setup(s);
    let app = s.app_id.as_str();
    let mut args = json!({ "appId": app, "running": s.running, "unattended": s.unattended });
    if s.opt_in {
        args["optInDlc"] = json!(["313250"]);
    }
    let args = with_redist(args, s);
    let before = install::finish::owed_count_for(app);
    let answer = ops::dispatch("steambridge_update", Some(&bridge), &[args]);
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
            s.name
        );
    }
    teardown();
    answer
}

fn run_verify(s: &Scenario) -> Result<Value, String> {
    let bridge = setup(s);
    let args = with_redist(
        json!({ "appId": s.app_id, "running": s.running, "busy": s.busy }),
        s,
    );
    let answer = ops::dispatch("steambridge_verify", Some(&bridge), &[args]);
    teardown();
    answer
}

fn run_uninstall(s: &Scenario) -> Result<Value, String> {
    let bridge = setup(s);
    let args = json!({
        "appId": s.app_id,
        "removal": {
            "knownInstalls": [{ "key": SELF_KEY, "path": format!("{HOME}/{KNOWN_INSTALL}") }],
            "selfKey": SELF_KEY,
            "protectedRoots": [HOME, format!("/{PROTECTED_ROOT}")],
            "protectedNames": [PROTECTED_NAME],
        },
        "observe": {
            "roots": {
                "steamRoot": format!("{HOME}/{ROOT_STEAM}"),
                "bottleSteamappsRoot": format!("{HOME}/{ROOT_BOTTLE}"),
                "bridgeSteamappsRoot": format!("{HOME}/{ROOT_BRIDGE}"),
            },
            "bridgeAuthoritative": true,
        },
        "bottle": {
            "contents": { "found": [], "complete": true },
            "keep": s.name == "uninstall-keep-unverified",
        },
    });
    let answer = ops::dispatch("steambridge_uninstall", Some(&bridge), &[args]);
    teardown();
    answer
}

/// The scan over everything captured, with the capture shown not to be empty and to name the app ids of the runs.
fn assert_clean(scenarios: &[Scenario], naming: &[&str]) {
    let lines = records();
    assert!(!lines.is_empty(), "the capture saw nothing");
    for name in naming {
        let app = &scenarios
            .iter()
            .find(|s| s.name == *name)
            .expect("a scenario")
            .app_id;
        assert!(
            lines.iter().any(|l| l.contains(app.as_str())),
            "the capture saw no line naming {app} ({name}): {lines:?}"
        );
    }
    if let Some((secret, line)) = first_leak(&lines) {
        panic!("a log line carries {secret}: {line}");
    }
}

#[test]
fn no_log_line_of_a_bridge_update_carries_a_path_a_setting_a_branch_a_title_or_an_error_text() {
    let _turn = turn();
    let scenarios = update_scenarios();
    let mut answers = Vec::new();
    for s in &scenarios {
        let answer = run_update(s)
            .unwrap_or_else(|e| panic!("{}: the op answered an error word: {e}", s.name));
        answers.push((s.name, answer));
    }

    // The runs ran the paths they name.
    let result = |name: &str| {
        answers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, a)| {
                a["result"]["status"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .expect("a scenario")
    };
    for name in [
        "update-done",
        "update-done-redist-skipped-opt-in",
        "update-done-redist-error",
        "update-done-placement-error-library-refuses",
        "update-done-no-delta-report",
    ] {
        assert_eq!(result(name), "done", "{name}");
    }
    for name in [
        "update-refused-running",
        "update-error-context",
        "update-error-other-bottle-in-context",
        "update-error-estimate",
        "update-error-job",
        "update-not-enough-disk",
        "update-branch-unresolved",
    ] {
        assert_eq!(result(name), "error", "{name}");
    }
    assert_eq!(result("update-abort"), "abort");

    assert_clean(
        &scenarios,
        &[
            "update-done",
            "update-error-job",
            "update-abort",
            "update-not-enough-disk",
        ],
    );
}

#[test]
fn no_log_line_of_a_bridge_verify_carries_a_path_a_setting_a_build_a_depot_a_title_or_an_error_text(
) {
    let _turn = turn();
    let scenarios = verify_scenarios();
    let mut answers = Vec::new();
    for s in &scenarios {
        let answer = run_verify(s)
            .unwrap_or_else(|e| panic!("{}: the op answered an error word: {e}", s.name));
        answers.push((s.name, answer));
    }

    let outcome = |name: &str| {
        answers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, a)| a["outcome"].as_str().unwrap_or_default().to_string())
            .expect("a scenario")
    };
    for name in ["verify-verified", "verify-verified-redist-skipped"] {
        assert_eq!(outcome(name), "verified", "{name}");
    }
    assert_eq!(outcome("verify-cancelled"), "cancelled");
    for name in [
        "verify-followups-failed",
        "verify-error-job",
        "verify-refused-running",
        "verify-refused-busy",
        "verify-error-context",
        "verify-error-manifest-unreadable",
        "verify-error-other-bottle-in-context",
    ] {
        assert_eq!(outcome(name), "error", "{name}");
    }

    assert_clean(
        &scenarios,
        &[
            "verify-verified",
            "verify-error-job",
            "verify-cancelled",
            "verify-followups-failed",
        ],
    );
}

#[test]
fn no_log_line_of_a_bridge_uninstall_carries_a_path_a_removal_root_a_key_a_title_or_an_error_text()
{
    let _turn = turn();
    let mut scenarios = uninstall_scenarios();
    // A real bottle on disk, holding a folder that no report showed: its name must reach no log line.
    let home = tempfile::tempdir().expect("a temp home");
    for s in &mut scenarios {
        if s.name == "uninstall-refused-contents" {
            let folder = home
                .path()
                .join("Library/Application Support/CrossOver/Bottles")
                .join(format!("GameLibSteamBridge-{}", s.app_id))
                .join("drive_c")
                .join(FOUND_FOLDER);
            std::fs::create_dir_all(&folder).expect("a folder in the bottle");
            std::fs::write(folder.join("a"), "x").expect("a file in it");
            s.user_home = home.path().to_path_buf();
        }
    }
    let mut answers = Vec::new();
    for s in &scenarios {
        answers.push((s.name, run_uninstall(s)));
    }

    let outcome = |name: &str| {
        answers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, a)| a.clone())
            .expect("a scenario")
    };
    let word = |name: &str| {
        outcome(name).unwrap_or_else(|e| panic!("{name}: the op answered an error word: {e}"))
            ["outcome"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(word("uninstall-removed"), "removed");
    assert_eq!(word("uninstall-absent"), "absent");
    assert_eq!(word("uninstall-refused"), "refused");
    for name in [
        "uninstall-error-engine-failure",
        "uninstall-error-engine-failed",
        "uninstall-error-non-numeric-app-id",
    ] {
        assert_eq!(word(name), "error", "{name}");
    }
    assert_eq!(
        outcome("uninstall-observe-failed"),
        Err("steambridge_uninstall:observe-failed".to_string())
    );
    assert_eq!(
        outcome("uninstall-refused-contents"),
        Err("steambridge_uninstall:contents-changed".to_string())
    );
    assert_eq!(
        outcome("uninstall-keep-unverified"),
        Err("steambridge_uninstall:unverified".to_string())
    );

    assert_clean(
        &scenarios,
        &[
            "uninstall-removed",
            "uninstall-refused",
            "uninstall-observe-failed",
            "uninstall-refused-contents",
            "uninstall-keep-unverified",
        ],
    );
}

#[test]
fn the_scan_fails_on_a_line_that_carries_a_planted_value_and_the_capture_sees_a_line() {
    let _turn = turn();
    log::info!("steambridge_update: appId 1000299 starting delta");
    log::warn!("steambridge_verify: appId 1000299 failed: {JOB_ERROR}");
    let lines = records();
    assert_eq!(lines.len(), 2, "the capture saw both lines: {lines:?}");

    let clean = vec!["INFO steambridge_update: appId 1000299 starting delta".to_string()];
    assert_eq!(first_leak(&clean), None);
    let (secret, line) = first_leak(&lines).expect("a line with a planted value trips the scan");
    assert_eq!(secret, "secretjoberr7f3a");
    assert!(line.contains(JOB_ERROR), "{line}");
    // A marker in a different case, a path and a title all trip it too.
    for planted in [
        "steambridge_update: appId 1 /secrethome7f3a/Library",
        "steambridge_update: /Users/someone/Library",
        "steambridge_uninstall: removed for 1 (SECRETTITLE7f3a Deluxe Edition)",
    ] {
        assert!(first_leak(&[planted.to_string()]).is_some(), "{planted}");
    }
}
