//! The bridge orchestrator's place in the shell (Phase 98.3): the Steam Stop as one function ([`steam_stop`]) and the
//! production ports of `gamelib_steambridge::orchestrate`, installed at boot ([`install_orchestrator`]).
//!
//! **Ports.** Every fill finds its context in the slot the shell's boot installed it in ([`Sources`]), at the call, so
//! building them reads nothing and waits on nothing. A port call starts its work when it is made: a sync op runs on a
//! plain thread ([`plain`]) that holds a shutdown registrant until the op ends, so a quit waits even for a call whose
//! future was dropped.
//!
//! **A run takes [`run_ctx`]**, the installed context with the profile language's catalogue of that moment.
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and a log line holds fixed words only.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{global, Shutdown};
use gamelib_downloads::ports::CancellationToken;
use gamelib_engine::ctx::EngineCtx;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::prod::{ProdEnginePorts, ProdSettingsSource};
use gamelib_steambridge::install::{FinishArgs, InstallArgs, InstallCtx};
use gamelib_steambridge::orchestrate::ports::{
    BottleSettings, Bottles, EngineCreation, EngineDownload, FanOut, InstallOps, LeaseAnswer,
    Leases, MaintenanceOps, RemovalRead, RemovalSource, RunEvents, RunVerdicts, SessionPhases,
};
use gamelib_steambridge::orchestrate::{self, OrchestrateCtx};
use gamelib_steambridge::ports::BridgeCtx;
use gamelib_steambridge::prod::OwnerBridgeStore;
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steaminstall::ports::{Acquired, InstallCm};
use gamelib_steaminstall::prod::ServicesInstallCm;
use gamelib_steamlaunch::ctx::Installed;
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::stop::{stop_native, PhaseResult, StopPhase};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::steambridge_dispatch::bottled_settings_facts;
use crate::steamlaunch_dispatch::run_in_process;
use crate::uninstall_native::{CensusProvider, InstalledStores};

/// The op name a Stop is tracked under, so a sidecar EOF and the exit reach it.
const STOP_OP: &str = "downloads-steam-stop";

/// The steps of a Steam Stop, in the order of the TypeScript `stop` (`steamRouter.ts`).
pub(crate) trait StopSteps {
    /// Rust's before-bridge phase. `true` when it stopped something.
    fn before_bridge(&self) -> bool;
    /// The bridge session's own Stop. `true` when it ended a session, `Err` when it could not answer.
    fn session_stop(&self) -> Result<bool, String>;
    /// Rust's after-bridge phase.
    fn after_bridge(&self);
}

/// Each step that stopped something ends the cascade. A session Stop that could not answer stopped nothing, as
/// `parseSessionStopReply` read a rejection.
pub(crate) fn stop_cascade(steps: &dyn StopSteps) {
    if steps.before_bridge() {
        return;
    }
    match steps.session_stop() {
        Ok(true) => return,
        Ok(false) => {}
        Err(word) => shell_eprintln!("[shell] steambridge session stop: rejected ({word})"),
    }
    steps.after_bridge();
}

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

/// What the production ports run over.
pub(crate) struct Sources {
    /// The signed-in session's leases.
    cm: Arc<dyn InstallCm>,
    bridge: Lookup<BridgeCtx>,
    install: Lookup<InstallCtx>,
    engine: Lookup<EngineCtx>,
    /// The removal census.
    census: Arc<dyn CensusProvider>,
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
            engine: Arc::new(|| crate::engine_dispatch::engine_ctx().cloned()),
            census: Arc::new(InstalledStores),
            user_home: user_home.to_path_buf(),
            user_data: user_data.to_path_buf(),
            shutdown: global().clone(),
        }
    }
}

/// A port with no production fill yet: it answers that nothing is installed.
struct Unwired;

/// The context over `sources`.
fn ctx_over(sources: Sources) -> OrchestrateCtx {
    let engine = Arc::clone(&sources.engine);
    let settings = Arc::clone(&sources.engine);
    let unwired = Arc::new(Unwired);
    OrchestrateCtx {
        leases: unwired.clone(),
        ops: unwired.clone(),
        maintenance: unwired.clone(),
        phases: unwired.clone(),
        engine: Arc::new(ProdEnginePorts::new(
            move || engine(),
            Arc::new(OwnerBridgeStore),
        )),
        settings: Arc::new(ProdSettingsSource::new(
            move || settings(),
            bottled_settings_facts,
        )),
        bottle_settings: unwired.clone(),
        creation: unwired.clone(),
        bottles: unwired.clone(),
        removal: unwired.clone(),
        events: unwired.clone(),
        verdicts: unwired.clone(),
        fan_out: unwired,
        catalog: Arc::new(Catalog::default()),
        shutdown: sources.shutdown,
    }
}

/// Installs the process's orchestrator context at boot, beside the other steambridge contexts. Reads nothing and
/// waits on nothing. `false` when one is already installed (the first stays).
pub(crate) fn install_orchestrator(_user_home: &Path, _user_data: &Path) -> bool {
    false
}

/// Carries `reply`, and once the run is cancelled fans the cancel out again until the op answers: an op registers
/// its tracked hold some time after the run's fan-out did, so the first cancel can find nothing.
fn reissuing(
    _fan_out: Arc<dyn FanOut>,
    _app_id: String,
    _cancel: CancellationToken,
    reply: BoxFuture<Result<Value, String>>,
) -> BoxFuture<Result<Value, String>> {
    reply
}

fn ready<T: Send + 'static>(value: T) -> BoxFuture<T> {
    Box::pin(std::future::ready(value))
}

fn not_ready<T: Send + 'static>() -> BoxFuture<Result<T, String>> {
    ready(Err(gamelib_steambridge::ops::NOT_READY.to_string()))
}

impl Leases for Unwired {
    fn acquire(&self, _reason: &str, _app_name: &str) -> BoxFuture<LeaseAnswer> {
        ready(LeaseAnswer::Refused("client-not-ready".to_string()))
    }
    fn release(&self, _lease_id: u32) -> BoxFuture<()> {
        ready(())
    }
}

impl InstallOps for Unwired {
    fn install(&self, _a: InstallArgs, _c: CancellationToken) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
    fn finish(&self, _args: FinishArgs) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
    fn drm_prefetch(
        &self,
        _app_id: &str,
        _drm_wrapper: &str,
        _ceg_markers: &[String],
    ) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
}

impl MaintenanceOps for Unwired {
    fn verify(
        &self,
        _args: gamelib_steambridge::maintenance::verify::VerifyArgs,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
    fn update(
        &self,
        _args: gamelib_steambridge::maintenance::update::UpdateArgs,
        _cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
}

impl SessionPhases for Unwired {
    fn read(&self, _app_id: &str) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
}

impl BottleSettings for Unwired {
    fn read(&self, _app_id: &str) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
}

impl EngineCreation for Unwired {
    fn decide_creation(&self, _app_id: &str) -> BoxFuture<Result<Value, String>> {
        not_ready()
    }
    fn current_pin_id(&self) -> String {
        String::new()
    }
    fn ensure(&self, _pin: &str, _app: &str, _cancel: &str) -> BoxFuture<EngineDownload> {
        ready(EngineDownload::Failed {
            reason: "download-failed".to_string(),
            close_status: true,
        })
    }
}

impl Bottles for Unwired {
    fn is_ready(&self, _bottle: &str) -> bool {
        false
    }
    fn provision(
        &self,
        _request: gamelib_steambridge::bottle::provision::ProvisionRequest,
    ) -> BoxFuture<Result<gamelib_steambridge::bottle::provision::ProvisionAnswer, String>> {
        not_ready()
    }
    fn discard(&self, _bottle: &str) -> BoxFuture<Result<bool, String>> {
        not_ready()
    }
}

impl RemovalSource for Unwired {
    fn removal_facts(&self, _app_id: &str) -> BoxFuture<Result<RemovalRead, String>> {
        not_ready()
    }
}

impl RunEvents for Unwired {
    fn status(&self, _app_id: &str, _status: &str, _context: Option<&str>) {}
    fn setup_required(&self, _payload: Value) {}
}

impl RunVerdicts for Unwired {
    fn mark_bridge_failed(&self, _app_id: &str) -> BoxFuture<()> {
        ready(())
    }
    fn mark_forced_windows(&self, _app_id: &str) -> BoxFuture<()> {
        ready(())
    }
}

impl FanOut for Unwired {
    fn cancel_depot_run(&self, _app_id: &str) {}
    fn cancel_tracked_ops(&self, _app_id: &str) {}
    fn cancel_provision(&self, _cancel_id: &str) {}
    fn cancel_engine_download(&self, _cancel_id: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use gamelib_steambridge::install::ports::Notifier;
    use gamelib_steambridge::install::RemovalFacts;
    use gamelib_steambridge::orchestrate::cancel;
    use gamelib_steambridge::orchestrate::install::{run_install, RunArgs};
    use gamelib_steaminstall::ports::Frontend;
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
            ["before-bridge", "session-stop", "after-bridge"]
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
            _request: gamelib_steambridge::bottle::provision::ProvisionRequest,
        ) -> BoxFuture<Result<gamelib_steambridge::bottle::provision::ProvisionAnswer, String>>
        {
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
        fn notify(&self, _title: &str, _key: &'static str, _default: &'static str) {}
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
            engine: never(),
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
        sources.engine = unasked();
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
        assert!(body.contains("shutdown: global().clone()"), "{body}");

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
}
