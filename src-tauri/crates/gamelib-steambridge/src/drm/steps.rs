//! The sub-steps of the DRM setup, as one port (`DrmSetupOverrides` of `drmLaunchSetup.ts`, Phase 97.1-09).
//!
//! [`DrmSteps`] has one method per dep the TypeScript let a caller override: the Mac Steam check, the CrossOver allowlist, the
//! component, the runner, the Valve client, the bottle settings, the two wineserver ends and the stage. The orchestrator
//! ([`super::setup`]) is written against the port, so its order and its failure arms are replayed over scripted answers
//! (`golden_drm_setup`), each of which the 97.1-04 to 97.1-08 families already pinned. [`ProdDrmSteps`] is the production
//! filling: it composes those modules over their production ports and owns the per-process state the TypeScript kept per
//! boot (the runner, component and Valve client single-flight tables).
//!
//! **Futures borrow.** A step's future is a [`StepFuture`], which may borrow the caller's arguments and callbacks (the
//! progress callback of a download is the orchestrator's own, not a `'static` one).
//!
//! **Fixed words.** Every failure a step answers is the module's own step error, whose cause is already a fixed word or a
//! fixed shape (T-28-04); nothing here adds a path or a URL.
//!
//! **Quit.** The setup that calls [`ProdDrmSteps`] holds a `steambridge-drm` registrant for its whole duration and races
//! the shutdown token through every call. A wineserver end runs on a thread that outlives a dropped call, so that thread
//! holds a `steambridge-drm` registrant of its own, and none starts once the quit began (WR-03).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::component::{
    ensure_component, ComponentCtx, ComponentFetch, ComponentFlights, ComponentReady,
    ProdComponentFetch,
};
use super::mac_steam::{MacSteamProbe, ProdMacSteamProbe};
use super::mode::DrmStepError;
use super::paths::build_drm_paths;
use super::ports::{BottleProcPort, DepotSelectPort, WineRegPort, PORT_REGISTRANT};
use super::setup::MAC_STEAM_PROBE_TIMEOUT_MS;
use super::stage::{stage_drm_bottle, StageAnswer, StageCtx, StageInput};
use super::valve_client::{ensure_valve_client, ValveClientFlights, ValveClientReady, ValveNet};
use super::valve_net::ProdValveNet;
use crate::bottle::stop::end_session_with_off_runtime;
use crate::bottle::{BottleCtx, BottleFacts};
use crate::clone::build::{ensure_runner, runner_input, system_clock_ms, CloneOutcome};
use crate::clone::detect::{
    detect_crossover, resolve_crossover_root, CrossoverAllowed, DetectInput, DetectRefusal,
};
use crate::clone::flights::RunnerFlights;
use crate::clone::ports::{ProdRunTool, RunToolPort};
use crate::clone::runner_settings::{
    drm_runner_wine_installation, DrmBridgeRunner, BAD_RUNNER, SETTINGS_UNREADABLE,
};
use crate::clone::verify::RunnerReady;
use crate::clone::{CloneCtx, Policy};
use crate::head::ports::SettingsSource;
use crate::head::settings::{stock_bridge_bottle_settings, RunnerEntry, RunnerKind};

/// A step's future: it may borrow what the caller lends it.
pub type StepFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A progress callback a slow step calls once, when its slow part starts (`onFetchStart`, `onCloneStart`).
pub type OnStart<'a> = &'a (dyn Fn() + Send + Sync);

/// The settings a DRM launch's wine spawns run under: the plain settings value (what the stage's `reg add` is handed and what
/// the launch is given) and the entry the runner registry holds.
#[derive(Debug, Clone)]
pub struct DrmBottleSettings {
    pub value: Value,
    pub entry: RunnerEntry,
}

/// The DRM setup's sub-steps.
pub trait DrmSteps: Send + Sync {
    /// Step 1: whether Mac Steam runs (`isMacSteamRunning`). `Err` is a fixed word.
    fn mac_steam_running(&self) -> StepFuture<'_, Result<bool, &'static str>>;

    /// Step 2: the installed CrossOver, as the DRM allowlist admits it (`detectCrossover`).
    fn detect_crossover<'a>(
        &'a self,
        app_folder: &'a Path,
    ) -> StepFuture<'a, Result<CrossoverAllowed, DetectRefusal>>;

    /// Step 3: the verified `lsteamclient` component for `crossover_build` (`ensureComponent`). `on_fetch_start` is called
    /// once, just before the archive is fetched, never for a cache hit.
    fn ensure_component<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover_build: &'a str,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ComponentReady, DrmStepError>>;

    /// Step 4: the patched CrossOver clone (`ensureRunner`, the DRM policy). `on_clone_start` is called once, when the
    /// clone's `cp` is about to start.
    fn ensure_runner<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover: &'a CrossoverAllowed,
        component_dir: &'a Path,
        on_clone_start: OnStart<'a>,
        token: &'a CancellationToken,
    ) -> StepFuture<'a, CloneOutcome>;

    /// Step 5: the genuine Valve client files (`ensureValveClient`).
    fn ensure_valve_client<'a>(
        &'a self,
        app_folder: &'a Path,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ValveClientReady, DrmStepError>>;

    /// Step 6, first half: the settings of `runner` for the app's own bridge bottle (`buildBottleSettings`). `Err` is a
    /// fixed word.
    fn build_bottle_settings(
        &self,
        app_id: &str,
        runner: &RunnerReady,
    ) -> Result<DrmBottleSettings, &'static str>;

    /// The app's own bottle directory under the user's CrossOver bottles.
    fn bottle_dir(&self, bottle_name: &str) -> PathBuf;

    /// The `defaultSteamPath` setting the stage's depot select of a missing original reads.
    fn default_steam_path(&self) -> Option<String>;

    /// Step 6, second half: stages the bottle (`stageBottle`).
    fn stage_bottle<'a>(
        &'a self,
        input: &'a StageInput,
        cancel: &'a CancellationToken,
    ) -> StepFuture<'a, StageAnswer>;

    /// Ends the wineserver of the runner that was registered for the app: `runner_bin_dir` is that runner's `bin`
    /// directory (`endBottleSession`, the registry dispatch of the TypeScript). Runs on a runner change only.
    fn end_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        runner_bin_dir: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool>;

    /// Ends the bottle's STOCK CrossOver wineserver, the one the engine pre-flight's `wine --demo-status` probe boots on
    /// every launch (`endStockBottleSession`).
    fn end_stock_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool>;
}

/// What [`ProdDrmSteps`] is built from. The ports the shell already builds are handed in; the single-flight tables are fresh
/// (one per process: the TypeScript's per-boot state).
pub struct ProdDrmParts {
    /// The engine's context: the CrossOver locator, and the tool runner and the component fetch built over it.
    pub engine: Arc<EngineCtx>,
    /// The five tools, through one port.
    pub tools: Arc<dyn RunToolPort>,
    /// The component archive's network.
    pub component_fetch: Arc<dyn ComponentFetch>,
    /// The Valve client's network.
    pub valve_net: Arc<dyn ValveNet>,
    /// The stage's wine `reg add`.
    pub wine: Arc<dyn WineRegPort>,
    /// The stage's bottle processes and session end.
    pub procs: Arc<dyn BottleProcPort>,
    /// The stage's depot select of a missing original.
    pub depot: Arc<dyn DepotSelectPort>,
    /// The bottle ops' context (the engine's string ops).
    pub bottle: BottleCtx,
    /// The bottle facts a session end reads, fresh at each call.
    pub facts: Arc<dyn Fn() -> BottleFacts + Send + Sync>,
    /// The global settings and CrossOver's wine, which the bottle settings are composed from.
    pub settings: Arc<dyn SettingsSource>,
    /// The Mac Steam probe.
    pub probe: Arc<dyn MacSteamProbe>,
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// The shutdown registry the stage and the Valve client register with (production: `shutdown::global()`).
    pub shutdown: Shutdown,
    /// Whether the host is macOS (the allowlist is macOS only).
    pub is_mac: bool,
}

impl ProdDrmParts {
    /// The production ports over `engine`: the tool runner, the component fetch, the Valve net and the Mac Steam probe are
    /// built here; the stage's three ports, the bottle context, its facts and the settings source come from the shell.
    #[allow(clippy::too_many_arguments)]
    pub fn over_engine(
        engine: Arc<EngineCtx>,
        wine: Arc<dyn WineRegPort>,
        procs: Arc<dyn BottleProcPort>,
        depot: Arc<dyn DepotSelectPort>,
        bottle: BottleCtx,
        facts: impl Fn() -> BottleFacts + Send + Sync + 'static,
        settings: Arc<dyn SettingsSource>,
        user_home: PathBuf,
        shutdown: Shutdown,
    ) -> ProdDrmParts {
        ProdDrmParts {
            tools: Arc::new(ProdRunTool::new(Arc::clone(&engine))),
            component_fetch: Arc::new(ProdComponentFetch::new(Arc::clone(&engine))),
            valve_net: Arc::new(ProdValveNet::with_shutdown(shutdown.clone())),
            probe: Arc::new(ProdMacSteamProbe::new()),
            is_mac: cfg!(target_os = "macos"),
            engine,
            wine,
            procs,
            depot,
            bottle,
            facts: Arc::new(facts),
            settings,
            user_home,
            shutdown,
        }
    }
}

/// The production [`DrmSteps`]. One per process: its flight tables are the per-boot state, so a second instance shares no
/// pending work with the first. 97.1-10's seam and 97.1-11's op build it once and hand it to [`super::setup`].
pub struct ProdDrmSteps {
    parts: ProdDrmParts,
    runner_flights: RunnerFlights,
    component_flights: ComponentFlights,
    valve_flights: ValveClientFlights,
}

impl ProdDrmSteps {
    pub fn new(parts: ProdDrmParts) -> ProdDrmSteps {
        ProdDrmSteps {
            parts,
            runner_flights: RunnerFlights::default(),
            component_flights: ComponentFlights::new(),
            valve_flights: ValveClientFlights::new(),
        }
    }

    /// A wineserver end on a plain thread (`wineserver -k` and the reap are blocking engine work, which the engine refuses
    /// on a thread with a runtime entered: see [`end_session_with_off_runtime`]).
    fn end_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        runner_bin_dir: Option<&'a str>,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool> {
        let bottle = self.parts.bottle.clone();
        let facts = (self.parts.facts)();
        let app_id = app_id.to_string();
        let bottle_name = bottle_name.to_string();
        let runner_bin_dir = runner_bin_dir.map(str::to_string);
        let shutdown = self.parts.shutdown.clone();
        Box::pin(async move {
            let registrant = shutdown.register(PORT_REGISTRANT);
            if shutdown.token().is_cancelled() {
                return false;
            }
            // The bound stays: every engine op ends at once when the shutdown token fires, so at a quit the thread and its
            // registrant go within milliseconds.
            end_session_with_off_runtime(
                bottle,
                app_id,
                Some(bottle_name),
                facts,
                runner_bin_dir,
                timeout_ms,
                Some(registrant),
            )
            .await
        })
    }
}

impl DrmSteps for ProdDrmSteps {
    fn mac_steam_running(&self) -> StepFuture<'_, Result<bool, &'static str>> {
        self.parts
            .probe
            .is_running(Duration::from_millis(MAC_STEAM_PROBE_TIMEOUT_MS))
    }

    fn detect_crossover<'a>(
        &'a self,
        app_folder: &'a Path,
    ) -> StepFuture<'a, Result<CrossoverAllowed, DetectRefusal>> {
        Box::pin(async move {
            let bin_dir = resolve_crossover_root(&self.parts.engine).await;
            detect_crossover(
                &*self.parts.tools,
                Policy::Drm,
                DetectInput {
                    bin_dir: bin_dir.as_deref(),
                    app_folder: Some(app_folder),
                    is_mac: self.parts.is_mac,
                },
            )
            .await
        })
    }

    fn ensure_component<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover_build: &'a str,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ComponentReady, DrmStepError>> {
        Box::pin(async move {
            let Some(paths) = build_drm_paths(app_folder) else {
                return Err(super::mode::drm_step_error(
                    super::mode::DrmStep::ComponentMissing,
                    "invalid app folder",
                ));
            };
            let mut ctx = ComponentCtx::new(
                &*self.parts.component_fetch,
                &*self.parts.tools,
                &self.component_flights,
                &self.parts.shutdown,
            );
            ctx.on_fetch_start = Some(on_fetch_start);
            ensure_component(&ctx, crossover_build, &paths).await
        })
    }

    fn ensure_runner<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover: &'a CrossoverAllowed,
        component_dir: &'a Path,
        on_clone_start: OnStart<'a>,
        token: &'a CancellationToken,
    ) -> StepFuture<'a, CloneOutcome> {
        Box::pin(async move {
            let input = match runner_input(
                Policy::Drm,
                app_folder,
                crossover.clone(),
                Some(component_dir.to_path_buf()),
            ) {
                Ok(input) => input,
                Err(outcome) => return outcome,
            };
            let mut ctx = CloneCtx::new(
                &*self.parts.tools,
                &self.runner_flights,
                token,
                &system_clock_ms,
            );
            ctx.on_clone_start = Some(on_clone_start);
            ensure_runner(&ctx, Policy::Drm, &input).await
        })
    }

    fn ensure_valve_client<'a>(
        &'a self,
        app_folder: &'a Path,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ValveClientReady, DrmStepError>> {
        Box::pin(async move {
            // A cache hit makes no network call and never reports a start: the callback is the net's first use.
            let net = StartedNet {
                inner: &*self.parts.valve_net,
                on_start: on_fetch_start,
                started: std::sync::atomic::AtomicBool::new(false),
            };
            ensure_valve_client(&net, &self.valve_flights, app_folder).await
        })
    }

    fn build_bottle_settings(
        &self,
        app_id: &str,
        runner: &RunnerReady,
    ) -> Result<DrmBottleSettings, &'static str> {
        let drm_runner = DrmBridgeRunner::from(runner);
        let wine = drm_runner_wine_installation(&drm_runner, RunnerKind::Drm).ok_or(BAD_RUNNER)?;
        let mut value = stock_bridge_bottle_settings(&*self.parts.settings, app_id)?;
        value["wineVersion"] = wine.to_value();
        let settings = serde_json::from_value(value.clone()).map_err(|_| SETTINGS_UNREADABLE)?;
        Ok(DrmBottleSettings {
            value,
            entry: RunnerEntry {
                kind: RunnerKind::Drm,
                settings,
            },
        })
    }

    fn bottle_dir(&self, bottle_name: &str) -> PathBuf {
        bottle_dir(&self.parts.user_home, bottle_name)
    }

    fn default_steam_path(&self) -> Option<String> {
        self.parts
            .settings
            .global_settings()
            .get("defaultSteamPath")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    fn stage_bottle<'a>(
        &'a self,
        input: &'a StageInput,
        cancel: &'a CancellationToken,
    ) -> StepFuture<'a, StageAnswer> {
        Box::pin(async move {
            let ctx = StageCtx::new(
                &*self.parts.wine,
                &*self.parts.procs,
                &*self.parts.depot,
                cancel,
                &self.parts.shutdown,
                &system_clock_ms,
            );
            stage_drm_bottle(&ctx, input).await
        })
    }

    fn end_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        runner_bin_dir: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool> {
        self.end_session(app_id, bottle_name, Some(runner_bin_dir), timeout_ms)
    }

    fn end_stock_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool> {
        self.end_session(app_id, bottle_name, None, timeout_ms)
    }
}

/// A [`ValveNet`] that reports the first network call to a callback: the Valve client's `onFetchStart` is "a fetch is about to
/// happen", which the module itself does not report (a cache hit never reaches the net).
struct StartedNet<'a> {
    inner: &'a dyn ValveNet,
    on_start: OnStart<'a>,
    started: std::sync::atomic::AtomicBool,
}

impl StartedNet<'_> {
    fn first_call(&self) {
        if !self.started.swap(true, std::sync::atomic::Ordering::SeqCst) {
            (self.on_start)();
        }
    }
}

impl ValveNet for StartedNet<'_> {
    fn get(
        &self,
        url: &str,
        max_bytes: u64,
    ) -> gamelib_core::process::BoxFuture<Result<Vec<u8>, super::valve_client::NetCode>> {
        self.first_call();
        self.inner.get(url, max_bytes)
    }

    fn download(
        &self,
        url: &str,
        dest: &Path,
        max_bytes: u64,
    ) -> gamelib_core::process::BoxFuture<
        Result<super::valve_client::Downloaded, super::valve_client::NetCode>,
    > {
        self.first_call();
        self.inner.download(url, dest, max_bytes)
    }
}

#[cfg(test)]
mod tests {
    use gamelib_core::clock::SystemClock;
    use gamelib_engine::ctx::{EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use gamelib_wine::wine_cmd::WineHost;
    use serde_json::json;

    use super::*;
    use crate::bottle::stop::shell_rule::{names, HeldKill, Hold, ShellRuleEngine};
    use crate::drm::ports::{ProdBottleProc, ProdDepotSelect, ProdWineReg};
    use crate::head::prod::ProdSettingsSource;

    /// The production steps over `ops` as the bridge's engine, with `shutdown` as theirs.
    fn steps_over(
        root: &Path,
        ops: Arc<dyn crate::ports::BridgeEngine>,
        shutdown: Shutdown,
    ) -> ProdDrmSteps {
        let home = root.join("home");
        let engine = Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("app"),
                app_folder: root.join("app"),
                user_home: home.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ));
        let bottle = BottleCtx::new(ops, home.clone(), Shutdown::new());
        let tools: Arc<dyn RunToolPort> = Arc::new(ProdRunTool::new(Arc::clone(&engine)));
        let settings_engine = Arc::clone(&engine);
        ProdDrmSteps::new(ProdDrmParts::over_engine(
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
            Arc::new(ProdSettingsSource::new(
                move || Some(Arc::clone(&settings_engine)),
                gamelib_engine::config::SettingsFacts::default,
            )),
            home,
            shutdown,
        ))
    }

    /// Polls `end` once inside a runtime, waits for its kill to be inside the engine, then drops it.
    fn drop_mid_kill(mut end: StepFuture<'_, bool>, hold: &Hold) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        runtime.block_on(async {
            tokio::select! {
                biased;
                _ = &mut end => panic!("the end answered while its kill is held"),
                () = std::future::ready(()) => {}
            }
            hold.inside
                .recv_timeout(Duration::from_secs(5))
                .expect("inside the kill");
            drop(end);
        });
    }

    /// WR-03: both ends of the setup stay registered for as long as their threads run, whoever stopped waiting.
    #[test]
    fn a_dropped_wineserver_end_of_the_setup_is_registered_until_its_thread_ends() {
        const OWN: &str = "GameLibSteamBridge-206060";
        for stock in [true, false] {
            let dir = tempfile::tempdir().expect("a temp dir");
            std::fs::create_dir_all(bottle_dir(&dir.path().join("home"), OWN))
                .expect("make the bottle");
            let (ops, hold) = HeldKill::new();
            let shutdown = Shutdown::new();
            let steps = steps_over(dir.path(), ops, shutdown.clone());
            let end = if stock {
                steps.end_stock_bottle_session("206060", OWN, 5_000)
            } else {
                steps.end_bottle_session("206060", OWN, "/prev/bin", 5_000)
            };

            drop_mid_kill(end, &hold);

            assert_eq!(
                shutdown.drain(Duration::ZERO),
                [PORT_REGISTRANT],
                "stock: {stock}"
            );
            hold.release.send(()).expect("the kill is still held");
            assert!(shutdown.drain(Duration::from_secs(5)).is_empty());
        }
    }

    #[test]
    fn a_wineserver_end_of_the_setup_asked_after_the_quit_runs_nothing() {
        const OWN: &str = "GameLibSteamBridge-206060";
        let dir = tempfile::tempdir().expect("a temp dir");
        std::fs::create_dir_all(bottle_dir(&dir.path().join("home"), OWN))
            .expect("make the bottle");
        let ops = Arc::new(ShellRuleEngine::default());
        let shutdown = Shutdown::new();
        let steps = steps_over(dir.path(), ops.clone(), shutdown.clone());
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");

        let stock = runtime.block_on(steps.end_stock_bottle_session("206060", OWN, 5_000));
        let previous =
            runtime.block_on(steps.end_bottle_session("206060", OWN, "/prev/bin", 5_000));

        assert!(ops.take().is_empty());
        assert!(!stock && !previous, "no kill ran");
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// 97.3 gate G1, the DRM arm: the setup awaits both wineserver ends on a tokio runtime, and the shell's engine refuses
    /// every thread with a runtime entered, a `spawn_blocking` pool thread included.
    #[test]
    fn the_setups_wineserver_ends_awaited_on_the_heads_runtime_kill_and_reap() {
        const APP: &str = "206060";
        const OWN: &str = "GameLibSteamBridge-206060";
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dir.path();
        let home = root.join("home");
        std::fs::create_dir_all(bottle_dir(&home, OWN)).expect("make the bottle");
        let ops = Arc::new(ShellRuleEngine::default());
        let steps = steps_over(root, ops.clone(), Shutdown::new());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");

        let ended = runtime.block_on(steps.end_stock_bottle_session(APP, OWN, 5_000));
        let ran = ops.take();
        assert_eq!(
            names(&ran),
            [
                "engine_cx_resolve_bin_dir",
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(ran[1].1["wineserverBin"], json!("/cx/bin/wineserver"));
        assert!(
            ended,
            "the stock wineserver's end answered that no kill ran"
        );

        let ended = runtime.block_on(steps.end_bottle_session(APP, OWN, "/prev/bin", 5_000));
        let ran = ops.take();
        assert_eq!(
            names(&ran),
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(ran[0].1["wineserverBin"], json!("/prev/bin/wineserver"));
        assert!(ended, "the previous runner's end answered that no kill ran");
    }
}
