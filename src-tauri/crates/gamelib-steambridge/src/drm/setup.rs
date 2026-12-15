//! The DRM launch setup, the orchestrator (`drmLaunchSetup.ts`, Phase 97.1-09; D-09, D-12, D-13, STM-05).
//!
//! Called on every DRM-mode launch, before the shim placement. [`run_setup`] runs the TypeScript's steps in the TypeScript's
//! order over the 97.1 modules (through [`DrmSteps`]): the Mac Steam check, the CrossOver allowlist, the component, the runner,
//! the Valve client and the bottle stage. Cheap local checks come first, so a user without Mac Steam running or on an unlisted
//! CrossOver downloads nothing; the component precedes the runner because the runner installs the component's builtins; the
//! stage comes last because it needs both runner and client.
//!
//! **Failure stays on the DRM path (D-12).** Every failure answers its [`DrmStep`] and sends one
//! [`notify_drm_mode_failed`] notice (the dialog and toast once per `(app, step)`, the log line every time). A failure never
//! reroutes the launch and never records the bridge as failed for the session: it stops here, with its notice. The notice is
//! the Rust setup's own (the TypeScript's launch body sent it; there is no second sender now).
//!
//! **The runner registry.** A success registers `RunnerEntry { kind: Drm, settings }` for the app, only when the runner
//! changed. `unsupported-crossover`, `runner-clone` and `runner-patch` clear the app's registered runner; a launch whose mode is
//! not `steamclient-layer` clears a stale DRM runner and answers `NotApplicable` (a title whose exe lost `.bind` must not keep
//! the clone); every other failure leaves the registry as it was.
//!
//! **Wineservers.** A runner change ends the PREVIOUS runner's wineserver (a clone never joins a stock wineserver or the
//! reverse), before the new runner is registered. The stock CrossOver wineserver is ended on every launch: the engine
//! pre-flight's `wine --demo-status` probe boots it without the launch's sync environment and a client that meets it exits at
//! once with no output (Pitfall 5).
//!
//! **Progress and the single `done`.** Progress goes out as `{ appName, runner: 'steam', status: 'drm-setup', context }`,
//! with only the two fixed contexts [`DRM_PROGRESS_CONTEXT`], deduplicated. The Steam launch never reaches the launcher's own
//! `done`, so a failure after any progress frame ends the card's status itself with exactly one `{ status: 'done' }`
//! ([`send_launch_done`]); the caller must not send a second (Pitfall 7).
//!
//! **Concurrency (STM-05, resolved explicit).** Concurrent [`run_setup`] calls for one app share one flight
//! ([`SetupFlights`]): one set of sub-step calls, one answer. The flight holds one [`SETUP_REGISTRANT`] registrant for its whole
//! duration and races the shutdown token through every sub-step; a setup started once shutdown has begun answers
//! [`DrmSetupResult::Aborted`] without calling a sub-step, and one the token ends mid-way registers no runner.
//!
//! [`ensure_downloads`] is the half the install-time prefetch runs (steps 2 to 5 only: no Mac Steam check, no bottle touched,
//! no runner registered; D-15).
//!
//! **Pass-through members.** [`DrmLaunchReady`] holds each sub-step's own typed answer. [`DrmLaunchReady::to_json`] writes the
//! camelCase wire shape the goldens hold, in which a pass-through member is written by the fields that identify it (the
//! sub-steps' full answers are pinned by their own families).

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_core::shutdown::Shutdown;
use serde_json::{json, Value};
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use super::component::ComponentReady;
use super::env::DRM_LAUNCH_FORM;
use super::mode::{drm_step_error, DrmStep, DrmStepError};
use super::paths::build_drm_paths;
use super::stage::{StageInput, StageOk};
use super::steps::DrmSteps;
use super::valve_client::ValveClientReady;
use crate::clone::build::CloneOutcome;
use crate::clone::detect::CrossoverAllowed;
use crate::clone::fs::dirname;
use crate::clone::verify::{RunnerReady, RunnerSource};
use crate::drm_stamp::Wrapper;
use crate::head::notices::{notify_drm_mode_failed, send_launch_done};
use crate::head::ports::NoticePorts;
use crate::head::settings::RunnerRegistry;
use crate::install::root::resolve_bridge_mode;
use crate::verdict::BridgeMode;
use crate::walk::lexical_resolve;

/// The orchestrator's stage names, used in logs; distinct from the [`DrmStep`] a failure answers.
pub const DRM_SETUP_STEPS: [&str; 6] = [
    "steam-check",
    "crossover-allowlist",
    "component",
    "runner",
    "valve-client",
    "bottle-stage",
];

const STAGE_STEAM_CHECK: &str = DRM_SETUP_STEPS[0];
const STAGE_CROSSOVER: &str = DRM_SETUP_STEPS[1];
const STAGE_COMPONENT: &str = DRM_SETUP_STEPS[2];
const STAGE_RUNNER: &str = DRM_SETUP_STEPS[3];
const STAGE_VALVE: &str = DRM_SETUP_STEPS[4];
const STAGE_BOTTLE: &str = DRM_SETUP_STEPS[5];

/// The two progress contexts: the component download and the runner clone both report `Compatibility runner` (the component
/// is the runner's builtins); the Valve download reports `Steam client files`. Constants with no game- or network-supplied
/// text.
pub struct DrmProgressContext {
    pub runner: &'static str,
    pub valve_client: &'static str,
}

pub const DRM_PROGRESS_CONTEXT: DrmProgressContext = DrmProgressContext {
    runner: "Compatibility runner",
    valve_client: "Steam client files",
};

/// The bound of the Mac Steam probe (`MAC_STEAM_PROBE_TIMEOUT_MS`).
pub const MAC_STEAM_PROBE_TIMEOUT_MS: u64 = 5000;

/// The bound of a wineserver end (`DRM_END_SESSION_TIMEOUT_MS`).
pub const DRM_END_SESSION_TIMEOUT_MS: u64 = 15_000;

/// The name a setup in flight is registered under with the shutdown registry, for exactly its duration.
pub const SETUP_REGISTRANT: &str = "steambridge-drm";

/// What the setup is asked to do (`DrmLaunchSetupInput`).
#[derive(Debug, Clone)]
pub struct DrmSetupArgs {
    /// The Steam app id: one to ten digits.
    pub app_id: String,
    /// GameLib's app folder (`<appFolder>/steam-bridge/drm/...` holds everything the setup fetches or builds).
    pub app_folder: PathBuf,
    /// The app's own bridge bottle, `GameLibSteamBridge-<appId>`.
    pub bottle_name: String,
    pub exe_path: PathBuf,
    pub install_root: PathBuf,
    pub installdir: String,
    /// What the exe scan said (`None` when it did not read).
    pub wrapper: Option<Wrapper>,
    /// The CEG markers the scan found; any makes the exe a CEG title, which never takes the DRM mode.
    pub ceg_markers: Vec<String>,
    /// The exe that carries `.bind` when it is not `exe_path` (the Unreal Shipping exe).
    pub drm_exe: Option<PathBuf>,
}

/// The steamclient-layer launch is ready (`DrmLaunchReady`).
#[derive(Debug, Clone, PartialEq)]
pub struct DrmLaunchReady {
    pub app_id: String,
    pub crossover: CrossoverAllowed,
    pub component: ComponentReady,
    pub runner: RunnerReady,
    pub valve_client: ValveClientReady,
    /// What the stage did, without its status word.
    pub bottle: StageOk,
    /// The settings the launch must run under (never settings computed before this call).
    pub bottle_settings: Value,
    pub launch_form: &'static str,
    /// The `crossover=` and `client=` values of the `[bridge-drm]` anchor.
    pub anchor: DrmAnchor,
    /// Whether any progress frame went out (so a failure after it needed the terminal `done`).
    pub progress_sent: bool,
}

/// `anchor`: the two values the launch passes to `format_bridge_drm_anchor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmAnchor {
    pub crossover: String,
    pub client: String,
}

fn runner_source_word(source: RunnerSource) -> &'static str {
    match source {
        RunnerSource::Cache => "cache",
        RunnerSource::Clone => "clone",
    }
}

impl DrmLaunchReady {
    /// The camelCase wire shape: `{ status, mode, appId, crossover, component, runner, valveClient, bottle, bottleSettings,
    /// launchForm, anchor, progressSent }`. A pass-through member carries the fields that identify it.
    pub fn to_json(&self) -> Value {
        let mut bottle = self.bottle.to_json();
        if let Some(map) = bottle.as_object_mut() {
            map.remove("status");
        }
        json!({
            "status": "ok",
            "mode": "steamclient-layer",
            "appId": self.app_id,
            "crossover": { "crossoverBuild": self.crossover.crossover_build },
            "component": {
                "componentDir": self.component.dir,
                "source": self.component.source.as_str(),
            },
            "runner": {
                "runnerDir": self.runner.runner_dir,
                "source": runner_source_word(self.runner.source),
            },
            "valveClient": {
                "clientDir": self.valve_client.client_dir,
                "manifestVersion": self.valve_client.manifest_version,
                "source": self.valve_client.source.as_str(),
            },
            "bottle": bottle,
            "bottleSettings": self.bottle_settings,
            "launchForm": self.launch_form,
            "anchor": { "crossover": self.anchor.crossover, "client": self.anchor.client },
            "progressSent": self.progress_sent,
        })
    }
}

/// What [`run_setup`] answered (`DrmLaunchSetupResult`).
#[derive(Debug, Clone, PartialEq)]
pub enum DrmSetupResult {
    /// Every step passed: the launch can go on.
    Ready(Box<DrmLaunchReady>),
    /// The mode is not `steamclient-layer` (the TCP path): nothing was fetched or built.
    NotApplicable,
    /// A step failed. The notice has been sent; the launch ends here.
    Failed { step: DrmStep, cause: String },
    /// GameLib is quitting: the setup ended, no notice was sent and no runner was registered.
    Aborted,
}

impl DrmSetupResult {
    /// The TypeScript's result shapes: the ready value, `{ status: 'not-applicable', mode: 'tcp' }`, `{ status: 'error',
    /// step, cause }`, and `{ status: 'aborted' }` (the TypeScript had no quit arm).
    pub fn to_json(&self) -> Value {
        match self {
            DrmSetupResult::Ready(ready) => ready.to_json(),
            DrmSetupResult::NotApplicable => json!({ "status": "not-applicable", "mode": "tcp" }),
            DrmSetupResult::Failed { step, cause } => {
                json!({ "status": "error", "step": step.as_str(), "cause": cause })
            }
            DrmSetupResult::Aborted => json!({ "status": "aborted" }),
        }
    }
}

type Flight = Arc<OnceCell<DrmSetupResult>>;

/// The per-app single-flight table (the TypeScript's `inFlight` map). Two [`run_setup`] calls for one app share one setup; a
/// settled flight is forgotten, so a later call runs its own.
#[derive(Default)]
pub struct SetupFlights {
    in_flight: Mutex<HashMap<String, Flight>>,
}

/// Removes the leader's entry when the leader's future ends, however it ends (a setup the quit token ended, or dropped by its
/// caller, leaves no key behind).
struct Leader<'a> {
    flights: &'a SetupFlights,
    key: &'a str,
    cell: Flight,
}

impl Drop for Leader<'_> {
    fn drop(&mut self) {
        let mut map = self
            .flights
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if map
            .get(self.key)
            .is_some_and(|held| Arc::ptr_eq(held, &self.cell))
        {
            map.remove(self.key);
        }
    }
}

impl SetupFlights {
    pub fn new() -> SetupFlights {
        SetupFlights::default()
    }

    /// The app ids a setup is running for right now.
    pub fn in_flight_keys(&self) -> Vec<String> {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    async fn share<F, Fut>(&self, key: &str, run: F) -> DrmSetupResult
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = DrmSetupResult>,
    {
        let (cell, leads) = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            match map.get(key) {
                Some(cell) => (Arc::clone(cell), false),
                None => {
                    let cell: Flight = Arc::new(OnceCell::new());
                    map.insert(key.to_string(), Arc::clone(&cell));
                    (cell, true)
                }
            }
        };
        let _leader = leads.then(|| Leader {
            flights: self,
            key,
            cell: Arc::clone(&cell),
        });
        cell.get_or_init(run).await.clone()
    }
}

/// What the setup runs over.
pub struct DrmSetupCtx<'a> {
    /// The sub-steps (production: [`ProdDrmSteps`](super::steps::ProdDrmSteps)).
    pub steps: &'a dyn DrmSteps,
    /// The notices and the status frames.
    pub notices: &'a dyn NoticePorts,
    /// The head's runner registry.
    pub runners: &'a RunnerRegistry,
    /// The single-flight table, one per process.
    pub flights: &'a SetupFlights,
    /// The shutdown registry: the setup holds a [`SETUP_REGISTRANT`] registrant and races its token. Production is
    /// `gamelib_core::shutdown::global()`.
    pub shutdown: &'a Shutdown,
}

// ---------------------------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct ProgressState {
    last: Option<&'static str>,
    sent: bool,
}

/// The `drm-setup` status frames of one setup: a context is sent when it differs from the last one sent.
struct Progress<'a> {
    notices: &'a dyn NoticePorts,
    app_id: &'a str,
    state: Mutex<ProgressState>,
}

impl<'a> Progress<'a> {
    fn new(notices: &'a dyn NoticePorts, app_id: &'a str) -> Progress<'a> {
        Progress {
            notices,
            app_id,
            state: Mutex::new(ProgressState::default()),
        }
    }

    fn report(&self, context: &'static str) {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.last == Some(context) {
                return;
            }
            state.last = Some(context);
            state.sent = true;
        }
        self.notices.send_status(json!({
            "appName": self.app_id,
            "runner": "steam",
            "status": "drm-setup",
            "context": context,
        }));
    }

    fn sent(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).sent
    }
}

// ---------------------------------------------------------------------------------------------
// Steps 2 to 5
// ---------------------------------------------------------------------------------------------

struct Downloads {
    crossover: CrossoverAllowed,
    component: ComponentReady,
    runner: RunnerReady,
    valve_client: ValveClientReady,
}

enum Stop {
    Failed {
        stage: &'static str,
        error: DrmStepError,
    },
    Aborted,
}

/// Runs `fut` until it ends or the token fires; `None` is the token.
async fn raced<T>(token: &CancellationToken, fut: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        () = token.cancelled() => None,
        done = fut => Some(done),
    }
}

fn stop(stage: &'static str, error: DrmStepError) -> Stop {
    Stop::Failed { stage, error }
}

/// Steps 2 to 5 (CrossOver allowlist, component, runner, Valve client), shared by the launch setup and the prefetch. Each
/// `ensure` is cached, so a second run is a no-op that sends no progress. A step's own error is returned unchanged with the
/// stage it stopped at.
async fn run_downloads(
    steps: &dyn DrmSteps,
    token: &CancellationToken,
    app_folder: &Path,
    progress: &Progress<'_>,
) -> Result<Downloads, Stop> {
    let on_runner = || progress.report(DRM_PROGRESS_CONTEXT.runner);
    let on_valve = || progress.report(DRM_PROGRESS_CONTEXT.valve_client);

    // 2. CrossOver allowlist.
    let crossover = match raced(token, steps.detect_crossover(app_folder)).await {
        None => return Err(Stop::Aborted),
        Some(Ok(crossover)) => crossover,
        Some(Err(refusal)) => {
            let step = DrmStep::from_wire(refusal.step).unwrap_or(DrmStep::UnsupportedCrossover);
            return Err(stop(STAGE_CROSSOVER, drm_step_error(step, &refusal.cause)));
        }
    };

    // 3. Component.
    let component = match raced(
        token,
        steps.ensure_component(app_folder, &crossover.crossover_build, &on_runner),
    )
    .await
    {
        None => return Err(Stop::Aborted),
        Some(Ok(component)) => component,
        Some(Err(error)) => return Err(stop(STAGE_COMPONENT, error)),
    };

    // 4. Runner.
    let runner = match raced(
        token,
        steps.ensure_runner(app_folder, &crossover, &component.dir, &on_runner, token),
    )
    .await
    {
        None | Some(CloneOutcome::Cancelled) => return Err(Stop::Aborted),
        Some(CloneOutcome::Ready(runner)) => runner,
        Some(CloneOutcome::Failed { step, cause }) => {
            let step = DrmStep::from_wire(step).unwrap_or(DrmStep::RunnerClone);
            return Err(stop(STAGE_RUNNER, drm_step_error(step, &cause)));
        }
    };

    // 5. Valve client.
    let valve_client = match raced(token, steps.ensure_valve_client(app_folder, &on_valve)).await {
        None => return Err(Stop::Aborted),
        Some(Ok(valve_client)) => valve_client,
        Some(Err(error)) => return Err(stop(STAGE_VALVE, error)),
    };

    Ok(Downloads {
        crossover,
        component,
        runner,
        valve_client,
    })
}

// ---------------------------------------------------------------------------------------------
// The setup
// ---------------------------------------------------------------------------------------------

/// `^[0-9]{1,10}$`.
fn is_numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The first input member that is not usable, in the TypeScript's order.
fn invalid_input(args: &DrmSetupArgs) -> Option<&'static str> {
    if !is_numeric_app_id(&args.app_id) {
        Some("appId")
    } else if args.bottle_name.is_empty() {
        Some("bottleName")
    } else if !args.app_folder.is_absolute() {
        Some("appFolder")
    } else if !args.exe_path.is_absolute() {
        Some("exePath")
    } else {
        None
    }
}

/// A failed setup: logs it, clears the runner of the three steps that leave it unusable, ends the card's status when a
/// progress frame went out, and sends the notice. It marks nothing failed and routes nowhere.
fn fail(
    ctx: &DrmSetupCtx<'_>,
    args: &DrmSetupArgs,
    progress: Option<&Progress<'_>>,
    stage: &str,
    error: DrmStepError,
) -> DrmSetupResult {
    log::warn!(
        "drm setup: appId {} stopped at {stage} ({}): {}",
        args.app_id,
        error.step.as_str(),
        error.cause
    );
    if matches!(
        error.step,
        DrmStep::UnsupportedCrossover | DrmStep::RunnerClone | DrmStep::RunnerPatch
    ) {
        ctx.runners.clear(&args.app_id);
    }
    // The Steam launch never reaches the launcher's `done`: a failure after progress ends the card's `drm-setup` status
    // itself, once.
    if progress.is_some_and(Progress::sent) {
        send_launch_done(ctx.notices, &args.app_id);
        log::info!(
            "drm setup: appId {} sent terminal status done after {stage}",
            args.app_id
        );
    }
    notify_drm_mode_failed(ctx.notices, &args.app_id, error.step, &error.cause);
    DrmSetupResult::Failed {
        step: error.step,
        cause: error.cause,
    }
}

/// A setup the quit ended: no notice, no runner, and the card's status ended when progress went out.
fn aborted(
    ctx: &DrmSetupCtx<'_>,
    args: &DrmSetupArgs,
    progress: Option<&Progress<'_>>,
) -> DrmSetupResult {
    if progress.is_some_and(Progress::sent) {
        send_launch_done(ctx.notices, &args.app_id);
    }
    DrmSetupResult::Aborted
}

/// `drmLaunchSetup`: the whole setup for one launch. Never panics. Concurrent calls for one app share one flight.
pub async fn run_setup(ctx: &DrmSetupCtx<'_>, args: &DrmSetupArgs) -> DrmSetupResult {
    // The mode gate (D-12).
    if resolve_bridge_mode(args.wrapper, &args.ceg_markers) != BridgeMode::SteamclientLayer {
        if is_numeric_app_id(&args.app_id) {
            // A title whose exe lost `.bind` must not keep the clone.
            ctx.runners.clear(&args.app_id);
        }
        return DrmSetupResult::NotApplicable;
    }
    if let Some(bad) = invalid_input(args) {
        return fail(
            ctx,
            args,
            None,
            STAGE_BOTTLE,
            drm_step_error(
                DrmStep::BottleStage,
                &format!("invalid launch input: {bad}"),
            ),
        );
    }
    if ctx.shutdown.token().is_cancelled() {
        return DrmSetupResult::Aborted;
    }
    ctx.flights
        .share(&args.app_id, || setup_once(ctx, args))
        .await
}

async fn setup_once(ctx: &DrmSetupCtx<'_>, args: &DrmSetupArgs) -> DrmSetupResult {
    // In flight from here to the answer, and no longer.
    let _registrant = ctx.shutdown.register(SETUP_REGISTRANT);
    let token = ctx.shutdown.token();
    if token.is_cancelled() {
        return DrmSetupResult::Aborted;
    }
    let steps = ctx.steps;
    let app_id = args.app_id.as_str();
    let live = Progress::new(ctx.notices, app_id);
    let progress = Some(&live);

    // 1. Mac Steam.
    let running = match raced(&token, steps.mac_steam_running()).await {
        None => return aborted(ctx, args, progress),
        Some(running) => running,
    };
    match running {
        Ok(true) => {}
        Ok(false) => {
            return fail(
                ctx,
                args,
                progress,
                STAGE_STEAM_CHECK,
                drm_step_error(DrmStep::SteamNotRunning, "Mac Steam is not running"),
            )
        }
        Err(why) => {
            return fail(
                ctx,
                args,
                progress,
                STAGE_STEAM_CHECK,
                drm_step_error(
                    DrmStep::SteamNotRunning,
                    &format!("could not check Mac Steam: {why}"),
                ),
            )
        }
    }

    // 2-5. CrossOver allowlist, component, runner, Valve client.
    let downloads = match run_downloads(steps, &token, &args.app_folder, &live).await {
        Ok(downloads) => downloads,
        Err(Stop::Aborted) => return aborted(ctx, args, progress),
        Err(Stop::Failed { stage, error }) => return fail(ctx, args, progress, stage, error),
    };
    let Downloads {
        crossover,
        component,
        runner,
        valve_client,
    } = downloads;

    // 6. Bottle staging.
    let settings = match steps.build_bottle_settings(app_id, &runner) {
        Ok(settings) => settings,
        Err(why) => {
            return fail(
                ctx,
                args,
                progress,
                STAGE_BOTTLE,
                drm_step_error(DrmStep::BottleStage, why),
            )
        }
    };
    let previous_bin = ctx
        .runners
        .get(app_id)
        .map(|entry| entry.settings.wine_version.bin);
    let runner_changed = previous_bin.as_deref() != Some(runner.wrapper_bin.as_str());
    // A runner change ends the PREVIOUS runner's wineserver, before the new runner is registered.
    if runner_changed {
        if let Some(bin) = &previous_bin {
            let bin_dir = dirname(bin);
            if raced(
                &token,
                steps.end_bottle_session(
                    app_id,
                    &args.bottle_name,
                    &bin_dir,
                    DRM_END_SESSION_TIMEOUT_MS,
                ),
            )
            .await
            .is_none()
            {
                return aborted(ctx, args, progress);
            }
        }
    }
    // Every launch: the stock wineserver the engine pre-flight's probe boots (Pitfall 5). Nothing of this game's runs in the
    // bottle at this point, so the stop is cheap and bounded.
    if raced(
        &token,
        steps.end_stock_bottle_session(app_id, &args.bottle_name, DRM_END_SESSION_TIMEOUT_MS),
    )
    .await
    .is_none()
    {
        return aborted(ctx, args, progress);
    }
    // Quit: no runner is registered for a setup the token ended.
    if token.is_cancelled() {
        return aborted(ctx, args, progress);
    }
    if runner_changed && !ctx.runners.set(app_id, settings.entry.clone()) {
        return fail(
            ctx,
            args,
            progress,
            STAGE_BOTTLE,
            drm_step_error(DrmStep::BottleStage, "DRM runner registration refused"),
        );
    }

    let extra_exe_dirs = match &args.drm_exe {
        Some(drm_exe) if lexical_resolve(drm_exe) != lexical_resolve(&args.exe_path) => drm_exe
            .parent()
            .map(|dir| vec![dir.to_path_buf()])
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let input = StageInput {
        app_id: args.app_id.clone(),
        bottle_name: args.bottle_name.clone(),
        bottle_dir: steps.bottle_dir(&args.bottle_name),
        settings: settings.value.clone(),
        runner_bin_dir: Some(PathBuf::from(dirname(&runner.wrapper_bin))),
        exe_path: args.exe_path.clone(),
        install_root: args.install_root.clone(),
        installdir: args.installdir.clone(),
        valve_client_dir: valve_client.client_dir.clone(),
        component_dir: component.dir.clone(),
        extra_exe_dirs,
        default_steam_path: steps.default_steam_path(),
        stage_log_dir: build_drm_paths(&args.app_folder).map(|paths| paths.trace_root),
    };
    let staged = match raced(&token, steps.stage_bottle(&input, &token)).await {
        None => return aborted(ctx, args, progress),
        Some(Ok(staged)) => staged,
        Some(Err(error)) => return fail(ctx, args, progress, STAGE_BOTTLE, error),
    };

    log::info!(
        "drm setup: appId {app_id} ready crossover={} client={} component={} runner={} valve={}",
        crossover.crossover_build,
        valve_client.manifest_version,
        component.source.as_str(),
        runner_source_word(runner.source),
        valve_client.source.as_str()
    );
    let anchor = DrmAnchor {
        crossover: crossover.crossover_build.clone(),
        client: valve_client.manifest_version.clone(),
    };
    DrmSetupResult::Ready(Box::new(DrmLaunchReady {
        app_id: args.app_id.clone(),
        crossover,
        component,
        runner,
        valve_client,
        bottle: staged,
        bottle_settings: settings.value,
        launch_form: DRM_LAUNCH_FORM,
        anchor,
        progress_sent: live.sent(),
    }))
}

// ---------------------------------------------------------------------------------------------
// The prefetch half
// ---------------------------------------------------------------------------------------------

/// What the prefetch is asked to do (`DrmPrefetchInput`).
#[derive(Debug, Clone)]
pub struct DrmDownloadsInput {
    pub app_id: String,
    pub app_folder: PathBuf,
    pub wrapper: Option<Wrapper>,
    pub ceg_markers: Vec<String>,
}

/// What a prefetch fetched: the four verified answers.
#[derive(Debug, Clone, PartialEq)]
pub struct DrmDownloads {
    pub crossover: CrossoverAllowed,
    pub component: ComponentReady,
    pub runner: RunnerReady,
    pub valve_client: ValveClientReady,
}

/// What [`ensure_downloads`] answered (`DrmPrefetchResult`).
#[derive(Debug, Clone, PartialEq)]
pub enum DrmDownloadsResult {
    /// Steps 2 to 5 passed.
    Ok(Box<DrmDownloads>),
    /// The mode is not `steamclient-layer`: nothing was fetched.
    NotApplicable,
    /// A step failed; Play will retry. No notice is sent: nobody pressed Play.
    Failed {
        stage: &'static str,
        step: DrmStep,
        cause: String,
    },
    /// GameLib is quitting.
    Aborted,
}

impl DrmDownloadsResult {
    /// `{ status: 'ok' }`, `{ status: 'not-applicable' }`, `{ status: 'error', step, cause }` or `{ status: 'aborted' }`: the
    /// TypeScript's prefetch result (its `stage` is a log word the result never carried).
    pub fn to_json(&self) -> Value {
        match self {
            DrmDownloadsResult::Ok(_) => json!({ "status": "ok" }),
            DrmDownloadsResult::NotApplicable => json!({ "status": "not-applicable" }),
            DrmDownloadsResult::Failed { step, cause, .. } => {
                json!({ "status": "error", "step": step.as_str(), "cause": cause })
            }
            DrmDownloadsResult::Aborted => json!({ "status": "aborted" }),
        }
    }
}

/// `prefetchDrmDownloads`: steps 2 to 5 at the end of a bridge install, so the first Play only stages the bottle. It skips the
/// Mac Steam check (a download needs no Steam), registers no runner and touches no bottle; the launch setup still runs every
/// step, and the cached ones are no-ops. Progress goes out as the same `drm-setup` status.
pub async fn ensure_downloads(
    ctx: &DrmSetupCtx<'_>,
    input: &DrmDownloadsInput,
) -> DrmDownloadsResult {
    if resolve_bridge_mode(input.wrapper, &input.ceg_markers) != BridgeMode::SteamclientLayer {
        return DrmDownloadsResult::NotApplicable;
    }
    if !is_numeric_app_id(&input.app_id) || !input.app_folder.is_absolute() {
        return DrmDownloadsResult::Failed {
            stage: STAGE_COMPONENT,
            step: DrmStep::ComponentMissing,
            cause: drm_step_error(DrmStep::ComponentMissing, "invalid prefetch input").cause,
        };
    }
    // In flight from here to the answer; none once shutdown has begun.
    let _registrant = ctx.shutdown.register(SETUP_REGISTRANT);
    let token = ctx.shutdown.token();
    if token.is_cancelled() {
        return DrmDownloadsResult::Aborted;
    }
    let progress = Progress::new(ctx.notices, &input.app_id);
    match run_downloads(ctx.steps, &token, &input.app_folder, &progress).await {
        Ok(Downloads {
            crossover,
            component,
            runner,
            valve_client,
        }) => {
            log::info!(
                "{}",
                super::prefetch::ready_line(
                    &input.app_id,
                    &crossover.crossover_build,
                    &valve_client.manifest_version,
                    component.source.as_str(),
                    runner_source_word(runner.source),
                    valve_client.source.as_str(),
                )
            );
            DrmDownloadsResult::Ok(Box::new(DrmDownloads {
                crossover,
                component,
                runner,
                valve_client,
            }))
        }
        Err(Stop::Aborted) => DrmDownloadsResult::Aborted,
        Err(Stop::Failed { stage, error }) => {
            log::warn!(
                "{}",
                super::prefetch::stopped_line(
                    &input.app_id,
                    stage,
                    error.step.as_str(),
                    &error.cause
                )
            );
            DrmDownloadsResult::Failed {
                stage,
                step: error.step,
                cause: error.cause,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(app_id: &str) -> DrmSetupArgs {
        DrmSetupArgs {
            app_id: app_id.to_string(),
            app_folder: PathBuf::from("/h/GameLib"),
            bottle_name: format!("GameLibSteamBridge-{app_id}"),
            exe_path: PathBuf::from("/h/b/Game.exe"),
            install_root: PathBuf::from("/h/b"),
            installdir: "Game".to_string(),
            wrapper: Some(Wrapper::Steamstub),
            ceg_markers: Vec::new(),
            drm_exe: None,
        }
    }

    #[test]
    fn the_stage_names_are_the_typescripts_six_in_order() {
        assert_eq!(
            DRM_SETUP_STEPS,
            [
                "steam-check",
                "crossover-allowlist",
                "component",
                "runner",
                "valve-client",
                "bottle-stage"
            ]
        );
        assert_eq!(DRM_PROGRESS_CONTEXT.runner, "Compatibility runner");
        assert_eq!(DRM_PROGRESS_CONTEXT.valve_client, "Steam client files");
        assert_eq!(MAC_STEAM_PROBE_TIMEOUT_MS, 5000);
        assert_eq!(DRM_END_SESSION_TIMEOUT_MS, 15_000);
    }

    #[test]
    fn the_first_unusable_input_member_is_named_in_the_typescripts_order() {
        assert_eq!(invalid_input(&args("1234")), None);
        assert_eq!(invalid_input(&args("12a")), Some("appId"));
        assert_eq!(invalid_input(&args("12345678901")), Some("appId"));
        let mut a = args("1");
        a.bottle_name = String::new();
        assert_eq!(invalid_input(&a), Some("bottleName"));
        let mut a = args("1");
        a.app_folder = PathBuf::from("rel");
        assert_eq!(invalid_input(&a), Some("appFolder"));
        let mut a = args("1");
        a.exe_path = PathBuf::from("rel.exe");
        assert_eq!(invalid_input(&a), Some("exePath"));
    }

    #[test]
    fn the_result_shapes_are_the_typescripts() {
        assert_eq!(
            DrmSetupResult::NotApplicable.to_json(),
            json!({ "status": "not-applicable", "mode": "tcp" })
        );
        assert_eq!(
            DrmSetupResult::Failed {
                step: DrmStep::ValveFetch,
                cause: "boom".to_string()
            }
            .to_json(),
            json!({ "status": "error", "step": "valve-fetch", "cause": "boom" })
        );
        assert_eq!(
            DrmDownloadsResult::NotApplicable.to_json(),
            json!({ "status": "not-applicable" })
        );
    }

    #[tokio::test]
    async fn a_settled_flight_is_forgotten() {
        let flights = SetupFlights::new();
        let answer = flights
            .share("1", || async { DrmSetupResult::NotApplicable })
            .await;
        assert_eq!(answer, DrmSetupResult::NotApplicable);
        assert!(flights.in_flight_keys().is_empty());
    }

    #[tokio::test]
    async fn a_follower_gets_the_leaders_answer_and_runs_nothing() {
        let flights = SetupFlights::new();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let gate = tokio::sync::Notify::new();
        let lead = flights.share("1", || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            gate.notified().await;
            DrmSetupResult::Aborted
        });
        let follow = flights.share("1", || async {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            DrmSetupResult::NotApplicable
        });
        let release = async {
            tokio::task::yield_now().await;
            gate.notify_one();
        };
        let (a, b, ()) = tokio::join!(lead, follow, release);
        assert_eq!(a, DrmSetupResult::Aborted);
        assert_eq!(b, DrmSetupResult::Aborted);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(flights.in_flight_keys().is_empty());
    }
}
