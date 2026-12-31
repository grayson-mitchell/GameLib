//! A TCP launch ends the runner the previous launch registered (97.3 review CR-01): the overlay clone outlives its session in
//! the head's runner registry, and a registered runner outranks the engine selection and the stock settings. Every arm that
//! registers no runner of its own must therefore launch on what the settings compose without the clone, and still end the
//! clone's wineserver.
//!
//! The recorded replays cannot see this: they begin with an empty registry. Here the registry is seeded with a stale overlay
//! entry and the head runs over the production overlay seam; the assertions are on the settings that seam answers, which are
//! what the rest of the head launches with.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::any::Any;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::overlay_steps::{Recorder, ScriptedTools};
use common::Scripted;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::head::ports::{
    DrmOverlayRequest, EnginePorts, EnsureOutcome, OverlayMergeRequest, OverlayMerged, OverlaySeam,
    PinFacts, SettingsSource, TcpOverlay, TcpOverlayRequest,
};
use gamelib_steambridge::head::run::{run, HeadOptions};
use gamelib_steambridge::head::settings::{
    bridge_bottle_settings, RunnerEntry, RunnerKind, RunnerRegistry,
};
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::prepare::{OverlayContext, OverlayEnv};
use gamelib_steambridge::overlay::seam::{ProdOverlaySeam, ProdOverlaySeamParts};
use gamelib_steambridge::overlay::steps::{OverlayStatePort, OverlaySteps, PushRefused};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::Value;

const CLONE_WINE: &str = "/stale-runner/CrossOver/bin/wine";
const CLONE_BIN_DIR: &str = "/stale-runner/CrossOver/bin";
const ENGINE_WINE: &str = "/fallback-engine/bin/wine";

/// The bin directory of each wineserver end, `None` for the stock one.
type Ended = Arc<Mutex<Vec<Option<PathBuf>>>>;

/// The recorded engine ports, except that the bottle prepare is answered for the recorded request: with a runner still
/// registered during the engine choice (as in the TypeScript's order), the request's `crossoverSettings` name the clone,
/// which the recording's empty registry never did.
struct SeededEngine {
    inner: Arc<dyn EnginePorts>,
    scripted: Arc<Scripted>,
}

impl EnginePorts for SeededEngine {
    fn stored_override(&self, app_id: &str) -> Value {
        self.inner.stored_override(app_id)
    }
    fn wine_bin_hints(&self) -> Vec<String> {
        self.inner.wine_bin_hints()
    }
    fn monitor_phase(&self, app_id: &str) -> BoxFuture<Option<String>> {
        self.inner.monitor_phase(app_id)
    }
    fn is_crossover_missing(&self, hints: Vec<String>) -> BoxFuture<Result<bool, String>> {
        self.inner.is_crossover_missing(hints)
    }
    fn pin_facts(&self, bottle: &str) -> PinFacts {
        self.inner.pin_facts(bottle)
    }
    fn decide_launch(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        self.inner.decide_launch(request)
    }
    fn ensure_pinned_engine(&self, pin_id: &str, app_id: &str) -> BoxFuture<EnsureOutcome> {
        self.inner.ensure_pinned_engine(pin_id, app_id)
    }
    fn path_exists(&self, path: &str) -> bool {
        self.inner.path_exists(path)
    }
    fn register_selection(&self, app_id: &str, selection: &EngineSelection) {
        self.inner.register_selection(app_id, selection)
    }
    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        let recorded = self
            .scripted
            .next_args()
            .and_then(|args| args.get(0).cloned())
            .unwrap_or(request);
        self.inner.prepare_bottle(recorded)
    }
    fn restore_pin_id(&self, bottle: &str) -> String {
        self.inner.restore_pin_id(bottle)
    }
    fn record_decision(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        self.inner.record_decision(request)
    }
    fn state_facts(&self, app_id: &str) -> Value {
        self.inner.state_facts(app_id)
    }
    fn clear_selection(&self, app_id: &str) -> BoxFuture<Result<(), String>> {
        self.inner.clear_selection(app_id)
    }
    fn reconcile_marker(&self, bottle: &str) -> BoxFuture<Result<Value, String>> {
        self.inner.reconcile_marker(bottle)
    }
    fn hold_page_probes(&self, bottle: &str) -> BoxFuture<Box<dyn Any + Send>> {
        self.inner.hold_page_probes(bottle)
    }
    fn preflight_crossover(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        self.inner.preflight_crossover(request)
    }
}

/// The recorded settings, with a non-CrossOver engine selected for the title when `engine` is set.
struct Selected {
    inner: Arc<dyn SettingsSource>,
    engine: Option<NonCrossoverEngine>,
}

impl SettingsSource for Selected {
    fn global_settings(&self) -> Value {
        self.inner.global_settings()
    }
    fn crossover_wine(&self, label: &str) -> Option<Value> {
        self.inner.crossover_wine(label)
    }
    fn engine_selection(&self, app_id: &str) -> Option<NonCrossoverEngine> {
        self.engine
            .clone()
            .or_else(|| self.inner.engine_selection(app_id))
    }
    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value {
        self.inner.fallback_settings(bottle, engine, base)
    }
}

/// The overlay preparation's reads over the head's own registry; the wineserver ends are recorded by their bin directory.
struct Steps {
    settings: Arc<dyn SettingsSource>,
    runners: Arc<RunnerRegistry>,
    ended: Ended,
}

impl OverlaySteps for Steps {
    fn stored_override(&self, _app_id: &str) -> Result<Option<Value>, &'static str> {
        Ok(None)
    }
    fn known_fix_overlay_off(&self, _app_id: &str) -> Result<bool, &'static str> {
        Ok(false)
    }
    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>> {
        Box::pin(async { None })
    }
    fn bridge_bottle_settings(&self, app_id: &str) -> Result<GameSettingsView, &'static str> {
        bridge_bottle_settings(&*self.settings, &self.runners, app_id)
    }
    fn end_session_with(
        &self,
        _app_id: String,
        _bottle: Option<String>,
        _facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        _timeout_ms: u64,
    ) -> BoxFuture<()> {
        self.ended.lock().unwrap().push(runner_bin_dir);
        Box::pin(async {})
    }
}

struct State;

impl OverlayStatePort for State {
    fn publish_overlay_notice(
        &self,
        _app_id: String,
        _step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Ok(true) })
    }
    fn publish_overlay_exit_notice(&self, _app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Ok(true) })
    }
}

/// The production seam, with what its TCP preparation answered kept.
struct Watched {
    inner: ProdOverlaySeam,
    answers: Arc<Mutex<Vec<String>>>,
}

impl OverlaySeam for Watched {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        let answers = Arc::clone(&self.answers);
        let prepared = self.inner.prepare_tcp(request);
        Box::pin(async move {
            let answer = prepared.await;
            answers
                .lock()
                .unwrap()
                .push(answer.settings.wine_version.bin.clone());
            answer
        })
    }
    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        self.inner.merge_for_launch(request)
    }
    fn prepare_drm_tokens(&self, request: DrmOverlayRequest) -> BoxFuture<Vec<String>> {
        self.inner.prepare_drm_tokens(request)
    }
}

struct Seen {
    /// The wine the TCP preparation answered: what the launch runs on.
    wine: String,
    /// The bin directories of the wineservers the preparation ended (`None`: the stock one).
    ended: Vec<Option<PathBuf>>,
    /// Whether a runner is still registered for the app.
    registered: bool,
}

/// One Play of the tracer title with the previous launch's overlay clone still registered. `platform` is the overlay's
/// (anything but `darwin` is the policy's off); the overlay's dylibs do not exist, so an overlay that is on fails to prepare.
fn play(platform: &str, engine: Option<NonCrossoverEngine>, opts: HeadOptions) -> Seen {
    let case = head_rig::case_named(head_rig::TRACER);
    let mut rig = head_rig::rig(&case, Shutdown::new());
    let answers: Arc<Mutex<Vec<String>>> = Arc::default();
    let ended: Ended = Arc::default();
    let home = rig.home.path().to_path_buf();
    let tools = ScriptedTools::new(Recorder::new(), &[], &rig.home);
    let scripted = Arc::clone(&rig.scripted);
    let notices = rig.notices.clone();
    let ctx = Arc::get_mut(&mut rig.ctx).expect("the rig's context is not shared yet");

    let mut clone_settings =
        bridge_bottle_settings(&*ctx.settings, &RunnerRegistry::new(), &rig.app_id)
            .expect("the tracer's stock settings");
    clone_settings.wine_version.bin = CLONE_WINE.to_string();
    clone_settings.wine_version.wineserver = Some(format!("{CLONE_BIN_DIR}/wineserver"));
    assert!(ctx.runners.set(
        &rig.app_id,
        RunnerEntry {
            kind: RunnerKind::Overlay,
            settings: clone_settings,
        }
    ));

    let settings: Arc<dyn SettingsSource> = Arc::new(Selected {
        inner: Arc::clone(&ctx.settings),
        engine,
    });
    ctx.settings = Arc::clone(&settings);
    ctx.engine = Arc::new(SeededEngine {
        inner: Arc::clone(&ctx.engine),
        scripted,
    });
    let seam = ProdOverlaySeam::new(ProdOverlaySeamParts {
        context: OverlayContext {
            platform: platform.to_string(),
            app_folder: ctx.app_folder.clone(),
            user_home: home.clone(),
            shim: home.join("absent/overlay_shim.dylib"),
            input_dylib: home.join("absent/overlay_input.dylib"),
            probe_dylib: home.join("absent/overlay_input_probe.dylib"),
            env: OverlayEnv::default(),
        },
        steps: Arc::new(Steps {
            settings: Arc::clone(&settings),
            runners: Arc::clone(&ctx.runners),
            ended: Arc::clone(&ended),
        }),
        state: Arc::new(State),
        notices,
        settings,
        runners: Arc::clone(&ctx.runners),
        tools,
        flights: Arc::default(),
        shutdown: Shutdown::new(),
        clock_ms: Arc::new(|| common::BASE_MS),
        partial_suffix: None,
    });
    ctx.overlay = Arc::new(Watched {
        inner: seam,
        answers: Arc::clone(&answers),
    });

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    runtime.block_on(run(&rig.ctx, &rig.app_id, opts));

    let answers = answers.lock().unwrap().clone();
    assert_eq!(answers.len(), 1, "the TCP preparation was reached once");
    let ended = ended.lock().unwrap().clone();
    Seen {
        wine: answers[0].clone(),
        ended,
        registered: rig.ctx.runners.get(&rig.app_id).is_some(),
    }
}

fn assert_left_the_clone(seen: &Seen) {
    assert_ne!(
        seen.wine, CLONE_WINE,
        "the launch kept the previous launch's clone"
    );
    assert!(
        !seen.registered,
        "the previous launch's clone is registered"
    );
    assert!(
        seen.ended.contains(&Some(PathBuf::from(CLONE_BIN_DIR))),
        "the clone's wineserver was not ended: {:?}",
        seen.ended
    );
}

#[test]
fn a_launch_with_the_overlay_off_leaves_the_previous_clone() {
    assert_left_the_clone(&play("linux", None, HeadOptions::default()));
}

#[test]
fn a_launch_without_steam_leaves_the_previous_clone() {
    let opts = HeadOptions {
        without_steam: Some(Vec::new()),
        ..HeadOptions::default()
    };
    assert_left_the_clone(&play("darwin", None, opts));
}

#[test]
fn an_overlay_preparation_that_fails_leaves_the_previous_clone() {
    assert_left_the_clone(&play("darwin", None, HeadOptions::default()));
}

#[test]
fn a_fallback_engine_selection_runs_on_the_engine_not_the_previous_clone() {
    let engine = NonCrossoverEngine {
        wine_bin: ENGINE_WINE.into(),
        wineserver_bin: "/fallback-engine/bin/wineserver".into(),
        label: "Fallback".into(),
        version: "1".into(),
        dxvk: None,
    };
    let seen = play("darwin", Some(engine), HeadOptions::default());
    assert_left_the_clone(&seen);
    assert_eq!(seen.wine, ENGINE_WINE);
}
