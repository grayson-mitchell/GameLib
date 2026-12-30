//! The bridge orchestrator's place in the shell (Phase 98.3): the Steam Stop as one function ([`steam_stop`]), the
//! production ports of `gamelib_steambridge::orchestrate`, installed at boot ([`install_orchestrator`]), and the
//! download queue's bridge runs over them ([`QueueRuns`]).
//!
//! **Ports.** Every fill finds its context in the slot the shell's boot installed it in ([`Sources`]), at the call, so
//! building them reads nothing and waits on nothing. A port call starts its work when it is made: a sync op runs on a
//! plain thread ([`plain`]) that holds a shutdown registrant until the op ends, so a quit waits even for a call whose
//! future was dropped.
//!
//! **A run takes [`run_ctx`]**, the installed context with the profile language's catalogue of that moment.
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and a log line holds fixed words only.

use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_app::kill::{stop_cascade, StopSteps};
use gamelib_app::uninstall::Runner as StoreRunner;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{self, Shutdown};
use gamelib_downloads::ports::CancellationToken;
use gamelib_engine::ctx::EngineCtx;
use gamelib_engine::decision::creation::{decide_creation_engine, CX_CREATE_CAP_MS};
use gamelib_engine::fallback::ensure::{ensure_pinned_engine, EnsureArgs, PinnedEngineResult};
use gamelib_engine::pins::pins;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::provision::{
    cancel as cancel_provision, discard, provision, ProvisionAnswer, ProvisionRequest,
};
use gamelib_steambridge::bottle::BottleCtx;
use gamelib_steambridge::drm::prefetch::prefetch_op;
use gamelib_steambridge::head::prod::{ProdEnginePorts, ProdSettingsSource};
use gamelib_steambridge::install::{
    finish_op_with, install_op_with, FinishArgs, InstallArgs, InstallCtx,
};
use gamelib_steambridge::maintenance::update::{update_op_with, UpdateArgs};
use gamelib_steambridge::maintenance::verify::{verify_op_with, VerifyArgs};
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::orchestrate::install::{run_install, RunArgs};
use gamelib_steambridge::orchestrate::maintenance::{run_update, UpdateRunArgs};
use gamelib_steambridge::orchestrate::ports::{
    BottleSettings, Bottles, EngineCreation, EngineDownload, FanOut, InstallOps, LeaseAnswer,
    Leases, MaintenanceOps, RemovalRead, RemovalSource, RunEvents, RunVerdicts, SessionPhases,
};
use gamelib_steambridge::orchestrate::{self, cancel, OrchestrateCtx};
use gamelib_steambridge::ports::BridgeCtx;
use gamelib_steambridge::prod::OwnerBridgeStore;
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steaminstall::bridge_facts::is_bridge_bottle_ready;
use gamelib_steaminstall::delete::{
    remove_steam_install_copy, uninstall_observe, KnownInstall, PollRoots, RemovalInputs,
    RemoveCopy,
};
use gamelib_steaminstall::ports::{Acquired, InstallCm, InstallCtx as DepotCtx};
use gamelib_steaminstall::prod::{ServicesInstallCm, CLIENT_NOT_READY};
use gamelib_steamlaunch::ctx::Installed;
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::route;
use gamelib_steamlaunch::stop::{stop_native, PhaseResult, StopPhase};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::downloads_steam::BridgeRuns;
use crate::game_in_flight::GamesInFlight;
use crate::safety_dispatch::census_over;
use crate::safety_native::protected_roots_now;
use crate::steambridge_dispatch::{bottled_settings_facts, bridge_protected_names};
use crate::steamlaunch_dispatch::run_in_process;
use crate::uninstall_native::{CensusProvider, InstalledStores};

/// The op name a Stop is tracked under, so the exit reaches it.
const STOP_OP: &str = "downloads-steam-stop";

/// [`StopSteps`] over the installed launch path and session context, for one app, on the Stop's plain thread.
struct ProdStopSteps<'a> {
    ctx: &'a LaunchCtx,
    installed: &'a Installed,
    app_id: &'a str,
}

impl ProdStopSteps<'_> {
    fn native(&self, phase: StopPhase) -> PhaseResult {
        stop_native(
            self.ctx,
            &self.installed.hosts.stop,
            &self.installed.hosts.direct.notice_seq,
            self.app_id,
            phase,
        )
    }
}

impl StopSteps for ProdStopSteps<'_> {
    fn before_bridge(&self) -> bool {
        !matches!(self.native(StopPhase::BeforeBridge), PhaseResult::Continue)
    }

    fn session_stop(&self) -> Result<bool, String> {
        let session = gamelib_steambridge::session::current()
            .ok_or_else(|| gamelib_steambridge::ops::NOT_READY.to_string())?;
        // Legal here: a Stop runs on a plain thread, which carries no runtime of its own.
        catch_unwind(AssertUnwindSafe(|| {
            tauri::async_runtime::block_on(stop_session(&session, self.app_id)).stopped
        }))
        .map_err(|_| "steambridge_session_stop:panic".to_string())
    }

    fn session_stop_rejected(&self, word: &str) {
        shell_eprintln!("[shell] steambridge session stop: rejected ({word})");
    }

    fn after_bridge(&self) {
        self.native(StopPhase::AfterBridge);
    }
}

/// The whole Stop of a Steam game, in the TypeScript order: Rust's before-bridge phase, the bridge session's Stop,
/// then Rust's after-bridge phase. Only the two phases and the session Stop signal a process.
///
/// Blocks a plain thread of its own for as long as the steps take; the app id is checked once, before any of them.
pub(crate) async fn steam_stop(app_id: String) -> Result<(), String> {
    run_in_process(STOP_OP, app_id, |ctx, installed, app_id| {
        stop_cascade(&ProdStopSteps {
            ctx,
            installed,
            app_id,
        });
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// The orchestrator's production ports
// ---------------------------------------------------------------------------------------------

/// Where a fill finds an installed context: the process's slot in production, a test's own otherwise. Asked at the
/// call, never at construction.
type Lookup<T> = Arc<dyn Fn() -> Option<Arc<T>> + Send + Sync>;

/// How often a cancelled run fans its cancel out again while an op has not answered.
const REISSUE_EVERY: Duration = Duration::from_millis(200);

/// `steambridge_session_phase`'s read of one app.
type PhaseRead = Arc<dyn Fn(&str) -> Result<Value, String> + Send + Sync>;

/// What the production ports run over.
pub(crate) struct Sources {
    /// The signed-in session's leases.
    cm: Arc<dyn InstallCm>,
    bridge: Lookup<BridgeCtx>,
    install: Lookup<InstallCtx>,
    maintenance: Lookup<MaintenanceCtx>,
    bottle: Lookup<BottleCtx>,
    engine: Lookup<EngineCtx>,
    phase: PhaseRead,
    /// The removal census.
    census: Arc<dyn CensusProvider>,
    /// Where the bottles are.
    user_home: PathBuf,
    user_data: PathBuf,
    /// The app-wide shutdown: the runs' and the ops' registrants, and the token that refuses work after a quit.
    shutdown: Shutdown,
}

impl Sources {
    /// The shell's own: every lookup is a slot the boot installs. Builds handles only.
    fn production(user_home: &Path, user_data: &Path) -> Sources {
        Sources {
            cm: Arc::new(ServicesInstallCm),
            bridge: Arc::new(gamelib_steambridge::current),
            install: Arc::new(gamelib_steambridge::install::current),
            maintenance: Arc::new(gamelib_steambridge::maintenance::current),
            bottle: Arc::new(gamelib_steambridge::bottle::current),
            phase: Arc::new(gamelib_steambridge::session::ops::phase_read),
            engine: Arc::new(|| crate::engine_dispatch::engine_ctx().cloned()),
            census: Arc::new(InstalledStores),
            user_home: user_home.to_path_buf(),
            user_data: user_data.to_path_buf(),
            shutdown: shutdown::global().clone(),
        }
    }
}

/// Runs `work` on a plain thread of its own, started now; the future only carries its answer (the ports' rule). The
/// thread holds `name` as a shutdown registrant until `work` ends, so a quit waits for an op whose future was
/// dropped. A thread that cannot start and a panic are each an `Err` naming `name`, never a path.
fn plain<T: Send + 'static>(
    name: &'static str,
    shutdown: &Shutdown,
    work: impl FnOnce() -> T + Send + 'static,
) -> BoxFuture<Result<T, String>> {
    let registrant = shutdown.register(name);
    let (answer, answered) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let _registrant = registrant;
            let ran = catch_unwind(AssertUnwindSafe(work)).map_err(|_| format!("{name}:panic"));
            // A caller that stopped waiting is not told.
            let _ = answer.send(ran);
        });
    let started = spawned.is_ok();
    Box::pin(async move {
        match answered.await {
            Ok(ran) => ran,
            Err(_) if !started => Err(format!("{name}:no-thread")),
            Err(_) => Err(format!("{name}:dropped")),
        }
    })
}

/// [`plain`] for an op that answers a `Result` of its own.
fn plain_op<T: Send + 'static>(
    name: &'static str,
    shutdown: &Shutdown,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> BoxFuture<Result<T, String>> {
    let ran = plain(name, shutdown, work);
    Box::pin(async move { ran.await.and_then(|answer| answer) })
}

fn ready<T: Send + 'static>(value: T) -> BoxFuture<T> {
    Box::pin(std::future::ready(value))
}

/// The context `lookup` finds, or the bridge's word for one that is not installed.
fn installed<T>(lookup: &Lookup<T>) -> Result<Arc<T>, String> {
    lookup().ok_or_else(|| gamelib_steambridge::ops::NOT_READY.to_string())
}

/// Carries `reply`, and once the run is cancelled fans the cancel out again until the op answers: an op registers
/// its tracked hold some time after the run's fan-out did, so the first cancel can find nothing.
fn reissuing(
    fan_out: Arc<dyn FanOut>,
    app_id: String,
    cancel: CancellationToken,
    mut reply: BoxFuture<Result<Value, String>>,
) -> BoxFuture<Result<Value, String>> {
    Box::pin(async move {
        tokio::select! {
            biased;
            answer = &mut reply => return answer,
            () = cancel.cancelled() => {}
        }
        loop {
            fan_out.cancel_depot_run(&app_id);
            fan_out.cancel_tracked_ops(&app_id);
            tokio::select! {
                biased;
                answer = &mut reply => return answer,
                () = tokio::time::sleep(REISSUE_EVERY) => {}
            }
        }
    })
}

/// The signed-in session's lease, over the install crate's CM port.
struct ProdLeases {
    cm: Arc<dyn InstallCm>,
    shutdown: Shutdown,
}

impl Leases for ProdLeases {
    fn acquire(&self, reason: &str, app_name: &str) -> BoxFuture<LeaseAnswer> {
        let (cm, reason, app_name) = (
            Arc::clone(&self.cm),
            reason.to_string(),
            app_name.to_string(),
        );
        let acquired = plain("bridge-run-lease", &self.shutdown, move || {
            cm.acquire(&reason, Some(&app_name))
        });
        Box::pin(async move {
            match acquired.await {
                Ok(Acquired::Granted { lease_id, .. }) => LeaseAnswer::Granted(lease_id),
                Ok(Acquired::Refused { refusal }) => LeaseAnswer::Refused(refusal),
                Err(_) => LeaseAnswer::Refused(CLIENT_NOT_READY.to_string()),
            }
        })
    }

    fn release(&self, lease_id: u32) -> BoxFuture<()> {
        let cm = Arc::clone(&self.cm);
        let released = plain("bridge-run-lease", &self.shutdown, move || {
            cm.release(lease_id)
        });
        Box::pin(async move {
            if released.await.is_err() {
                shell_eprintln!("[shell] bridge run: the lease release did not complete");
            }
        })
    }
}

/// The bridge ops over the installed bridge and install contexts.
struct ProdOps {
    bridge: Lookup<BridgeCtx>,
    install: Lookup<InstallCtx>,
    fan_out: Arc<dyn FanOut>,
    shutdown: Shutdown,
}

impl InstallOps for ProdOps {
    fn install(
        &self,
        args: InstallArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let (bridge, install) = (Arc::clone(&self.bridge), Arc::clone(&self.install));
        let app_id = args.app_id.clone();
        let reply = plain_op("bridge-run-install", &self.shutdown, move || {
            install_op_with(&*installed(&bridge)?, &*installed(&install)?, &args)
        });
        reissuing(Arc::clone(&self.fan_out), app_id, cancel, reply)
    }

    fn finish(&self, args: FinishArgs) -> BoxFuture<Result<Value, String>> {
        let install = Arc::clone(&self.install);
        plain_op("bridge-run-finish", &self.shutdown, move || {
            finish_op_with(&*installed(&install)?, &args)
        })
    }

    fn drm_prefetch(
        &self,
        app_id: &str,
        drm_wrapper: &str,
        ceg_markers: &[String],
    ) -> BoxFuture<Result<Value, String>> {
        let args = json!({
            "appId": app_id,
            "drmWrapper": drm_wrapper,
            "cegMarkers": ceg_markers,
        });
        plain_op("bridge-run-prefetch", &self.shutdown, move || {
            prefetch_op(&[args])
        })
    }
}

/// The composed bridge bottle settings of a title, over the installed launch head.
struct ProdBottleSettings {
    shutdown: Shutdown,
}

impl BottleSettings for ProdBottleSettings {
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        let app_id = app_id.to_string();
        plain_op("bridge-run-settings", &self.shutdown, move || {
            gamelib_steambridge::head::bridge_settings_for(&app_id).map(|(_, settings)| settings)
        })
    }
}

/// What a dead-end bottle removal is decided on: the shell's census, the protected roots and the protected names.
struct ProdRemoval {
    census: Arc<dyn CensusProvider>,
    engine: Lookup<EngineCtx>,
    user_data: PathBuf,
    shutdown: Shutdown,
}

impl RemovalSource for ProdRemoval {
    fn removal_facts(&self, app_id: &str) -> BoxFuture<Result<RemovalRead, String>> {
        let (census, engine) = (Arc::clone(&self.census), Arc::clone(&self.engine));
        let (user_data, app_id) = (self.user_data.clone(), app_id.to_string());
        plain_op("bridge-run-removal", &self.shutdown, move || {
            let engine = installed(&engine)?;
            // Stays `None` when the census is not reached or a store could not be read, which the guard refuses:
            // never an empty list, which it would believe.
            let mut known = None;
            census.with_stores(&mut |stores| known = census_over(stores, "steam", &app_id));
            Ok(RemovalRead {
                known_installs: known.and_then(|known| serde_json::to_value(known).ok()),
                protected_roots: protected_roots_now(&engine),
                protected_names: bridge_protected_names(&user_data),
            })
        })
    }
}

/// What the frontend hears, over the install context's frontend.
struct ProdRunEvents {
    install: Lookup<InstallCtx>,
}

impl RunEvents for ProdRunEvents {
    fn status(&self, app_id: &str, status: &str, context: Option<&str>) {
        let Some(install) = (self.install)() else {
            return;
        };
        let mut payload = json!({ "appName": app_id, "runner": "steam", "status": status });
        if let Some(context) = context {
            payload["context"] = json!(context);
        }
        install
            .frontend
            .emit("gameStatusUpdate", json!([payload.clone()]));
        install.frontend.bus("gameStatusUpdate", payload);
    }

    fn setup_required(&self, payload: Value) {
        if let Some(install) = (self.install)() {
            install
                .frontend
                .emit("steamBridgeSetupRequired", json!([payload]));
        }
    }
}

/// The two records a run leaves, in the Steam library owner.
struct ProdVerdicts {
    shutdown: Shutdown,
}

impl RunVerdicts for ProdVerdicts {
    fn mark_bridge_failed(&self, app_id: &str) -> BoxFuture<()> {
        let args = json!({ "appId": app_id, "op": "mark" });
        let marked = plain_op("bridge-run-verdict", &self.shutdown, move || {
            gamelib_steamlib::dispatch::dispatch("steamlib_bridge_failed", &[args])
        });
        Box::pin(async move {
            if marked.await.is_err() {
                shell_eprintln!("[shell] bridge run: the failed bridge was not recorded");
            }
        })
    }

    fn mark_forced_windows(&self, app_id: &str) -> BoxFuture<()> {
        let app_id = app_id.to_string();
        let marked = plain_op("bridge-run-verdict", &self.shutdown, move || {
            let owner = gamelib_steamlib::dispatch::facade::current().ok_or("no-owner")?;
            // An app with no entry is refused by the owner: one is never made here.
            owner
                .set_metadata_subkey(&app_id, "forcedWindowsViaBottle", Json::Bool(true))
                .map_err(|_| "not-written".to_string())
        });
        Box::pin(async move {
            if !matches!(marked.await, Ok(true)) {
                shell_eprintln!("[shell] bridge run: the forced Windows choice was not recorded");
            }
        })
    }
}

/// Where a cancel of a run reaches: the install crate's registries, the bottle creation and the engine download.
struct ProdFanOut {
    bottle: Lookup<BottleCtx>,
    engine: Lookup<EngineCtx>,
    shutdown: Shutdown,
}

impl FanOut for ProdFanOut {
    fn cancel_depot_run(&self, app_id: &str) {
        gamelib_steaminstall::install::cancel(app_id);
    }

    fn cancel_tracked_ops(&self, app_id: &str) {
        gamelib_steaminstall::ops::cancel_tracked_app(app_id);
    }

    fn cancel_provision(&self, cancel_id: &str) {
        let (bottle, cancel_id) = (Arc::clone(&self.bottle), cancel_id.to_string());
        // The cancel asks the engine, so it runs off the caller's thread and its answer is not waited for.
        drop(plain("bridge-run-cancel", &self.shutdown, move || {
            if let Some(bottle) = bottle() {
                cancel_provision(&bottle, &cancel_id);
            }
        }));
    }

    fn cancel_engine_download(&self, cancel_id: &str) {
        if let Some(engine) = (self.engine)() {
            engine.cancels.cancel(cancel_id);
        }
    }
}

/// Runs `work` as a task of the shell's runtime, started now, holding `name` as a shutdown registrant until it
/// ends.
fn spawned<T: Send + 'static>(
    name: &'static str,
    shutdown: &Shutdown,
    work: impl Future<Output = T> + Send + 'static,
) -> BoxFuture<Result<T, String>> {
    let registrant = shutdown.register(name);
    let task = tauri::async_runtime::spawn(async move {
        let _registrant = registrant;
        work.await
    });
    Box::pin(async move { task.await.map_err(|_| format!("{name}:panic")) })
}

/// The session's answer for a title, and `tearing-down` while a cancelled run of it has not settled.
struct ProdPhases {
    phase: PhaseRead,
}

impl SessionPhases for ProdPhases {
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        // Two in-memory reads, made at the call. An unreadable session stays unknown: the driver takes it as running.
        ready((self.phase)(app_id).map(|read| {
            if cancel::is_tearing_down(app_id) {
                json!({ "phase": "tearing-down", "launching": false })
            } else {
                read
            }
        }))
    }
}

/// Verify and update over the installed bridge, install and maintenance contexts.
struct ProdMaintenance {
    bridge: Lookup<BridgeCtx>,
    install: Lookup<InstallCtx>,
    maintenance: Lookup<MaintenanceCtx>,
    fan_out: Arc<dyn FanOut>,
    shutdown: Shutdown,
}

impl MaintenanceOps for ProdMaintenance {
    fn verify(
        &self,
        args: VerifyArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let (bridge, install) = (Arc::clone(&self.bridge), Arc::clone(&self.install));
        let maintenance = Arc::clone(&self.maintenance);
        let app_id = args.app_id.clone();
        let reply = plain_op("bridge-run-verify", &self.shutdown, move || {
            verify_op_with(
                &*installed(&bridge)?,
                &*installed(&install)?,
                &*installed(&maintenance)?,
                &args,
            )
        });
        reissuing(Arc::clone(&self.fan_out), app_id, cancel, reply)
    }

    fn update(
        &self,
        args: UpdateArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        let (bridge, install) = (Arc::clone(&self.bridge), Arc::clone(&self.install));
        let maintenance = Arc::clone(&self.maintenance);
        let app_id = args.app_id.clone();
        let reply = plain_op("bridge-run-update", &self.shutdown, move || {
            update_op_with(
                &*installed(&bridge)?,
                &*installed(&install)?,
                &*installed(&maintenance)?,
                &args,
            )
        });
        reissuing(Arc::clone(&self.fan_out), app_id, cancel, reply)
    }
}

/// Which engine a new bottle is created with, and the built-in engine's download.
struct ProdCreation {
    engine: Lookup<EngineCtx>,
    shutdown: Shutdown,
}

impl EngineCreation for ProdCreation {
    fn decide_creation(&self, app_id: &str) -> BoxFuture<Result<Value, String>> {
        let (engine, app_id) = (Arc::clone(&self.engine), app_id.to_string());
        let decided = spawned("bridge-run-decide", &self.shutdown, async move {
            let engine = installed(&engine)?;
            let decision = decide_creation_engine(&engine, &app_id, None).await?;
            Ok::<Value, String>(json!({
                "decision": decision.to_value(),
                "createCapMs": CX_CREATE_CAP_MS,
            }))
        });
        Box::pin(async move { decided.await.and_then(|decided| decided) })
    }

    fn current_pin_id(&self) -> String {
        // The embedded pin table. Unreadable, no pin has an empty id, so the download is refused.
        pins()
            .map(|table| table.current.id.clone())
            .unwrap_or_default()
    }

    fn ensure(&self, pin_id: &str, app_id: &str, cancel_id: &str) -> BoxFuture<EngineDownload> {
        let engine = Arc::clone(&self.engine);
        let args = EnsureArgs {
            pin_id: pin_id.to_string(),
            app_name: app_id.to_string(),
            runner: "steam".to_string(),
            cancel_id: Some(cancel_id.to_string()),
        };
        let ensured = spawned("bridge-run-engine", &self.shutdown, async move {
            let engine = installed(&engine)?;
            ensure_pinned_engine(&engine, &args).await
        });
        Box::pin(async move { engine_download(ensured.await.and_then(|ensured| ensured)) })
    }
}

/// How the engine's answer reads to the run, as the launch head reads it: a call that was rejected never reached
/// the download, so nothing closed its status.
fn engine_download(ensured: Result<PinnedEngineResult, String>) -> EngineDownload {
    match ensured {
        Ok(PinnedEngineResult::Ready(engine)) => EngineDownload::Ready(engine),
        Ok(PinnedEngineResult::Failed { aborted: true, .. }) => EngineDownload::Aborted,
        Ok(PinnedEngineResult::Failed { reason, .. }) => EngineDownload::Failed {
            reason: reason.as_str().to_string(),
            close_status: false,
        },
        Err(_) => EngineDownload::Failed {
            reason: "download-failed".to_string(),
            close_status: true,
        },
    }
}

/// The bridge bottles: whether one is there, its creation and its removal.
struct ProdBottles {
    bottle: Lookup<BottleCtx>,
    user_home: PathBuf,
    shutdown: Shutdown,
}

impl Bottles for ProdBottles {
    fn is_ready(&self, bottle: &str) -> bool {
        is_bridge_bottle_ready(&self.user_home, bottle)
    }

    fn provision(&self, request: ProvisionRequest) -> BoxFuture<Result<ProvisionAnswer, String>> {
        let bottle = Arc::clone(&self.bottle);
        plain_op("bridge-run-provision", &self.shutdown, move || {
            Ok(provision(&*installed(&bottle)?, &request))
        })
    }

    fn discard(&self, name: &str) -> BoxFuture<Result<bool, String>> {
        let (bottle, name) = (Arc::clone(&self.bottle), name.to_string());
        plain_op("bridge-run-discard", &self.shutdown, move || {
            Ok(discard(&*installed(&bottle)?, &name))
        })
    }
}

/// The context over `sources`. The catalogue is the inline English until a run takes [`run_ctx`].
fn ctx_over(sources: Sources) -> OrchestrateCtx {
    let Sources {
        cm,
        bridge,
        install,
        maintenance,
        bottle,
        engine,
        phase,
        census,
        user_home,
        user_data,
        shutdown,
    } = sources;
    let fan_out: Arc<dyn FanOut> = Arc::new(ProdFanOut {
        bottle: Arc::clone(&bottle),
        engine: Arc::clone(&engine),
        shutdown: shutdown.clone(),
    });
    let engine_facts = Arc::clone(&engine);
    let settings = Arc::clone(&engine);
    OrchestrateCtx {
        leases: Arc::new(ProdLeases {
            cm,
            shutdown: shutdown.clone(),
        }),
        ops: Arc::new(ProdOps {
            bridge: Arc::clone(&bridge),
            install: Arc::clone(&install),
            fan_out: Arc::clone(&fan_out),
            shutdown: shutdown.clone(),
        }),
        maintenance: Arc::new(ProdMaintenance {
            bridge,
            install: Arc::clone(&install),
            maintenance,
            fan_out: Arc::clone(&fan_out),
            shutdown: shutdown.clone(),
        }),
        phases: Arc::new(ProdPhases { phase }),
        engine: Arc::new(ProdEnginePorts::new(
            move || engine_facts(),
            Arc::new(OwnerBridgeStore),
        )),
        settings: Arc::new(ProdSettingsSource::new(
            move || settings(),
            bottled_settings_facts,
        )),
        bottle_settings: Arc::new(ProdBottleSettings {
            shutdown: shutdown.clone(),
        }),
        creation: Arc::new(ProdCreation {
            engine: Arc::clone(&engine),
            shutdown: shutdown.clone(),
        }),
        bottles: Arc::new(ProdBottles {
            bottle,
            user_home,
            shutdown: shutdown.clone(),
        }),
        removal: Arc::new(ProdRemoval {
            census,
            engine,
            user_data,
            shutdown: shutdown.clone(),
        }),
        events: Arc::new(ProdRunEvents { install }),
        verdicts: Arc::new(ProdVerdicts {
            shutdown: shutdown.clone(),
        }),
        fan_out,
        catalog: Arc::new(Catalog::default()),
        shutdown,
    }
}

/// Installs the process's orchestrator context at boot, beside the other steambridge contexts. Reads nothing and
/// waits on nothing. `false` when one is already installed (the first stays).
pub(crate) fn install_orchestrator(user_home: &Path, user_data: &Path) -> bool {
    let ctx = ctx_over(Sources::production(user_home, user_data));
    let installed = orchestrate::install(Arc::new(ctx));
    shell_eprintln!(
        "[shell] steambridge orchestrator: {}",
        if installed {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    installed
}

/// The installed context for one run, `None` before the boot: its copy is rendered from the profile language's
/// catalogue of this moment, as every other Steam op reads it.
pub(crate) fn run_ctx() -> Option<OrchestrateCtx> {
    let mut ctx = (*orchestrate::current()?).clone();
    if let Some(install) = crate::steaminstall_dispatch::op_ctx() {
        ctx.catalog = install.catalog;
    }
    Some(ctx)
}

// ---------------------------------------------------------------------------------------------
// The download queue's runs
// ---------------------------------------------------------------------------------------------

/// The registrant a queued bridge run's task holds until it ends.
const QUEUE_RUN: &str = "downloads-bridge-run";

/// The op name the removal of a demoted native copy is tracked under.
const ORPHAN_OP: &str = "downloads-steam-orphan";

/// `removeDemotedNativeOrphan` past its three gates ([`route::demoted_native_orphan_gates`]): the guarded removal of
/// the native copy, then the owner's observe, the only state change on this path, which follows whatever the removal
/// came to. `ports` is asked only for a gated app. `Err` is a removal that could not be asked for or an observe that
/// was not taken; the caller logs it and the install goes on.
pub(crate) fn remove_orphan_over(
    app_id: &str,
    gated: bool,
    ports: impl FnOnce() -> Result<(DepotCtx, RemovalInputs), String>,
) -> Result<(), String> {
    if !gated {
        return Ok(());
    }
    let (ctx, inputs) = ports()?;
    let status = match remove_steam_install_copy(&ctx, app_id, &inputs) {
        RemoveCopy::Removed { .. } => "removed",
        RemoveCopy::Absent => "absent",
        RemoveCopy::Refused { .. } => "refused",
    };
    shell_eprintln!(
        "SteamGame: removeDemotedNativeOrphan removed appId {app_id}'s native install (result: {status})"
    );
    uninstall_observe(&ctx, app_id, &inputs)
}

/// What the removal of `app_id`'s native copy runs over, from the installed contexts. The census is `None` when a
/// store could not be read, which the guard refuses.
fn orphan_ports(
    ctx: &LaunchCtx,
    installed: &Installed,
    app_id: &str,
) -> Result<(DepotCtx, RemovalInputs), String> {
    let depot = crate::steaminstall_dispatch::op_ctx().ok_or("steaminstall:not-ready")?;
    let engine = crate::engine_dispatch::engine_ctx().ok_or("engine:not-ready")?;
    let roots = route::poll_roots(ctx, &installed.hosts.route, app_id)
        .and_then(|roots| serde_json::from_value::<PollRoots>(roots).ok())
        .ok_or("steam-roots:not-ready")?;
    let bridge_authoritative = gamelib_steamlib::dispatch::facade::current().is_some_and(|owner| {
        owner.is_bridge_authoritative(app_id, route::allowlist_is_seed(app_id))
    });
    let mut known = None;
    InstalledStores.with_stores(&mut |stores| known = census_over(stores, "steam", app_id));
    let known_installs = known.map(|known| {
        known
            .into_iter()
            .map(|known| KnownInstall {
                key: known.key,
                path: known.path,
                title: None,
            })
            .collect()
    });
    Ok((
        depot,
        RemovalInputs {
            roots,
            bridge_authoritative,
            known_installs,
            protected_roots: protected_roots_now(engine),
        },
    ))
}

/// The download queue's bridge runs, over the installed orchestrator context.
pub(crate) struct QueueRuns {
    /// The context of one run, asked at the run.
    ctx: Arc<dyn Fn() -> Option<OrchestrateCtx> + Send + Sync>,
    /// The shell's per-game claims of a move or an uninstall.
    in_flight: GamesInFlight,
}

/// Whether a queued run of `app` would be refused: an uninstall or a move claims the game (`claimed`), or a bridge op
/// holds its flight (`flights`) that no run of the orchestrator's registry (`orchestrated`) stands behind. That op is
/// an uninstall. An install, update or verify is in both lists, and a queued run joins it.
fn held_by_another(claimed: bool, flights: &[String], orchestrated: &[String], app: &str) -> bool {
    let lists = |apps: &[String]| apps.iter().any(|held| held == app);
    claimed || (lists(flights) && !lists(orchestrated))
}

impl QueueRuns {
    /// Every run takes [`run_ctx`]. Builds handles only.
    pub(crate) fn production() -> QueueRuns {
        QueueRuns {
            ctx: Arc::new(run_ctx),
            in_flight: GamesInFlight::global(),
        }
    }

    fn ctx(&self) -> Result<OrchestrateCtx, String> {
        (self.ctx)().ok_or_else(|| gamelib_steambridge::ops::NOT_READY.to_string())
    }
}

impl BridgeRuns for QueueRuns {
    fn busy(&self, app_id: &str) -> bool {
        held_by_another(
            self.in_flight.is_held(StoreRunner::Steam, app_id),
            &gamelib_steambridge::flight::apps_in_flight(),
            &cancel::apps_in_flight(),
            app_id,
        )
    }

    fn remove_orphan(&self, app_id: String) -> BoxFuture<()> {
        Box::pin(async move {
            let app = app_id.clone();
            let ran = run_in_process(ORPHAN_OP, app_id, |ctx, installed, app_id| {
                let gated = route::demoted_native_orphan_probe(ctx, &installed.hosts.route, app_id);
                remove_orphan_over(app_id, gated, || orphan_ports(ctx, installed, app_id))
            })
            .await;
            if let Err(error) = ran.and_then(|removed| removed) {
                crate::shell_log_detail(
                    &format!(
                        "SteamGame: removeDemotedNativeOrphan failed for appId {app}, continuing with install"
                    ),
                    &error,
                );
            }
        })
    }

    fn install(&self, run: Arc<cancel::Run>, args: RunArgs) -> BoxFuture<Result<Value, String>> {
        match self.ctx() {
            Ok(ctx) => spawned(QUEUE_RUN, &ctx.shutdown.clone(), async move {
                run_install(&ctx, &run, args).await
            }),
            Err(word) => ready(Err(word)),
        }
    }

    fn update(
        &self,
        run: Arc<cancel::Run>,
        args: UpdateRunArgs,
    ) -> BoxFuture<Result<Value, String>> {
        match self.ctx() {
            Ok(ctx) => spawned(QUEUE_RUN, &ctx.shutdown.clone(), async move {
                run_update(&ctx, &run, args).await
            }),
            Err(word) => ready(Err(word)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use gamelib_core::clock::SystemClock;
    use gamelib_engine::ctx::{EnginePaths, Platform as EnginePlatform};
    use gamelib_engine::fetch::{
        DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress,
    };
    use gamelib_steambridge::install::ports::Notifier;
    use gamelib_steambridge::install::RemovalFacts;
    use gamelib_steambridge::ports::BridgeEngine;
    use gamelib_steaminstall::ports::{Frontend, LibOwner, PollOps, SafetyOps};
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;

    use crate::safety_dispatch::CensusStores;

    /// Answers each step as scripted and records the order of the calls.
    struct Recorded {
        before: bool,
        session: Result<bool, String>,
        calls: Mutex<Vec<&'static str>>,
    }

    impl Recorded {
        fn call(&self, step: &'static str) {
            self.calls.lock().unwrap().push(step);
        }
    }

    impl StopSteps for Recorded {
        fn before_bridge(&self) -> bool {
            self.call("before-bridge");
            self.before
        }
        fn session_stop(&self) -> Result<bool, String> {
            self.call("session-stop");
            self.session.clone()
        }
        fn session_stop_rejected(&self, _word: &str) {
            self.call("session-stop-rejected");
        }
        fn after_bridge(&self) {
            self.call("after-bridge");
        }
    }

    fn cascade(before: bool, session: Result<bool, String>) -> Vec<&'static str> {
        let steps = Recorded {
            before,
            session,
            calls: Mutex::default(),
        };
        stop_cascade(&steps);
        steps.calls.into_inner().unwrap()
    }

    #[test]
    fn a_before_bridge_stop_ends_the_cascade() {
        assert_eq!(cascade(true, Ok(true)), ["before-bridge"]);
    }

    #[test]
    fn a_stopped_bridge_session_ends_the_cascade() {
        assert_eq!(cascade(false, Ok(true)), ["before-bridge", "session-stop"]);
    }

    #[test]
    fn the_after_bridge_phase_runs_when_nothing_stopped() {
        assert_eq!(
            cascade(false, Ok(false)),
            ["before-bridge", "session-stop", "after-bridge"]
        );
    }

    /// `parseSessionStopReply`: a rejection reads as not stopped, so the cascade goes on.
    #[test]
    fn a_session_stop_that_could_not_answer_stopped_nothing() {
        assert_eq!(
            cascade(false, Err("steambridge:not-ready".to_string())),
            [
                "before-bridge",
                "session-stop",
                "session-stop-rejected",
                "after-bridge"
            ]
        );
    }

    /// The orchestrator's slot is the process's: the tests that install into it take turns.
    static SLOT: Mutex<()> = Mutex::new(());

    /// A census that never reaches a store.
    struct NoStores;

    impl CensusProvider for NoStores {
        fn with_stores(&self, _f: &mut dyn FnMut(&CensusStores<'_>)) {}
    }

    /// A census that reaches the stores and finds none of them booted.
    struct EmptyStores;

    impl CensusProvider for EmptyStores {
        fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>)) {
            f(&CensusStores {
                legendary: None,
                gog: None,
                nile: None,
                sideload: None,
                steam: None,
            });
        }
    }

    /// A census that must not be asked.
    struct UnaskedStores;

    impl CensusProvider for UnaskedStores {
        fn with_stores(&self, _f: &mut dyn FnMut(&CensusStores<'_>)) {
            panic!("the census was asked");
        }
    }

    /// Records the lease calls; every other CM call is a failure of the test.
    #[derive(Default)]
    struct FakeCm {
        calls: Mutex<Vec<String>>,
    }

    impl InstallCm for FakeCm {
        fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
            self.calls
                .lock()
                .unwrap()
                .push(format!("acquire {reason} {}", app_name.unwrap_or("-")));
            Acquired::Granted {
                lease_id: 7,
                steam_id: "1".to_string(),
                licenses: None,
            }
        }
        fn acquire_open(&self, _reason: &str) -> Option<u32> {
            unreachable!("acquire_open")
        }
        fn release(&self, lease_id: u32) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("release {lease_id}"));
        }
        fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
            unreachable!("licenses")
        }
        fn product_info(
            &self,
            _lease_id: u32,
            _apps: Vec<u32>,
            _packages: Vec<u32>,
            _incl_tokens: bool,
            _timeout: Option<Duration>,
        ) -> Result<Value, String> {
            unreachable!("product_info")
        }
        fn depot_key(&self, _l: u32, _a: u32, _d: u32) -> Result<Value, String> {
            unreachable!("depot_key")
        }
        fn manifest_request_code(
            &self,
            _lease_id: u32,
            _app_id: u32,
            _depot_id: u32,
            _manifest_id: String,
            _branch: String,
        ) -> Result<Value, String> {
            unreachable!("manifest_request_code")
        }
        fn content_servers(&self, _l: u32, _a: Option<u32>) -> Result<Value, String> {
            unreachable!("content_servers")
        }
        fn anon_product_info(
            &self,
            _apps: Vec<u32>,
            _packages: Vec<u32>,
            _incl_tokens: bool,
            _timeout: Option<Duration>,
        ) -> Result<Value, String> {
            unreachable!("anon_product_info")
        }
        fn ensure_client_ready(&self, _app_id: &str) -> Value {
            unreachable!("ensure_client_ready")
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            unreachable!("persisted_steam_id64")
        }
    }

    /// Records what each install op is handed and answers it as done.
    #[derive(Default)]
    struct RecordedOps {
        calls: Mutex<Vec<&'static str>>,
        removal: Mutex<Option<RemovalFacts>>,
    }

    impl InstallOps for RecordedOps {
        fn install(
            &self,
            args: InstallArgs,
            _cancel: CancellationToken,
        ) -> BoxFuture<Result<Value, String>> {
            self.calls.lock().unwrap().push("install");
            *self.removal.lock().unwrap() = Some(args.removal);
            ready(Ok(
                json!({ "result": { "status": "done" }, "drmPrefetch": null }),
            ))
        }
        fn finish(&self, _args: FinishArgs) -> BoxFuture<Result<Value, String>> {
            self.calls.lock().unwrap().push("finish");
            ready(Ok(json!({ "sent": true })))
        }
        fn drm_prefetch(
            &self,
            _app_id: &str,
            _drm_wrapper: &str,
            _ceg_markers: &[String],
        ) -> BoxFuture<Result<Value, String>> {
            self.calls.lock().unwrap().push("drm_prefetch");
            ready(Ok(Value::Null))
        }
    }

    /// Every bottle is already there.
    struct ReadyBottles;

    impl Bottles for ReadyBottles {
        fn is_ready(&self, _bottle: &str) -> bool {
            true
        }
        fn provision(
            &self,
            _request: ProvisionRequest,
        ) -> BoxFuture<Result<ProvisionAnswer, String>> {
            panic!("no bottle is missing")
        }
        fn discard(&self, _bottle: &str) -> BoxFuture<Result<bool, String>> {
            panic!("no bottle was made")
        }
    }

    /// The frontend frames and bus events.
    #[derive(Default)]
    struct Frames {
        sent: Mutex<Vec<(&'static str, String, Value)>>,
    }

    impl Frontend for Frames {
        fn emit(&self, channel: &str, payload: Value) {
            self.sent
                .lock()
                .unwrap()
                .push(("emit", channel.to_string(), payload));
        }
        fn bus(&self, event: &str, payload: Value) {
            self.sent
                .lock()
                .unwrap()
                .push(("bus", event.to_string(), payload));
        }
    }

    struct NoToast;

    impl Notifier for NoToast {
        fn notify(&self, _title: Option<&str>, _key: &'static str, _default: &'static str) {}
    }

    fn never<T: Send + Sync + 'static>() -> Lookup<T> {
        Arc::new(|| None)
    }

    fn found<T: Send + Sync + 'static>(ctx: T) -> Lookup<T> {
        let ctx = Arc::new(ctx);
        Arc::new(move || Some(Arc::clone(&ctx)))
    }

    /// Sources over `home` that find no installed context, with a shutdown of their own.
    fn sources(home: &Path, cm: Arc<FakeCm>) -> Sources {
        Sources {
            cm,
            bridge: never(),
            install: never(),
            maintenance: never(),
            bottle: never(),
            engine: never(),
            phase: Arc::new(|_| Err(gamelib_steambridge::ops::NOT_READY.to_string())),
            census: Arc::new(NoStores),
            user_home: home.join("home"),
            user_data: home.join("userData"),
            shutdown: Shutdown::new(),
        }
    }

    /// An install context over `frames` that is not on a Mac, so every op that reaches it is refused before any work.
    fn linux_install_ctx(frames: Arc<Frames>, home: &Path) -> InstallCtx {
        let mut ctx = crate::steambridge_dispatch::install_ctx(frames, Arc::new(NoToast), home);
        ctx.platform = "linux";
        ctx.shutdown = Shutdown::new();
        ctx
    }

    fn run_args() -> RunArgs {
        RunArgs {
            install_args: serde_json::Map::new(),
            force_windows_via_bottle: false,
        }
    }

    #[test]
    fn the_boot_install_fills_the_slot_once() {
        let _turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let home = FakeHome::new("bridge-orchestrator");
        let (user_home, user_data) = (home.root().join("home"), home.root().join("userData"));
        orchestrate::reset_for_test();
        assert!(install_orchestrator(&user_home, &user_data));
        let first = orchestrate::current().expect("installed");
        assert!(
            !install_orchestrator(&user_home, &user_data),
            "the first stays"
        );
        let second = orchestrate::current().expect("still installed");
        assert!(Arc::ptr_eq(&first, &second));
        orchestrate::reset_for_test();
    }

    /// Nothing is looked up, asked or read while the context is built.
    #[test]
    fn building_the_context_asks_nothing() {
        fn unasked<T>() -> Lookup<T> {
            Arc::new(|| panic!("a context was looked up at construction"))
        }
        let home = FakeHome::new("bridge-orchestrator");
        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.bridge = unasked();
        sources.install = unasked();
        sources.maintenance = unasked();
        sources.bottle = unasked();
        sources.engine = unasked();
        sources.phase = Arc::new(|_| panic!("the phase was read at construction"));
        sources.census = Arc::new(UnaskedStores);
        let _ctx = ctx_over(sources);
    }

    #[tokio::test]
    async fn an_unreachable_census_is_unknown_installs_never_none() {
        let home = FakeHome::new("bridge-orchestrator");
        let engine = crate::legendary_dispatch::tests::launch_over(home.root())
            .engine
            .clone();
        let app = "7601";
        let censuses: [Arc<dyn CensusProvider>; 2] = [Arc::new(NoStores), Arc::new(EmptyStores)];
        for census in censuses {
            let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
            sources.census = census;
            let engine = Arc::clone(&engine);
            sources.engine = Arc::new(move || Some(Arc::clone(&engine)));
            let ctx = ctx_over(sources);
            let read = ctx.removal.removal_facts(app).await.expect("read");
            assert_eq!(read.known_installs, None);
            assert!(!read.protected_roots.is_empty());
        }

        // A run built on it hands the install op unknown installs, which the removal guard refuses.
        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.engine = {
            let engine = Arc::clone(&engine);
            Arc::new(move || Some(Arc::clone(&engine)))
        };
        let mut ctx = ctx_over(sources);
        let ops = Arc::new(RecordedOps::default());
        ctx.ops = ops.clone();
        ctx.bottles = Arc::new(ReadyBottles);
        // The redist settings stay unreadable: the launch decision over a real engine context would probe this
        // machine's CrossOver.
        ctx.engine = Arc::new(ProdEnginePorts::new(|| None, Arc::new(OwnerBridgeStore)));
        ctx.settings = Arc::new(ProdSettingsSource::new(|| None, bottled_settings_facts));
        let run = cancel::begin(app);
        assert_eq!(
            run_install(&ctx, &run, run_args()).await,
            json!({ "status": "done" })
        );
        let removal = ops.removal.lock().unwrap().take().expect("the op ran");
        assert_eq!(removal.known_installs, None);
        assert_eq!(removal.self_key, "steam:7601");
    }

    #[tokio::test]
    async fn a_run_after_the_quit_began_answers_abort_and_calls_no_op() {
        let home = FakeHome::new("bridge-orchestrator");
        let cm = Arc::new(FakeCm::default());
        let shutdown = Shutdown::new();
        let mut sources = sources(home.root(), cm.clone());
        sources.shutdown = shutdown.clone();
        let mut ctx = ctx_over(sources);
        let ops = Arc::new(RecordedOps::default());
        ctx.ops = ops.clone();
        ctx.bottles = Arc::new(ReadyBottles);
        shutdown.token().cancel();
        let run = cancel::begin("7602");
        assert_eq!(
            run_install(&ctx, &run, run_args()).await,
            json!({ "status": "abort" })
        );
        assert!(ops.calls.lock().unwrap().is_empty());
        assert_eq!(
            *cm.calls.lock().unwrap(),
            ["acquire user-install 7602", "release 7"],
            "the lease port ran over the CM and gave the lease back"
        );
    }

    #[test]
    fn the_production_sources_register_on_the_app_wide_shutdown() {
        let src = include_str!("bridge_orchestrator.rs");
        let from = src.find("fn production(").expect("production");
        let body = &src[from..];
        let body = &body[..body.find("\n    }\n").expect("its closing brace")];
        assert!(
            body.contains("shutdown: shutdown::global().clone()"),
            "{body}"
        );

        let boot = include_str!("steambridge_dispatch.rs");
        let from = boot.find("fn install_steambridge(").expect("the boot");
        assert!(boot[from..].contains("crate::bridge_orchestrator::install_orchestrator("));
    }

    #[tokio::test]
    async fn the_install_ops_run_over_the_installed_contexts() {
        let home = FakeHome::new("bridge-orchestrator");
        let args = || InstallArgs {
            app_id: "7603".to_string(),
            install_args: serde_json::Map::new(),
            bottle_settings: None,
            redist_skipped: Some("none".to_string()),
            removal: RemovalFacts {
                known_installs: None,
                self_key: "steam:7603".to_string(),
                protected_roots: Vec::new(),
                protected_names: Vec::new(),
            },
        };
        let finish = || FinishArgs {
            app_id: "7603".to_string(),
        };

        let before = ctx_over(sources(home.root(), Arc::new(FakeCm::default())));
        let token = CancellationToken::new;
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());
        assert_eq!(before.ops.install(args(), token()).await, not_ready);
        assert_eq!(before.ops.finish(finish()).await, not_ready);

        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.bridge = found(crate::steambridge_dispatch::bridge_ctx(
            home.root(),
            home.root().join("steam_api.dll"),
            home.root().join("steam_api64.dll"),
        ));
        sources.install = found(linux_install_ctx(Arc::new(Frames::default()), home.root()));
        let ctx = ctx_over(sources);
        assert_eq!(
            ctx.ops.install(args(), token()).await,
            Err("steambridge_install:not-macos".to_string())
        );
        assert_eq!(ctx.ops.finish(finish()).await, Ok(json!({ "sent": false })));
    }

    /// 97.1 SC3 (D-15): the payload the port builds by hand is the one the op's strict decode takes, and each value arrives in its
    /// own field. A mismatch would only be a log line in the app. The host is quitting, so no step runs.
    #[test]
    fn the_prefetch_port_hands_the_op_the_app_the_wrapper_and_the_markers() {
        use crate::steambridge_dispatch::tests::{install_quitting_prefetch_host, turn};
        let _turn = turn();
        let home = FakeHome::new("bridge-orchestrator-prefetch");
        let ctx = ctx_over(sources(home.root(), Arc::new(FakeCm::default())));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let prefetch = |app_id: &str, wrapper: &str, markers: &[&str]| {
            let markers: Vec<String> = markers.iter().map(|m| m.to_string()).collect();
            runtime.block_on(ctx.ops.drm_prefetch(app_id, wrapper, &markers))
        };

        gamelib_steambridge::drm::prefetch::reset_for_test();
        assert_eq!(
            prefetch("219990", "steamstub", &[]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );

        install_quitting_prefetch_host(home.root());
        let not_applicable = Ok(json!({ "status": "not-applicable" }));
        assert_eq!(prefetch("219990", "none", &[]), not_applicable);
        assert_eq!(prefetch("219990", "steamstub", &["CEG"]), not_applicable);
        let refused = prefetch("not-an-id", "steamstub", &[]).expect("a reply");
        assert_eq!(refused["step"], "component-missing", "{refused}");
        // Every argument passed: only the quit stopped it.
        assert_eq!(
            prefetch("219990", "steamstub", &[]),
            Ok(json!({
                "status": "error",
                "cause": gamelib_steambridge::drm::prefetch::ABORTED_CAUSE,
            }))
        );
        gamelib_steambridge::drm::prefetch::reset_for_test();
    }

    #[tokio::test]
    async fn a_status_reaches_the_renderer_and_the_bus_and_a_setup_push_only_the_renderer() {
        let home = FakeHome::new("bridge-orchestrator");
        let frames = Arc::new(Frames::default());
        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.install = found(linux_install_ctx(frames.clone(), home.root()));
        let ctx = ctx_over(sources);
        ctx.events
            .status("7604", "engine-download", Some("creating-bottle"));
        ctx.events.done("7604");
        ctx.events.setup_required(json!({ "appName": "7604" }));
        let busy = json!({ "appName": "7604", "runner": "steam", "status": "engine-download",
                           "context": "creating-bottle" });
        let done = json!({ "appName": "7604", "runner": "steam", "status": "done" });
        let channel = "gameStatusUpdate".to_string();
        assert_eq!(
            *frames.sent.lock().unwrap(),
            [
                ("emit", channel.clone(), json!([busy])),
                ("bus", channel.clone(), busy),
                ("emit", channel.clone(), json!([done])),
                ("bus", channel, done),
                (
                    "emit",
                    "steamBridgeSetupRequired".to_string(),
                    json!([{ "appName": "7604" }])
                ),
            ]
        );
    }

    /// The cancel-before-register window: the first fan-out found nothing, so the op is told again.
    #[tokio::test]
    async fn a_cancel_that_beat_the_ops_registration_is_fanned_out_again() {
        struct Counting {
            tracked: AtomicUsize,
            answer: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        }
        impl FanOut for Counting {
            fn cancel_depot_run(&self, _app_id: &str) {}
            fn cancel_tracked_ops(&self, _app_id: &str) {
                if self.tracked.fetch_add(1, Ordering::SeqCst) == 1 {
                    if let Some(answer) = self.answer.lock().unwrap().take() {
                        let _ = answer.send(());
                    }
                }
            }
            fn cancel_provision(&self, _cancel_id: &str) {}
            fn cancel_engine_download(&self, _cancel_id: &str) {}
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let fan_out = Arc::new(Counting {
            tracked: AtomicUsize::new(0),
            answer: Mutex::new(Some(tx)),
        });
        let cancel = CancellationToken::new();
        cancel.cancel();
        let op: BoxFuture<Result<Value, String>> = Box::pin(async move {
            let _ = rx.await;
            Ok(Value::Null)
        });
        let reply = reissuing(fan_out.clone(), "7605".to_string(), cancel, op);
        let answered = tokio::time::timeout(Duration::from_secs(5), reply).await;
        assert_eq!(answered.expect("answered"), Ok(Value::Null));
        assert!(fan_out.tracked.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn the_session_phase_port_reads_the_sessions_answer_and_a_torn_down_run_is_running() {
        let home = FakeHome::new("bridge-orchestrator");
        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.phase = Arc::new(|app| match app {
            "7610" => Ok(json!({ "phase": "running", "launching": false })),
            "7611" => Ok(json!({ "phase": null, "launching": false })),
            _ => Err(gamelib_steambridge::ops::NOT_READY.to_string()),
        });
        let ctx = ctx_over(sources);
        let idle = Ok(json!({ "phase": null, "launching": false }));
        assert_eq!(
            ctx.phases.read("7610").await,
            Ok(json!({ "phase": "running", "launching": false }))
        );
        let run = cancel::begin("7611");
        assert_eq!(ctx.phases.read("7611").await, idle, "a live run is no game");
        assert!(cancel::cancel_app("7611"));
        assert_eq!(
            ctx.phases.read("7611").await,
            Ok(json!({ "phase": "tearing-down", "launching": false }))
        );
        drop(run);
        assert_eq!(ctx.phases.read("7611").await, idle);
        // An unreadable session stays unknown, which the driver takes as running.
        assert_eq!(
            ctx.phases.read("7612").await,
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );

        let src = include_str!("bridge_orchestrator.rs");
        let from = src.find("fn production(").expect("production");
        assert!(src[from..].contains("session::ops::phase_read"));
    }

    /// A download that lasts until it is cancelled.
    struct HangingFetch {
        started: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    }

    impl Fetch for HangingFetch {
        fn get(&self, _req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
            Box::pin(async { Err(FetchError::Network) })
        }
        fn download<'a>(
            &'a self,
            _req: FetchRequest,
            _dest: &'a Path,
            _progress: &'a (dyn Fn(Progress) + Send + Sync),
            cancel: CancellationToken,
        ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
            if let Some(started) = self.started.lock().unwrap().take() {
                let _ = started.send(());
            }
            Box::pin(async move {
                cancel.cancelled().await;
                Err(FetchError::Aborted)
            })
        }
    }

    /// Answers the built-in engine as the decision and leaves the download to the fill under test.
    struct PinnedDecision(Arc<dyn EngineCreation>);

    impl EngineCreation for PinnedDecision {
        fn decide_creation(&self, _app_id: &str) -> BoxFuture<Result<Value, String>> {
            let pin = self.0.current_pin_id();
            ready(Ok(
                json!({ "decision": { "kind": "pinned", "pin": { "id": pin } } }),
            ))
        }
        fn current_pin_id(&self) -> String {
            self.0.current_pin_id()
        }
        fn ensure(&self, pin: &str, app: &str, cancel_id: &str) -> BoxFuture<EngineDownload> {
            self.0.ensure(pin, app, cancel_id)
        }
    }

    /// No bottle is there, and the run ends before one is made.
    struct MissingBottles;

    impl Bottles for MissingBottles {
        fn is_ready(&self, _bottle: &str) -> bool {
            false
        }
        fn provision(
            &self,
            _request: ProvisionRequest,
        ) -> BoxFuture<Result<ProvisionAnswer, String>> {
            panic!("a cancelled download makes no bottle")
        }
        fn discard(&self, _bottle: &str) -> BoxFuture<Result<bool, String>> {
            panic!("no bottle was made")
        }
    }

    #[tokio::test]
    async fn cancelling_a_run_cancels_its_built_in_engine_download() {
        let home = FakeHome::new("bridge-orchestrator");
        let root = home.root();
        let (started, on_start) = tokio::sync::oneshot::channel();
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                EnginePlatform::Mac,
                EnginePaths {
                    app_folder: root.to_path_buf(),
                    user_data: root.join("userData"),
                    tools_path: root.join("tools"),
                    user_home: root.join("home"),
                    temp: root.join("temp"),
                },
                Shutdown::new(),
            )
            .with_online(true)
            .with_fetch(Arc::new(HangingFetch {
                started: Mutex::new(Some(started)),
            })),
        );
        let mut sources = sources(root, Arc::new(FakeCm::default()));
        sources.engine = Arc::new(move || Some(Arc::clone(&engine)));
        let mut ctx = ctx_over(sources);
        assert!(!ctx.creation.current_pin_id().is_empty());
        ctx.creation = Arc::new(PinnedDecision(Arc::clone(&ctx.creation)));
        ctx.bottles = Arc::new(MissingBottles);

        let run = cancel::begin("7613");
        let cancelled = async {
            on_start.await.expect("the download started");
            assert!(cancel::cancel_app("7613"));
        };
        let both = async { tokio::join!(run_install(&ctx, &run, run_args()), cancelled) };
        let (answer, ()) = tokio::time::timeout(Duration::from_secs(20), both)
            .await
            .expect("the cancel ended the download");
        assert_eq!(answer, json!({ "status": "abort" }));
    }

    /// Records the engine ops the bottle context asks for and answers each as failed.
    #[derive(Default)]
    struct RecordedEngine {
        ops: Mutex<Vec<String>>,
    }

    impl BridgeEngine for RecordedEngine {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.ops.lock().unwrap().push(op.to_string());
            Err(format!("{op}:fake"))
        }
    }

    #[tokio::test]
    async fn the_bottle_port_runs_over_the_installed_bottle_context() {
        let home = FakeHome::new("bridge-orchestrator");
        let name = "GameLibSteamBridge-7614";
        let request = || ProvisionRequest {
            bottle_name: name.to_string(),
            ..ProvisionRequest::default()
        };
        let not_ready = gamelib_steambridge::ops::NOT_READY.to_string();

        let before = ctx_over(sources(home.root(), Arc::new(FakeCm::default())));
        assert!(before
            .bottles
            .provision(request())
            .await
            .is_err_and(|e| e == not_ready));
        assert_eq!(before.bottles.discard(name).await, Err(not_ready));

        let engine = Arc::new(RecordedEngine::default());
        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        let user_home = sources.user_home.clone();
        sources.bottle = found(BottleCtx::new(
            engine.clone(),
            user_home.clone(),
            Shutdown::new(),
        ));
        let ctx = ctx_over(sources);
        assert!(!ctx.bottles.is_ready(name));
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(&user_home, name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), b"").unwrap();
        assert!(ctx.bottles.is_ready(name));

        assert!(ctx.bottles.provision(request()).await.is_ok());
        assert_eq!(ctx.bottles.discard(name).await, Ok(false), "not made here");
        ctx.fan_out.cancel_provision("provision-7614");
        let asked = || {
            let ops = engine.ops.lock().unwrap();
            ops.iter().any(|op| op == "engine_bottle_cancel_create")
        };
        for _ in 0..500 {
            if asked() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(asked(), "{:?}", engine.ops.lock().unwrap());
    }

    #[tokio::test]
    async fn verify_and_update_run_over_the_installed_contexts() {
        let home = FakeHome::new("bridge-orchestrator");
        let verify = || VerifyArgs {
            app_id: "7615".to_string(),
            running: false,
            busy: false,
            bottle_settings: None,
            redist_skipped: Some("none".to_string()),
        };
        let update = || -> UpdateArgs {
            serde_json::from_value(
                json!({ "appId": "7615", "running": false, "redistSkipped": "none" }),
            )
            .expect("update args")
        };
        let token = CancellationToken::new;
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());

        let before = ctx_over(sources(home.root(), Arc::new(FakeCm::default())));
        assert_eq!(
            before.maintenance.verify(verify(), token()).await,
            not_ready
        );
        assert_eq!(
            before.maintenance.update(update(), token()).await,
            not_ready
        );

        let mut sources = sources(home.root(), Arc::new(FakeCm::default()));
        sources.bridge = found(crate::steambridge_dispatch::bridge_ctx(
            home.root(),
            home.root().join("steam_api.dll"),
            home.root().join("steam_api64.dll"),
        ));
        sources.install = found(linux_install_ctx(Arc::new(Frames::default()), home.root()));
        sources.maintenance = found(crate::steambridge_dispatch::maintenance_ctx());
        let ctx = ctx_over(sources);
        assert_eq!(
            ctx.maintenance.verify(verify(), token()).await,
            Err("steambridge_verify:not-macos".to_string())
        );
        assert_eq!(
            ctx.maintenance.update(update(), token()).await,
            Err("steambridge_update:not-macos".to_string())
        );
    }

    /// Records the forced marks; every run event and failed mark is the driver's own business.
    #[derive(Default)]
    struct Marks {
        forced: Mutex<Vec<String>>,
    }

    impl RunVerdicts for Marks {
        fn mark_bridge_failed(&self, _app_id: &str) -> BoxFuture<()> {
            ready(())
        }
        fn mark_forced_windows(&self, app_id: &str) -> BoxFuture<()> {
            self.forced.lock().unwrap().push(app_id.to_string());
            ready(())
        }
    }

    /// Answers the install op with one scripted result.
    struct Answering(Value);

    impl InstallOps for Answering {
        fn install(
            &self,
            _args: InstallArgs,
            _cancel: CancellationToken,
        ) -> BoxFuture<Result<Value, String>> {
            ready(Ok(json!({ "result": self.0, "drmPrefetch": null })))
        }
        fn finish(&self, _args: FinishArgs) -> BoxFuture<Result<Value, String>> {
            ready(Ok(json!({ "sent": true })))
        }
        fn drm_prefetch(
            &self,
            _app_id: &str,
            _drm_wrapper: &str,
            _ceg_markers: &[String],
        ) -> BoxFuture<Result<Value, String>> {
            ready(Ok(Value::Null))
        }
    }

    #[test]
    fn a_forced_install_is_marked_only_when_it_finished_and_was_not_deferred() {
        let home = FakeHome::new("bridge-orchestrator");
        for (app, forced, result, marked) in [
            ("7620", true, json!({ "status": "done" }), true),
            (
                "7621",
                true,
                json!({ "status": "done", "deferredToSetup": true }),
                false,
            ),
            (
                "7622",
                true,
                json!({ "status": "error", "error": "no" }),
                false,
            ),
            ("7623", true, json!({ "status": "abort" }), false),
            ("7624", false, json!({ "status": "done" }), false),
        ] {
            let marks = Arc::new(Marks::default());
            let mut ctx = ctx_over(sources(home.root(), Arc::new(FakeCm::default())));
            ctx.ops = Arc::new(Answering(result.clone()));
            ctx.bottles = Arc::new(ReadyBottles);
            ctx.engine = Arc::new(ProdEnginePorts::new(|| None, Arc::new(OwnerBridgeStore)));
            ctx.settings = Arc::new(ProdSettingsSource::new(|| None, bottled_settings_facts));
            ctx.verdicts = marks.clone();
            let runs = QueueRuns {
                ctx: Arc::new(move || Some(ctx.clone())),
                in_flight: GamesInFlight::default(),
            };
            let args = RunArgs {
                install_args: serde_json::Map::new(),
                force_windows_via_bottle: forced,
            };
            let answered =
                tauri::async_runtime::block_on(runs.install(Arc::new(cancel::begin(app)), args));
            assert_eq!(
                answered.map(|answer| answer["status"].clone()),
                Ok(result["status"].clone())
            );
            let expected: &[&str] = if marked { &[app] } else { &[] };
            assert_eq!(*marks.forced.lock().unwrap(), expected, "{app}");
        }
    }

    #[test]
    fn a_title_is_busy_under_a_claim_or_a_flight_no_queued_run_can_join() {
        let none: [String; 0] = [];
        let app = ["7626".to_string()];
        // A bridge op that is not an orchestrated run is an uninstall.
        assert!(held_by_another(false, &app, &none, "7626"));
        // An install, update or verify is joined.
        assert!(!held_by_another(false, &app, &app, "7626"));
        assert!(!held_by_another(false, &none, &none, "7626"));
        assert!(
            !held_by_another(false, &app, &none, "7627"),
            "another title"
        );
        // An uninstall or a move holds its claim whatever the lists say.
        assert!(held_by_another(true, &none, &none, "7626"));
        assert!(held_by_another(true, &app, &app, "7626"));
    }

    #[test]
    fn the_queue_is_told_a_claimed_game_is_busy() {
        let runs = QueueRuns {
            ctx: Arc::new(|| None),
            in_flight: GamesInFlight::default(),
        };
        assert!(!runs.busy("7628"));
        let claim = runs
            .in_flight
            .claim(gamelib_app::uninstall::Runner::Steam, "7628");
        assert!(runs.busy("7628"));
        drop(claim);
        assert!(!runs.busy("7628"));
    }

    #[test]
    fn a_run_with_no_installed_context_answers_the_bridges_word() {
        let runs = QueueRuns {
            ctx: Arc::new(|| None),
            in_flight: GamesInFlight::default(),
        };
        let args = RunArgs {
            install_args: serde_json::Map::new(),
            force_windows_via_bottle: false,
        };
        assert_eq!(
            tauri::async_runtime::block_on(runs.install(Arc::new(cancel::begin("7625")), args)),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    /// The removal's ports, answering each channel from a recorded case and keeping the calls in order.
    #[derive(Default)]
    struct Recording {
        replies: Mutex<std::collections::HashMap<String, std::collections::VecDeque<Value>>>,
        calls: Mutex<Vec<String>>,
    }

    impl Recording {
        fn of(step: &Value) -> Arc<Recording> {
            let recording = Recording::default();
            for call in step["rust"].as_array().expect("the recorded calls") {
                let channel = call["channel"].as_str().expect("a channel").to_string();
                recording
                    .replies
                    .lock()
                    .unwrap()
                    .entry(channel)
                    .or_default()
                    .push_back(call.clone());
            }
            Arc::new(recording)
        }

        fn answer(&self, channel: &str) -> Result<Value, String> {
            self.calls.lock().unwrap().push(channel.to_string());
            let call = self
                .replies
                .lock()
                .unwrap()
                .get_mut(channel)
                .and_then(std::collections::VecDeque::pop_front)
                .unwrap_or_else(|| panic!("an unrecorded {channel}"));
            match call.get("reject").and_then(Value::as_str) {
                Some(word) => Err(word.to_string()),
                None => Ok(call["reply"].clone()),
            }
        }
    }

    impl PollOps for Recording {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.answer(op)
        }
    }

    impl SafetyOps for Recording {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.answer(op)
        }
    }

    impl LibOwner for Recording {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.answer(op)
        }
        fn entry(&self, _app_id: &str) -> Option<Value> {
            None
        }
    }

    /// Every recorded `removeDemotedNativeOrphan`, through the three gates and the removal.
    #[test]
    fn each_recorded_orphan_case_replays_through_the_removal() {
        const DIR: &str = "crates/gamelib-steambridge/tests/fixtures/golden/native_orphan";
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(DIR);
        let home = FakeHome::new("bridge-orchestrator");
        let mut replayed = 0;
        for file in std::fs::read_dir(dir).expect("the family") {
            let path = file.expect("a file").path();
            if path.ends_with("MANIFEST.json") {
                continue;
            }
            let case: Value =
                serde_json::from_slice(&std::fs::read(&path).expect("a case")).expect("json");
            let name = case["case"].as_str().expect("a name");
            let app = case["seed"]["config"]["appId"].as_str().expect("an app");
            let mac_arch = case["seed"]["stores"]["steam_metadata"][app].get("mac_arch");
            for step in case["steps"].as_array().expect("steps") {
                let recording = Recording::of(step);
                let apple_silicon = step["input"]["appleSilicon"] == true;
                let inputs = RemovalInputs {
                    roots: PollRoots {
                        steam_root: home.root().join("Steam").display().to_string(),
                        bottle_steamapps_root: None,
                        bridge_steamapps_root: None,
                    },
                    bridge_authoritative: false,
                    known_installs: Some(Vec::new()),
                    protected_roots: Vec::new(),
                };
                let mut depot = crate::steaminstall_dispatch::tests::refusing_ctx(home.root());
                depot.poll = recording.clone();
                depot.safety = recording.clone();
                depot.owner = recording.clone();
                let gated = route::demoted_native_orphan_gates(apple_silicon, mac_arch, || {
                    PollOps::op(&*recording, "steampoll_acf_read_state", Value::Null).ok()
                });
                let removed = remove_orphan_over(app, gated, || Ok((depot, inputs)));

                let recorded: Vec<&str> = step["rust"]
                    .as_array()
                    .expect("calls")
                    .iter()
                    .map(|call| call["channel"].as_str().expect("a channel"))
                    .collect();
                assert_eq!(*recording.calls.lock().unwrap(), recorded, "{name}");
                let failed = step["result"]["warnings"]
                    .as_array()
                    .expect("warnings")
                    .iter()
                    .any(|w| {
                        w.as_str()
                            .is_some_and(|w| w.contains("removeDemotedNativeOrphan failed"))
                    });
                assert_eq!(removed.is_err(), failed, "{name}: {removed:?}");
                replayed += 1;
            }
        }
        assert!(replayed >= 14, "{replayed}");
    }

    #[test]
    fn an_app_past_no_gate_asks_for_no_port() {
        assert_eq!(
            remove_orphan_over("7626", false, || panic!("a port was asked for")),
            Ok(())
        );
    }
}
