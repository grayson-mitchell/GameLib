//! 97.3-06: the production head graph runs once, end to end, from a plain thread (T-97.3-14, T-97.3-16).
//!
//! A `HeadCtx` over the `Prod*` ports in a temp HOME runs one Play of an app that has no install: the head reaches its exe
//! resolve, finds nothing and refuses, so no child is spawned and nothing leaves the temp HOME. What it proves is that the
//! production composition runs on the session runtime without a panic (RESEARCH Pitfall 4), logs its fixed start line
//! (app id, no path), and that the three refusals of `bridge_play` hold.
//!
//! One test binary, so the `log` capture and the one installed head are this process's own.
#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steambridge::bottle::{BottleCtx, BottleFacts};
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::ports::{ProdRunTool, RunToolPort};
use gamelib_steambridge::drm::ports::{ProdBottleProc, ProdDepotSelect, ProdWineReg};
use gamelib_steambridge::drm::seam::{ProdDrmLaunchPorts, ProdDrmSeam, ProdDrmSeamParts};
use gamelib_steambridge::drm::steps::{ProdDrmParts, ProdDrmSteps};
use gamelib_steambridge::head::prod::{
    HeadNoticeHost, HostEffects, ProdConnectivity, ProdEnginePorts, ProdHeadOps, ProdKnownFixPorts,
    ProdNoticePorts, ProdSettingsSource,
};
use gamelib_steambridge::head::run::{
    bridge_play, bridge_play_with, HeadCtx, HeadOptions, HeadOutcome, InFlight,
};
use gamelib_steambridge::head::settings::{RunnerEntry, RunnerKind, RunnerRegistry};
use gamelib_steambridge::head::{
    bottle_facts_with, install, runner_for_with, SHUTTING_DOWN, WRONG_THREAD,
};
use gamelib_steambridge::install::ports::FixReporter;
use gamelib_steambridge::maintenance::ports::Copies;
use gamelib_steambridge::overlay::prepare::{OverlayContext, OverlayEnv};
use gamelib_steambridge::overlay::seam::{ProdOverlaySeam, ProdOverlaySeamParts};
use gamelib_steambridge::overlay::steps::{
    OverlayStepsParts, ProdOverlayStatePort, ProdOverlaySteps,
};
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, BridgePaths, BridgeStore};
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm};
use gamelib_store::host::StoreHost;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Map, Value};

const APP_ID: &str = "206060";

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {}", record.level(), record.args());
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

struct Quiet;
impl Frontend for Quiet {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

struct NoStore;
impl BridgeStore for NoStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Ok(false)
    }
}

struct NoCm;
impl InstallCm for NoCm {
    fn acquire(&self, _: &str, _: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _: &str) -> Option<u32> {
        None
    }
    fn release(&self, _: u32) {}
    fn licenses(&self, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn product_info(
        &self,
        _: u32,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn manifest_request_code(
        &self,
        _: u32,
        _: u32,
        _: u32,
        _: String,
        _: String,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn anon_product_info(
        &self,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn ensure_client_ready(&self, _: &str) -> Value {
        json!({ "status": "needs-install", "ready": false })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

/// The bottle ops' engine: every op is down, so nothing is spawned.
struct DownEngine;
impl BridgeEngine for DownEngine {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("down".to_string())
    }
}

struct EnglishCopies;
impl Copies for EnglishCopies {
    fn t(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn t_unescaped(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
}

struct NoFixes;
impl FixReporter for NoFixes {
    fn report_ceg(&self, _: &str) {}
}

fn engine_in(root: &Path) -> Arc<EngineCtx> {
    Arc::new(EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Mac,
        EnginePaths {
            tools_path: root.join("tools"),
            user_data: root.join("app"),
            app_folder: root.join("app"),
            user_home: root.join("home"),
            temp: root.join("tmp"),
        },
        Shutdown::new(),
    ))
}

/// The production head over a temp profile: every port the shell will fill at 97.3-07, over `shutdown`.
fn production_head(root: &Path, shutdown: Shutdown) -> Arc<HeadCtx> {
    let home = root.join("home");
    let app_folder = root.join("app");
    std::fs::create_dir_all(&home).expect("make the home");
    std::fs::create_dir_all(&app_folder).expect("make the app folder");
    let engine = engine_in(root);
    let provide = {
        let engine = Arc::clone(&engine);
        move || Some(Arc::clone(&engine))
    };
    let bridge = BridgeCtx {
        store: Arc::new(NoStore),
        paths: BridgePaths {
            user_home: home.clone(),
            built_shim86: root.join("built/steam_api.dll"),
            built_shim64: root.join("built/steam_api64.dll"),
        },
        scans: Arc::new(InProcessScans),
        cm: Arc::new(NoCm),
        shutdown: shutdown.clone(),
    };
    let frontend: Arc<dyn Frontend> = Arc::new(Quiet);
    let runners = Arc::new(RunnerRegistry::new());
    let session = Arc::new(
        SessionCtx::new(shutdown.clone())
            .with_frontend(Arc::clone(&frontend))
            .with_user_home(home.clone())
            .with_app_folder(app_folder.clone()),
    );
    let host = Arc::new(HeadNoticeHost::new(HostEffects {
        toast: Box::new(|_, _| {}),
        raise_main_window: Box::new(|| {}),
        raise_for_in_app_dialog: Box::new(|| {}),
        library_title: Box::new(|_| String::new()),
        next_notice_seq: Box::new(|| Ok(json!(1))),
        start_ack_timer: Arc::new(|_| {}),
    }));
    let notices = Arc::new(ProdNoticePorts::new(
        Arc::new(EnglishCopies),
        Arc::clone(&frontend),
        host,
    ));
    let known_fix = KnownFixCtx::new(Arc::clone(&engine), None, "https://relay.test", "0.0.0");
    let known_fix_for_ports = Arc::new(known_fix.clone());
    let known_fix_ports = Arc::new(ProdKnownFixPorts::new(
        move || Some(Arc::clone(&known_fix_for_ports)),
        Arc::new(InProcessScans),
        Arc::clone(&frontend),
    ));
    let engine_ports = Arc::new(ProdEnginePorts::new(provide.clone(), Arc::new(NoStore)));
    let settings = Arc::new(ProdSettingsSource::new(
        provide.clone(),
        SettingsFacts::default,
    ));
    let bottle = BottleCtx::new(Arc::new(DownEngine), home.clone(), shutdown.clone());
    let overlay: Arc<ProdOverlaySeam> = Arc::new(ProdOverlaySeam::new(ProdOverlaySeamParts {
        context: OverlayContext {
            platform: "linux".to_string(),
            app_folder: app_folder.clone(),
            user_home: home.clone(),
            shim: root.join("built/overlay_shim.dylib"),
            input_dylib: root.join("built/overlay_input.dylib"),
            probe_dylib: root.join("built/overlay_input_probe.dylib"),
            env: OverlayEnv::default(),
        },
        steps: Arc::new(ProdOverlaySteps::new(OverlayStepsParts {
            engine: Arc::clone(&engine),
            known_fix: Arc::new(known_fix),
            settings: settings.clone(),
            runners: Arc::clone(&runners),
            bottle: bottle.clone(),
        })),
        state: Arc::new(ProdOverlayStatePort::new(Arc::clone(&engine))),
        notices: notices.clone(),
        settings: settings.clone(),
        runners: Arc::clone(&runners),
        tools: Arc::new(ProdRunTool::new(Arc::clone(&engine))),
        flights: Arc::new(RunnerFlights::new()),
        shutdown: shutdown.clone(),
        clock_ms: Arc::new(|| 0),
        partial_suffix: None,
    }));
    let tools: Arc<dyn RunToolPort> = Arc::new(ProdRunTool::new(Arc::clone(&engine)));
    let drm_steps = ProdDrmSteps::new(ProdDrmParts::over_engine(
        Arc::clone(&engine),
        Arc::new(ProdWineReg::new(
            || None,
            WineHost::default,
            shutdown.clone(),
        )),
        Arc::new(ProdBottleProc::new(
            tools,
            bottle.clone(),
            BottleFacts::default,
        )),
        Arc::new(ProdDepotSelect::new(|| None, shutdown.clone())),
        bottle,
        BottleFacts::default,
        settings.clone(),
        home.clone(),
        shutdown.clone(),
    ));
    let drm = Arc::new(ProdDrmSeam::new(ProdDrmSeamParts {
        steps: Arc::new(drm_steps),
        engine: engine_ports.clone(),
        settings: settings.clone(),
        notices: notices.clone(),
        runners: Arc::clone(&runners),
        launch: Arc::new(ProdDrmLaunchPorts::new(home.clone())),
        shutdown: shutdown.clone(),
        overlay: overlay.clone(),
    }));
    let ops = Arc::new(ProdHeadOps::new(
        bridge.clone(),
        session,
        provide.clone(),
        Arc::clone(&runners),
        Arc::new(NoFixes),
        Arc::new(Vec::new),
    ));
    Arc::new(HeadCtx {
        ops,
        engine: engine_ports,
        settings,
        notices,
        connectivity: Arc::new(ProdConnectivity::new(provide)),
        known_fix_ports,
        known_fix: KnownFixCtx::new(engine, None, "https://relay.test", "0.0.0"),
        bridge,
        runners,
        drm,
        overlay,
        app_folder,
        in_flight: InFlight::new(),
    })
}

#[test]
fn the_head_over_the_production_ports_runs_one_play_from_a_plain_thread_and_ends_cleanly() {
    install_logger();
    // Before install: not ready.
    assert_eq!(
        bridge_play(APP_ID, HeadOptions::default()),
        Err("steambridge:not-ready".to_string())
    );

    let dir = tempfile::tempdir().expect("a temp profile");
    let shutdown = Shutdown::new();
    let ctx = production_head(dir.path(), shutdown.clone());
    assert!(install(Arc::clone(&ctx)));
    assert!(!install(Arc::clone(&ctx)), "the first install stays");

    // Inside a tokio runtime: refused, nothing spawned.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    runtime.block_on(async {
        assert_eq!(
            bridge_play(APP_ID, HeadOptions::default()),
            Err(WRONG_THREAD.to_string())
        );
    });
    assert!(ctx.in_flight.is_empty());
    let _ = std::mem::take(&mut *RECORDS.lock().unwrap_or_else(|e| e.into_inner()));

    // A plain thread, an app with no install: the head refuses without a child and the run ends.
    let outcome = bridge_play(APP_ID, HeadOptions::default()).expect("the head answers");
    assert_eq!(outcome, HeadOutcome::NotStarted);
    assert!(ctx.in_flight.is_empty(), "the app is released");

    // The start line names the app id and no path.
    let lines = std::mem::take(&mut *RECORDS.lock().unwrap_or_else(|e| e.into_inner()));
    let start = format!("bridge head [{APP_ID}]: start");
    assert!(
        lines.iter().any(|l| l.ends_with(&start)),
        "no start line in {lines:?}"
    );
    let root = dir.path().to_string_lossy().into_owned();
    let leaks: Vec<_> = lines.iter().filter(|l| l.contains(&root)).collect();
    assert!(
        leaks.is_empty(),
        "a line carries the profile path: {leaks:?}"
    );

    // After the quit: shutting down, and nothing runs.
    shutdown.drain(Duration::ZERO);
    assert_eq!(
        bridge_play_with(&ctx, APP_ID, HeadOptions::default()),
        Err(SHUTTING_DOWN.to_string())
    );
}

/// 97.3-11: the redist and bottle ops read a DRM runner from the head's own registry, not from a caller's facts.
#[test]
fn a_runner_registered_in_the_heads_registry_is_what_the_redist_and_bottle_ops_read() {
    let dir = tempfile::tempdir().expect("a temp profile");
    let ctx = production_head(dir.path(), Shutdown::new());
    assert!(runner_for_with(&ctx, APP_ID).is_none());
    assert_eq!(
        bottle_facts_with(&ctx, APP_ID)
            .expect("facts")
            .drm_runner_bin_dir,
        None
    );
    let entry = RunnerEntry {
        kind: RunnerKind::Drm,
        settings: serde_json::from_value(json!({
            "wineVersion": { "bin": "/r/bin/wine", "name": "runner", "type": "crossover",
                             "wineserver": "/r/bin/wineserver" },
            "wineCrossoverBottle": format!("GameLibSteamBridge-{APP_ID}"),
            "enviromentOptions": [],
        }))
        .expect("settings"),
    };
    assert!(ctx.runners.set(APP_ID, entry));
    let found = runner_for_with(&ctx, APP_ID).expect("the registered runner");
    assert_eq!(found.kind, RunnerKind::Drm);
    assert_eq!(
        bottle_facts_with(&ctx, APP_ID)
            .expect("facts")
            .drm_runner_bin_dir
            .as_deref(),
        Some("/r/bin")
    );
    ctx.runners.clear(APP_ID);
    assert!(runner_for_with(&ctx, APP_ID).is_none());
}
