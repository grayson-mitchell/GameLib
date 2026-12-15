//! The head's rig for the two 97-11 binaries (`shutdown_head.rs`, `head_log_hygiene.rs`): one `launch_head` case's scripted ports
//! assembled into a [`HeadCtx`] over a caller-supplied [`Shutdown`], the shape `golden_launch_head.rs` builds its own rig in.
//!
//! The golden's rig stays where it is (its helpers are private to that binary and it holds the replay to the recording); this one
//! only builds the context, so a test can drive `head::run` over it and look at what the head did.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_i18n::Catalog;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steambridge::head::ports::{DrmSeam, HeadOps, OverlaySeam, SettingsSource};
use gamelib_steambridge::head::run::{HeadCtx, InFlight};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::ports::BridgeCtx;
use gamelib_store::host::StoreHost;
use serde_json::{json, Value};

use crate::common::overlay_steps::seed_clone_tree;
use crate::common::{build_ctx, load_family, Case, FakeHome, Scripted, Step};
use crate::head_ports::{
    crossover_wine_fixture, engine_ctx, overlay_seam, wine_ok, OverlayRigParts, ReplayConnectivity,
    ReplayDrmSeam, ReplayEngine, ReplayHeadOps, ReplayKnownFixPorts, ReplayLog, ReplayNoticePorts,
    ReplaySettings,
};

pub const FAMILY: &str = "launch_head";

/// The tracer: one TCP Play from the gate to the launch op.
pub const TRACER: &str = "launch_head--tcp-plain-plays";

const TITLE: &str = "Launch Fixture";
const APP_FOLDER: &str = "Library/Application Support/GameLib";
const FIX_APP_FOLDER: &str = "Library/Application Support/GameLib/appData/GameLib";

/// The cases the verdict and the route answer before the head runs (`golden_launch_head.rs`'s `NO_HEAD`).
const NO_HEAD: [&str; 3] = [
    "launch_head--without-steam-fallback-hands-back-a-route",
    "launch_head--without-steam-once-does-not-qualify",
    "launch_head--without-steam-verdict-does-not-apply-uses-steam",
];

/// One case's head over its scripted ports.
pub struct Rig {
    pub home: FakeHome,
    pub scripted: Arc<Scripted>,
    pub ops: Arc<ReplayHeadOps>,
    pub notices: Arc<ReplayNoticePorts>,
    pub known: Arc<ReplayKnownFixPorts>,
    pub ctx: Arc<HeadCtx>,
    pub app_id: String,
    pub step: Step,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn recorded<'a>(entries: &'a [Value], channel: &str) -> Vec<&'a Value> {
    entries
        .iter()
        .filter(|e| e["channel"].as_str().unwrap_or_default() == channel)
        .collect()
}

/// What the recording held of the global settings and of CrossOver's wine (see `golden_launch_head.rs`).
fn recorded_settings_inputs(entries: &[Value]) -> (Value, Option<Value>) {
    let prepares = recorded(entries, "engine_bottle_prepare");
    let launches = recorded(entries, "steambridge_launch");
    let global = prepares
        .first()
        .map_or_else(|| json!({}), |p| p["args"][0]["fallbackSettings"].clone());
    let crossover = prepares
        .iter()
        .find_map(|p| p["args"][0].get("crossoverSettings"))
        .map(|s| s["wineVersion"].clone())
        .or_else(|| {
            launches.first().and_then(|launch| {
                let wine = &launch["args"][0]["redistSettings"]["wineVersion"];
                (wine["type"] == json!("crossover")).then(|| wine.clone())
            })
        })
        .or_else(|| (prepares.is_empty() && launches.is_empty()).then(crossover_wine_fixture));
    (global, crossover)
}

fn known_fix_ctx(home: &FakeHome, log: &Arc<ReplayLog>) -> KnownFixCtx {
    let root = home.path().to_path_buf();
    let app_folder = root.join(FIX_APP_FOLDER);
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Mac,
        EnginePaths {
            tools_path: app_folder.join("tools"),
            user_data: root
                .join("Library")
                .join("Application Support")
                .join("GameLib"),
            app_folder,
            user_home: root.clone(),
            temp: root.join("tmp"),
        },
        Shutdown::new(),
    )
    .with_log(log.clone());
    KnownFixCtx::new(
        Arc::new(engine),
        Some(repo_root().join("public").join("fixes")),
        "https://relay.test",
        "0.0.0",
    )
}

/// Every `launch_head` case the head runs (not the three the verdict and the route answer first).
pub fn head_cases() -> Vec<Case> {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    cases
        .into_iter()
        .filter(|c| !NO_HEAD.contains(&c.id.as_str()))
        .collect()
}

/// The case named `id`.
pub fn case_named(id: &str) -> Case {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("{id} is recorded"))
}

/// The without-Steam args of a recorded route step: what follows the head's own command part in the recorded launch.
pub fn without_steam_args(step: &Step) -> Option<Vec<String>> {
    if step.op() != "withoutSteamRoute" {
        return None;
    }
    let entries = step.rust();
    let args = recorded(&entries, "steambridge_launch")
        .first()
        .map(|launch| {
            launch["args"][0]["commandParts"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .skip(1)
                        .filter_map(|p| p.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        })
        .unwrap_or_default();
    Some(args)
}

/// What a DRM seam is built over (97.1-10): the pieces of one case's rig that the head itself holds.
pub struct SeamInputs<'a> {
    pub home: &'a FakeHome,
    pub scripted: &'a Arc<Scripted>,
    pub step: &'a Step,
    pub notices: &'a Arc<ReplayNoticePorts>,
    pub runners: &'a Arc<RunnerRegistry>,
    pub engine: &'a Arc<ReplayEngine>,
    pub settings: &'a Arc<ReplaySettings>,
    pub app_folder: &'a Path,
    /// The head's own overlay seam, which the DRM seam shares (97.2-06): one policy, one set of notices and paths.
    pub overlay: &'a Arc<dyn OverlaySeam>,
}

/// Assembles `case`'s head over `shutdown`: the context's `bridge.shutdown` is the one the caller passes.
pub fn rig(case: &Case, shutdown: Shutdown) -> Rig {
    rig_with(case, shutdown, |inputs| {
        Arc::new(ReplayDrmSeam::new(
            inputs.scripted.clone(),
            inputs.step.emits(),
            inputs.step.notifies(),
        ))
    })
}

/// [`rig`] with the DRM seam the caller builds over the case's own pieces.
pub fn rig_with(
    case: &Case,
    shutdown: Shutdown,
    make_drm: impl FnOnce(&SeamInputs<'_>) -> Arc<dyn DrmSeam>,
) -> Rig {
    let home = FakeHome::for_case(case);
    seed_clone_tree(case, &home);
    let scripted = Scripted::new(case, &home);
    let step = case.steps().remove(0);
    scripted.begin(&step);
    let entries = step.rust();
    let app_id = step.input()["appId"]
        .as_str()
        .unwrap_or("206060")
        .to_string();
    scripted.seed_metadata_entry(&app_id);
    while scripted.take_internal("steamlaunch_play").is_some() {}

    let app_folder = home.path().join(APP_FOLDER);
    let engine = engine_ctx(home.path());
    let (global, crossover) = recorded_settings_inputs(&entries);
    // An overlay-on recording names CrossOver's wine under the fake HOME, which a recording holds as `<HOME>`.
    let global = home.expand(&global);
    let crossover = crossover.map(|wine| home.expand(&wine));
    let runners = Arc::new(RunnerRegistry::new());
    let bridge = BridgeCtx {
        shutdown,
        ..build_ctx(&scripted, &home)
    };
    let ops = Arc::new(ReplayHeadOps::new(
        scripted.clone(),
        build_ctx(&scripted, &home),
        engine.clone(),
        runners.clone(),
        home.path().to_path_buf(),
        app_folder.clone(),
    ));
    let notices = Arc::new(
        ReplayNoticePorts::new(scripted.clone(), Catalog::default(), TITLE.to_string())
            .echoing_keys()
            .renderer_only(),
    );
    let known =
        Arc::new(ReplayKnownFixPorts::new(scripted.clone(), Box::new(wine_ok)).renderer_only());
    let log = ReplayLog::new();
    let offline = step.input()["offline"].as_bool().unwrap_or(false);
    let ops_dyn: Arc<dyn HeadOps> = ops.clone();
    let engine_ports = Arc::new(ReplayEngine::new(scripted.clone(), engine.clone()));
    let settings = Arc::new(ReplaySettings::new(engine.clone(), global, crossover));
    // An overlay-on case runs the production seam over the head's own ports (the golden's rig does the same).
    let settings_dyn: Arc<dyn SettingsSource> = settings.clone();
    let (overlay, _tool_recorder) = overlay_seam(
        case,
        &step,
        &home,
        &scripted,
        &app_folder,
        OverlayRigParts {
            engine: engine.clone(),
            settings: settings_dyn,
            runners: runners.clone(),
            notices: notices.clone(),
            known_fix: known_fix_ctx(&home, &log),
        },
    );
    let drm_dyn: Arc<dyn DrmSeam> = make_drm(&SeamInputs {
        home: &home,
        scripted: &scripted,
        step: &step,
        notices: &notices,
        runners: &runners,
        engine: &engine_ports,
        settings: &settings,
        app_folder: &app_folder,
        overlay: &overlay,
    });
    let ctx = Arc::new(HeadCtx {
        ops: ops_dyn,
        engine: engine_ports,
        settings,
        notices: notices.clone(),
        connectivity: Arc::new(ReplayConnectivity { offline }),
        known_fix_ports: known.clone(),
        known_fix: known_fix_ctx(&home, &log),
        bridge,
        runners,
        drm: drm_dyn,
        overlay,
        app_folder,
        in_flight: InFlight::new(),
    });
    Rig {
        home,
        scripted,
        ops,
        notices,
        known,
        ctx,
        app_id,
        step,
    }
}
