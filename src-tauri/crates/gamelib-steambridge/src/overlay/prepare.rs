//! The overlay's TCP preparation (`prepareTcpOverlay` and what it calls, `launchOverlay.ts` and `overlayLaunch.ts`, Phase
//! 97.2-04): everything a TCP launch does about the Steam overlay before the wine spawn, as one function over ports.
//!
//! [`prepare_tcp`] makes the same effects as the TypeScript, in the same order, and answers the same settings and overlay
//! launch. The order is the phase's main risk (RESEARCH), so every arm is a recorded case (`golden_overlay_prepare`):
//!
//! 1. the policy (and its `overlay=<on|off> source=<s>` line), unless the launch is the without-Steam arm;
//! 2. on a fallback engine, the input fix, the probe, the inputs and the env values ([`prepare_overlay_env`]); on CrossOver,
//!    the input fix, the probe, the inputs, the CrossOver detect, the clone (97.1's [`ensure_runner`] with
//!    [`Policy::Overlay`], D-07) and the `CX_ENV` tokens ([`prepare_overlay_launch`]); a step error is a notice;
//! 3. a runner change ends the PREVIOUS runner's wineserver;
//! 4. every CrossOver launch ends the stock wineserver the engine pre-flight's probe booted ([`probe_started_stock_server`]);
//! 5. the overlay runner is registered (`drm_runner_entry` of [`RunnerKind::Overlay`], then [`RunnerRegistry::set`]);
//! 6. the settings are read again, and the answer is the settings and the overlay launch.
//!
//! **Fail open.** An overlay step that cannot run is a notice ([`notify_overlay_setup_failed`]) and the launch goes on
//! without the overlay. A step that throws (a port answering `Err`) logs fixed words, clears the runner this call
//! registered, and answers the settings. The DRM component stays fail-closed; the two never share a path.
//!
//! **One outcome line.** Exactly one `overlay input fix=` line is logged per overlay launch, after every other effect, on
//! every exit (the TypeScript's `finally`).
//!
//! **No new spawn (D-09).** The clone goes through the clone core's tool port; the wineserver end through
//! [`OverlaySteps::end_session_with`]; nothing here starts a process. Quitting: a `steambridge-overlay-prepare` registrant is
//! held for the whole clone, which watches the shutdown token, and a cancelled clone answers no overlay (T-97.2-16).
//!
//! Built dark (D-13): nothing in `src-tauri/src` calls this until 97.3. The head's [`OverlaySeam`](crate::head::ports::OverlaySeam)
//! wraps it in 97.2-05.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use gamelib_wine::wine_cmd::WineKind;

use super::input_fix::{
    log_overlay_input_outcome, overlay_input_arg, overlay_probe_arg, OverlayProbe, OverlayRoute,
};
use super::inputs::check_overlay_inputs;
use super::notice::{
    notify_overlay_setup_failed, overlay_step_error, OverlayStep, OverlayStepError,
};
use super::policy::{resolve_overlay_enabled, OverlayDecision, OverlaySource};
use super::steps::{OverlayStatePort, OverlaySteps};
use super::tokens::{build_overlay_cx_tokens, build_overlay_env_vars, OverlayEnvArgs};
use crate::bottle::BottleFacts;
use crate::clone::build::{ensure_runner, runner_input, CloneOutcome};
use crate::clone::detect::{detect_crossover, DetectInput};
use crate::clone::flights::RunnerFlights;
use crate::clone::fs::dirname;
use crate::clone::ports::RunToolPort;
use crate::clone::runner_settings::{drm_runner_entry, DrmBridgeRunner};
use crate::clone::verify::RunnerReady;
use crate::clone::{CloneCtx, Policy};
use crate::drm::env::MAC_STEAM_CLIENT_SUBPATH;
use crate::drm::paths::join_normalised;
use crate::drm::setup::DRM_END_SESSION_TIMEOUT_MS;
use crate::head::ports::{
    DrmOverlayRequest, NoticePorts, OverlayLaunch, SettingsSource, TcpOverlay,
};
use crate::head::settings::{RunnerEntry, RunnerKind, RunnerRegistry};

/// The shutdown registrant held for the whole of a clone: a quit waits for (or cancels) the clone, never abandons it.
pub const PREPARE_REGISTRANT: &str = "steambridge-overlay-prepare";

/// The values of the three process variables the overlay reads, handed in once by the caller (T-88-33): nothing under
/// `overlay` reads the process environment, so a stray variable can never arm the probe or the experiment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverlayEnv {
    /// `GAMELIB_OVERLAY_INPUT_FIX`: exactly `off` turns the input fix off.
    pub input_fix: Option<String>,
    /// `GAMELIB_OVERLAY_INPUT_PROBE`: exactly `1` arms the dev probe.
    pub input_probe: Option<String>,
    /// `GAMELIB_OVERLAY_RELEASE_EXPERIMENT`: one of three words, or invalid.
    pub release_experiment: Option<String>,
}

/// The names of the three process variables the overlay reads, and nothing else (T-88-33).
pub const OVERLAY_ENV_NAMES: [&str; 3] = [
    "GAMELIB_OVERLAY_INPUT_FIX",
    "GAMELIB_OVERLAY_INPUT_PROBE",
    "GAMELIB_OVERLAY_RELEASE_EXPERIMENT",
];

impl OverlayEnv {
    /// The three variables as `lookup` answers them. It is asked for exactly [`OVERLAY_ENV_NAMES`], in that order.
    pub fn from_lookup(lookup: &dyn Fn(&str) -> Option<String>) -> OverlayEnv {
        OverlayEnv {
            input_fix: lookup(OVERLAY_ENV_NAMES[0]),
            input_probe: lookup(OVERLAY_ENV_NAMES[1]),
            release_experiment: lookup(OVERLAY_ENV_NAMES[2]),
        }
    }

    /// The three variables as the process holds them, read now and once: the caller (97.3's shell) reads them when it builds
    /// the seam's parts. The TypeScript read the process environment on every launch, so a variable set after the app started
    /// no longer reaches a launch; these are developer switches set before the app starts, and a recorded note says so.
    pub fn from_process() -> OverlayEnv {
        OverlayEnv::from_lookup(&|name| std::env::var(name).ok())
    }
}

/// What the overlay's preparation knows about the machine and the install: where the dylibs are, the app folder the
/// clone lives under, and the three process variables.
#[derive(Debug, Clone)]
pub struct OverlayContext {
    /// `process.platform`: the overlay is `darwin` only.
    pub platform: String,
    /// GameLib's app folder (`<appFolder>/steam-bridge/overlay/...`).
    pub app_folder: PathBuf,
    /// The user's home (Mac Steam's dylibs are under it).
    pub user_home: PathBuf,
    /// GameLib's `overlay_shim.dylib` (`builtOverlayShimPath`).
    pub shim: PathBuf,
    /// GameLib's `overlay_input.dylib` (`builtOverlayInputPath`).
    pub input_dylib: PathBuf,
    /// The dev probe's dylib (`builtOverlayInputProbePath`).
    pub probe_dylib: PathBuf,
    pub env: OverlayEnv,
}

impl OverlayContext {
    /// Mac Steam's `Contents/MacOS` folder: `steamloader.dylib` and `gameoverlayrenderer.dylib` live there.
    pub fn steam_bin_dir(&self) -> String {
        join_normalised(&self.user_home.to_string_lossy(), &MAC_STEAM_CLIENT_SUBPATH)
    }
}

/// The engine selection the head registered for the title (`engineSelectionView.get(appId)`): the head owns the registry,
/// so the caller hands in the two facts the preparation reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredSelection {
    /// `isNonCrossover(sel)`: a pinned fallback or a Wine Manager build.
    pub non_crossover: bool,
    /// The selection's reason (`cx-healthy`, `cx-expired`, `override`, ...).
    pub reason: String,
}

/// What [`prepare_tcp`] is asked (`prepareTcpOverlay`'s arguments, the previous runner as the whole registered entry).
#[derive(Debug, Clone)]
pub struct TcpPrepareInput {
    pub app_id: String,
    /// The bottle settings the engine choice produced, before the stale runner was cleared.
    pub settings: GameSettingsView,
    /// The runner the title held when the launch began (`previousRunner`): its kind and its settings, whose wine is the
    /// runner's own `bin/wine`.
    pub previous_runner: Option<RunnerEntry>,
    /// The registered engine selection, if any.
    pub selection: Option<RegisteredSelection>,
    /// The without-Steam arm: no overlay is injected, but a runner change still ends the previous wineserver.
    pub overlay_off: bool,
    /// The bottle's facts, for the wineserver ends. `None` when they could not be read.
    pub facts: Option<BottleFacts>,
}

/// Everything [`prepare_tcp`] runs over. The clone core's three seams are the tool port, the boot's flights and the quit
/// token (through [`Shutdown`]); the TypeScript's own seams are [`OverlaySteps`] and [`OverlayStatePort`].
pub struct OverlayPrepareCtx {
    pub context: OverlayContext,
    pub steps: Arc<dyn OverlaySteps>,
    pub notices: Arc<dyn NoticePorts>,
    pub state: Arc<dyn OverlayStatePort>,
    /// The head's runner registry: the overlay runner is registered here.
    pub runners: Arc<RunnerRegistry>,
    /// The global settings and CrossOver's wine, which the registered runner's settings are composed from.
    pub settings: Arc<dyn SettingsSource>,
    /// The clone core's five tools.
    pub tools: Arc<dyn RunToolPort>,
    /// The single-flight map and the signer, one per boot.
    pub flights: Arc<RunnerFlights>,
    /// Production: `shutdown::global().clone()`.
    pub shutdown: Shutdown,
    /// Milliseconds since the epoch: the clone's marker clock and the probe log's stamp.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// The name of a new partial directory after `.crossover-<build>.partial-`; `None` is the random name (a test pins it).
    pub partial_suffix: Option<Arc<dyn Fn() -> String + Send + Sync>>,
}

/// Why [`prepare_overlay_launch`] gave no runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareFailure {
    /// A step could not run: a notice, and the launch goes on without the overlay.
    Step(OverlayStepError),
    /// GameLib is quitting: nothing was built, and nothing is said.
    Cancelled,
}

/// A step that "threw": a port answered `Err`, which the TypeScript's catch-all handles.
struct Thrown;

/// What one call of [`prepare_tcp`] did that its exit handling needs.
#[derive(Default)]
struct Run {
    /// The overlay runner is registered (so a throw clears it).
    registered: bool,
    /// The input fix candidate, set once the overlay's route was taken (`inputArg`).
    candidate: Option<PathBuf>,
    /// The values the launch really carries (the tokens, or the env values as `KEY=value`).
    carried: Vec<String>,
}

/// `settingsAfterRunnerClear`: a previous overlay runner is gone from the registry by now (the head clears it for every
/// non-DRM title), so the settings are read again to name the runner the current engine selection really implies.
fn settings_after_runner_clear(
    ctx: &OverlayPrepareCtx,
    input: &TcpPrepareInput,
) -> Result<GameSettingsView, Thrown> {
    match &input.previous_runner {
        Some(previous) if previous.kind == RunnerKind::Overlay => ctx
            .steps
            .bridge_bottle_settings(&input.app_id)
            .map_err(|_| Thrown),
        _ => Ok(input.settings.clone()),
    }
}

/// `resolveLaunchOverlay`: whether the overlay is on for this launch, and why. Never fails: a failed read is no overlay
/// (source `default`), never a blocked launch. The thrown text the TypeScript appended is dropped (delta 3).
fn resolve_launch_overlay(ctx: &OverlayPrepareCtx, app_id: &str) -> OverlayDecision {
    let read = ctx.steps.stored_override(app_id).and_then(|user| {
        ctx.steps
            .known_fix_overlay_off(app_id)
            .map(|off| (user, off))
    });
    match read {
        Ok((user, known_fix_off)) => {
            let decision =
                resolve_overlay_enabled(&ctx.context.platform, user.as_ref(), known_fix_off);
            ctx.notices.info(&format!(
                "SteamGame: appId {app_id} overlay={} source={}",
                if decision.enabled { "on" } else { "off" },
                decision.source.as_str()
            ));
            decision
        }
        Err(_) => {
            ctx.notices.warn(&format!(
                "SteamGame: appId {app_id} overlay policy failed, launching without the overlay"
            ));
            OverlayDecision {
                enabled: false,
                source: OverlaySource::Default,
            }
        }
    }
}

/// `probeStartedStockServer`: whether this launch's engine pre-flight ran the stock `wine --demo-status` probe, which boots
/// the bottle's CrossOver wineserver and leaves it up for about 3 s. Every CrossOver launch probes. A built-in engine launch
/// probed only when the engine was picked from the probe's verdict (`cx-expired`, `cx-broken`, `cx-inconclusive`): an engine
/// override is decided before any probe (`decide_launch_engine`), and `cx-missing` found no CrossOver to probe. With no
/// selection registered there is nothing to say, so no stop (the pre-fix behaviour).
pub fn probe_started_stock_server(
    selection: Option<&RegisteredSelection>,
    fallback_engine: bool,
) -> bool {
    if !fallback_engine {
        return true;
    }
    selection.is_some_and(|s| s.reason != "override" && s.reason != "cx-missing")
}

/// A step word of the clone core as an overlay step (`clone` or `resign`; anything else reads as `clone`).
fn clone_step(word: &str) -> OverlayStep {
    OverlayStep::from_wire(word).unwrap_or(OverlayStep::Clone)
}

fn failure_of(outcome: CloneOutcome) -> Result<RunnerReady, PrepareFailure> {
    match outcome {
        CloneOutcome::Ready(ready) => Ok(ready),
        CloneOutcome::Failed { step, cause } => Err(PrepareFailure::Step(overlay_step_error(
            clone_step(step),
            &cause,
        ))),
        CloneOutcome::Cancelled => Err(PrepareFailure::Cancelled),
    }
}

/// The failure of an outcome `runner_input` refused with. It only ever answers a failed outcome (a bad app folder); a ready one
/// here is a defect, and is told as a clone-step failure rather than mapped to a quiet `Cancelled` that would drop the overlay
/// without a notice (97.2 IN-05).
fn refused_input(outcome: CloneOutcome) -> PrepareFailure {
    match failure_of(outcome) {
        Err(failure) => failure,
        Ok(_) => PrepareFailure::Step(overlay_step_error(
            OverlayStep::Clone,
            "runner input refused with a ready outcome",
        )),
    }
}

/// `overlay_cmdtab.dylib` beside the built shim, when it is a regular file there (`lstat`: a link is not one). Absent, the
/// overlay runs without the Cmd+Tab fix: naming a missing library would stop the game from starting.
fn built_cmdtab(shim: &Path) -> Option<String> {
    let path = shim.with_file_name("overlay_cmdtab.dylib");
    fs::symlink_metadata(&path)
        .is_ok_and(|m| m.is_file())
        .then(|| path.to_string_lossy().into_owned())
}

fn env_args(
    ctx: &OverlayPrepareCtx,
    app_id: &str,
    input_module: Option<&Path>,
    probe: Option<OverlayProbe>,
) -> OverlayEnvArgs {
    OverlayEnvArgs {
        app_id: app_id.to_string(),
        shim_path: ctx.context.shim.to_string_lossy().into_owned(),
        cmdtab_path: built_cmdtab(&ctx.context.shim),
        steam_bin_dir: ctx.context.steam_bin_dir(),
        input_module_path: input_module.map(|p| p.to_string_lossy().into_owned()),
        probe,
    }
}

/// `prepareOverlayEnv`, the fallback-engine route (D-07): the inputs, then the plain env values.
pub fn prepare_overlay_env(
    ctx: &OverlayPrepareCtx,
    app_id: &str,
    input_module: Option<&Path>,
    probe: Option<OverlayProbe>,
) -> Result<Vec<EnvEntry>, OverlayStepError> {
    check_overlay_inputs(&ctx.context.shim, Path::new(&ctx.context.steam_bin_dir()))?;
    build_overlay_env_vars(&env_args(ctx, app_id, input_module, probe))
}

/// `prepareOverlayLaunch`, the CrossOver route: the inputs, the CrossOver detect, the clone and the `CX_ENV` tokens.
/// The clone goes only through 97.1's [`ensure_runner`] under [`Policy::Overlay`] (D-07), with a
/// [`PREPARE_REGISTRANT`] held across it and the quit token handed to it.
pub async fn prepare_overlay_launch(
    ctx: &OverlayPrepareCtx,
    app_id: &str,
    input_module: Option<&Path>,
    probe: Option<OverlayProbe>,
) -> Result<(RunnerReady, Vec<String>), PrepareFailure> {
    // In flight from the first step to the answer, and no longer: the CrossOver locate and detect run work too (97.2 WR-03).
    // The registrant is taken before the token is read, and a quit that began first refuses with nothing run.
    let _registrant = ctx.shutdown.register(PREPARE_REGISTRANT);
    let token = ctx.shutdown.token();
    if token.is_cancelled() {
        return Err(PrepareFailure::Cancelled);
    }
    check_overlay_inputs(&ctx.context.shim, Path::new(&ctx.context.steam_bin_dir()))
        .map_err(PrepareFailure::Step)?;
    let bin_dir = tokio::select! {
        biased;
        () = token.cancelled() => return Err(PrepareFailure::Cancelled),
        bin_dir = ctx.steps.crossover_bin_dir() => bin_dir,
    };
    let detect = detect_crossover(
        &*ctx.tools,
        Policy::Overlay,
        DetectInput {
            bin_dir: bin_dir.as_deref(),
            app_folder: Some(&ctx.context.app_folder),
            is_mac: ctx.context.platform == "darwin",
        },
    );
    let crossover = tokio::select! {
        biased;
        () = token.cancelled() => return Err(PrepareFailure::Cancelled),
        detected = detect => detected,
    }
    .map_err(|refusal| {
        PrepareFailure::Step(overlay_step_error(
            OverlayStep::from_wire(refusal.step).unwrap_or(OverlayStep::CrossoverDetect),
            &refusal.cause,
        ))
    })?;
    // `runner_input` answers `Err` with only a failed outcome (a bad app folder); it is never the ready one.
    let input = runner_input(Policy::Overlay, &ctx.context.app_folder, crossover, None)
        .map_err(refused_input)?;
    let ready = {
        let clock = &*ctx.clock;
        let mut clone_ctx = CloneCtx::new(&*ctx.tools, &ctx.flights, &token, clock);
        let suffix = ctx.partial_suffix.as_deref();
        if let Some(suffix) = suffix {
            clone_ctx.partial_suffix = suffix;
        }
        failure_of(ensure_runner(&clone_ctx, Policy::Overlay, &input).await)?
    };
    let tokens = build_overlay_cx_tokens(&env_args(ctx, app_id, input_module, probe))
        .map_err(PrepareFailure::Step)?;
    Ok((ready, tokens))
}

/// `prepareTcpOverlay`: see the module documentation. Never fails and never blocks a launch: every failure is a notice or a
/// fixed-word log line, and the answer is always settings the launch can run with.
pub async fn prepare_tcp(ctx: &OverlayPrepareCtx, input: TcpPrepareInput) -> TcpOverlay {
    let mut run = Run::default();
    let answer = match prepare_inner(ctx, &input, &mut run).await {
        Ok(answer) => answer,
        Err(Thrown) => {
            // The TypeScript's catch-all: log, clear a runner this call registered, answer the settings (else the ones
            // handed in: the read can only fail for a bad app id).
            ctx.notices.warn(&format!(
                "SteamGame: appId {} overlay setup threw, launching without the overlay",
                input.app_id
            ));
            if run.registered {
                ctx.runners.clear(&input.app_id);
            }
            let settings = settings_after_runner_clear(ctx, &input)
                .unwrap_or_else(|Thrown| input.settings.clone());
            TcpOverlay {
                settings,
                overlay: None,
            }
        }
    };
    // The TypeScript's `finally`: the one outcome line, after every other effect, on every exit.
    log_overlay_input_outcome(
        &*ctx.notices,
        &input.app_id,
        run.candidate.as_deref(),
        &run.carried,
    );
    answer
}

async fn notify(ctx: &OverlayPrepareCtx, app_id: &str, step: OverlayStep, cause: &str) {
    notify_overlay_setup_failed(&*ctx.notices, &*ctx.state, app_id, step, cause).await;
}

/// The wine's `bin` directory of a registered runner, and the runner's own directory above `CrossOver/`: a registered
/// overlay or DRM runner's wine is `<runner>/CrossOver/bin/wine` (`isValidDrmRunner` holds the layout).
fn runner_dirs(entry: &RunnerEntry) -> (String, String) {
    let bin_dir = dirname(&entry.settings.wine_version.bin);
    let cx_root = dirname(&bin_dir);
    (bin_dir, dirname(&cx_root))
}

async fn prepare_inner(
    ctx: &OverlayPrepareCtx,
    input: &TcpPrepareInput,
    run: &mut Run,
) -> Result<TcpOverlay, Thrown> {
    let app_id = input.app_id.as_str();
    let fallback_engine = match &input.selection {
        Some(selection) => selection.non_crossover,
        None => input.settings.wine_version.kind != WineKind::Crossover,
    };
    let mut ready: Option<(RunnerReady, Vec<String>)> = None;
    let mut env_vars: Option<Vec<EnvEntry>> = None;
    if fallback_engine {
        if !input.overlay_off && resolve_launch_overlay(ctx, app_id).enabled {
            run.candidate =
                overlay_input_arg(&ctx.context, &*ctx.notices, app_id, OverlayRoute::Env);
            let probe = overlay_probe_arg(&ctx.context, &*ctx.notices, app_id, (ctx.clock)());
            match prepare_overlay_env(ctx, app_id, run.candidate.as_deref(), probe) {
                Err(error) => notify(ctx, app_id, error.step, &error.cause).await,
                Ok(vars) => {
                    ctx.notices.info(&format!(
                        "SteamGame: appId {app_id} overlay=env reason=fallback-engine (D-07)"
                    ));
                    env_vars = Some(vars);
                }
            }
        }
    } else if !input.overlay_off && resolve_launch_overlay(ctx, app_id).enabled {
        run.candidate =
            overlay_input_arg(&ctx.context, &*ctx.notices, app_id, OverlayRoute::TcpClone);
        let probe = overlay_probe_arg(&ctx.context, &*ctx.notices, app_id, (ctx.clock)());
        match prepare_overlay_launch(ctx, app_id, run.candidate.as_deref(), probe).await {
            Err(PrepareFailure::Step(error)) => notify(ctx, app_id, error.step, &error.cause).await,
            // Quitting: no overlay, nothing said, nothing more to end or register.
            Err(PrepareFailure::Cancelled) => {
                return Ok(TcpOverlay {
                    settings: settings_after_runner_clear(ctx, input)?,
                    overlay: None,
                });
            }
            Ok(built) => ready = Some(built),
        }
    }
    let previous = input.previous_runner.as_ref().map(runner_dirs);
    let next_dir = ready.as_ref().map(|(runner, _)| runner.runner_dir.as_str());
    // A runner change ends the PREVIOUS runner's wineserver (a clone never joins a stock wineserver or the reverse).
    if let Some((previous_bin_dir, previous_dir)) = &previous {
        if next_dir != Some(previous_dir.as_str()) {
            end_session(ctx, input, Some(PathBuf::from(previous_bin_dir))).await;
        }
    }
    // Debug gothic-remake-relaunch-after-qu (RF1 on the bridge path): every CrossOver launch's engine pre-flight runs the
    // stock `wine --demo-status` probe, which boots this bottle's STOCK wineserver without the launch's sync environment and
    // leaves it up about 3 s after the probe ends. A game client started with WINEMSYNC=1 (the macOS default) that meets
    // that server exits at once with no output, so the Play button flickers to Launching and back. The stop used to run
    // only on a runner change, which is true for the first launch of a boot and false for every later one (the overlay
    // registry entry outlives the game), so a relaunch in the same boot never started. Stop the probe's server on every
    // CrossOver launch, after the previous runner's. Nothing of this game's runs in the bottle at this point: a live monitor
    // for the appId answers a second Play before it gets here, and a game a crashed GameLib left open has one from the boot
    // scan (`session::adopt`).
    // Debug steam-fallback-engine-relaunch: the same holds for a built-in engine chosen BECAUSE the probe said expired /
    // broken / inconclusive. The Staging client does not join that CrossOver server, it exits 1 within 0.05 s ("version
    // mismatch 1809/965"), and the engine switch's own kill only runs on a real change (launch 1: crossover -> pin), so a
    // relaunch met the probe's server whenever it spawned inside that server's last second or so. An override to a pin or a
    // Wine Manager build is never probed (no server to stop) and cx-missing has no CrossOver to ask.
    if probe_started_stock_server(input.selection.as_ref(), fallback_engine) {
        end_session(ctx, input, None).await;
    }
    if let Some((runner, tokens)) = ready {
        let drm_runner = DrmBridgeRunner::from(&runner);
        let registered =
            match drm_runner_entry(&*ctx.settings, app_id, &drm_runner, RunnerKind::Overlay) {
                Ok(entry) => ctx.runners.set(app_id, entry),
                Err(_) => false,
            };
        if registered {
            run.registered = true;
            ctx.notices.info(&format!(
                "bottle: appId {app_id} uses overlay runner crossover-{}",
                runner.crossover_build
            ));
            let settings = ctx
                .steps
                .bridge_bottle_settings(app_id)
                .map_err(|_| Thrown)?;
            run.carried = tokens.clone();
            return Ok(TcpOverlay {
                settings,
                overlay: Some(OverlayLaunch::CxEnv {
                    tokens,
                    runner_bin: runner.wrapper_bin,
                }),
            });
        }
        notify(
            ctx,
            app_id,
            OverlayStep::Clone,
            "overlay runner registration refused",
        )
        .await;
    }
    // Stock CrossOver (or the fallback engine) again: a previous overlay entry was already cleared by the head, so a stale
    // clone wineVersion must not ride along. That holds for the fallback engine too: `settings` came from the engine
    // selection BEFORE the clear, when the registered clone still outranked the selection, so it names the clone's runner
    // and not the engine's (debug engine-override-ignored-bridge).
    let settings = settings_after_runner_clear(ctx, input)?;
    if let Some(vars) = env_vars {
        run.carried = vars
            .iter()
            .map(|v| format!("{}={}", v.key, v.value))
            .collect();
        return Ok(TcpOverlay {
            settings,
            overlay: Some(OverlayLaunch::Env { vars }),
        });
    }
    Ok(TcpOverlay {
        settings,
        overlay: None,
    })
}

/// The notice cause of a DRM runner whose wineloader is not re-signed (`launchDrmModeGame`).
pub const DRM_NOT_RESIGNED_CAUSE: &str = "DRM runner wineloader not re-signed";

/// `prepareOverlayTokens` (the DRM route): the inputs (Mac Steam's two dylibs, then the shim), then the `CX_ENV` tokens. Never
/// panics; the error is the step and the fixed cause the TypeScript answered.
pub fn prepare_overlay_tokens(args: &OverlayEnvArgs) -> Result<Vec<String>, OverlayStepError> {
    check_overlay_inputs(Path::new(&args.shim_path), Path::new(&args.steam_bin_dir))?;
    build_overlay_cx_tokens(args)
}

/// The overlay's route on the DRM clone (`launchDrmModeGame`'s overlay block, D-05): the tokens its `CX_ENV` carries.
///
/// In the TypeScript's order: the policy (and its `overlay=<on|off> source=<s>` line); off answers nothing; a runner whose
/// wineloader is not re-signed notifies step `resign` and answers nothing (Phase 60 D-05/D-08: injected dylibs are loaded
/// only by a re-signed wineloader); else the input fix's route line (the DRM route never carries the fix, `reason=route`),
/// the probe, the inputs and the tokens, a failure notified. Fail open: every refusal answers no tokens and the DRM launch goes
/// on without the overlay. The DRM component's own failures never pass here (they are the DRM seam's fail-closed path).
pub async fn prepare_drm_tokens(
    ctx: &OverlayPrepareCtx,
    request: &DrmOverlayRequest,
) -> Vec<String> {
    let app_id = request.app_id.as_str();
    if !resolve_launch_overlay(ctx, app_id).enabled {
        return Vec::new();
    }
    if !request.wineloader_resigned {
        notify(ctx, app_id, OverlayStep::Resign, DRM_NOT_RESIGNED_CAUSE).await;
        return Vec::new();
    }
    // The route logs its own line and answers no candidate, so there is no outcome line to follow.
    let input = overlay_input_arg(&ctx.context, &*ctx.notices, app_id, OverlayRoute::Drm);
    let probe = overlay_probe_arg(&ctx.context, &*ctx.notices, app_id, (ctx.clock)());
    let mut args = env_args(ctx, app_id, input.as_deref(), probe);
    args.steam_bin_dir = request.mac_steam_client_dir.to_string_lossy().into_owned();
    match prepare_overlay_tokens(&args) {
        Ok(tokens) => tokens,
        Err(error) => {
            notify(ctx, app_id, error.step, &error.cause).await;
            Vec::new()
        }
    }
}

/// One wineserver end of the bottle, within the DRM setup's bound.
async fn end_session(ctx: &OverlayPrepareCtx, input: &TcpPrepareInput, bin_dir: Option<PathBuf>) {
    let bottle = Some(input.settings.wine_crossover_bottle.clone()).filter(|b| !b.is_empty());
    ctx.steps
        .end_session_with(
            input.app_id.clone(),
            bottle,
            input.facts.clone(),
            bin_dir,
            DRM_END_SESSION_TIMEOUT_MS,
        )
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(reason: &str, non_crossover: bool) -> RegisteredSelection {
        RegisteredSelection {
            non_crossover,
            reason: reason.to_string(),
        }
    }

    #[test]
    fn the_cmdtab_module_is_carried_only_when_it_is_a_file_beside_the_shim() {
        let dir = tempfile::tempdir().expect("a folder");
        let shim = dir.path().join("overlay_shim.dylib");
        let module = dir.path().join("overlay_cmdtab.dylib");
        assert_eq!(built_cmdtab(&shim), None);
        fs::create_dir(&module).expect("a folder in its place");
        assert_eq!(built_cmdtab(&shim), None);
        fs::remove_dir(&module).expect("removed");
        fs::write(&module, b"x").expect("written");
        assert_eq!(
            built_cmdtab(&shim),
            Some(module.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn every_crossover_launch_ends_the_stock_server() {
        assert!(probe_started_stock_server(None, false));
        assert!(probe_started_stock_server(
            Some(&selection("cx-healthy", false)),
            false
        ));
    }

    #[test]
    fn a_fallback_engine_chosen_from_the_probe_ends_it_and_the_others_do_not() {
        for reason in ["cx-expired", "cx-broken", "cx-inconclusive"] {
            assert!(
                probe_started_stock_server(Some(&selection(reason, true)), true),
                "{reason}"
            );
        }
        for reason in ["override", "cx-missing"] {
            assert!(
                !probe_started_stock_server(Some(&selection(reason, true)), true),
                "{reason}"
            );
        }
        assert!(!probe_started_stock_server(None, true));
    }

    #[test]
    fn the_environment_is_read_through_exactly_the_three_named_variables() {
        use std::cell::RefCell;
        let asked = RefCell::new(Vec::new());
        let env = OverlayEnv::from_lookup(&|name| {
            asked.borrow_mut().push(name.to_string());
            match name {
                "GAMELIB_OVERLAY_INPUT_FIX" => Some("off".to_string()),
                "GAMELIB_OVERLAY_RELEASE_EXPERIMENT" => Some("key:release".to_string()),
                _ => None,
            }
        });
        assert_eq!(
            asked.into_inner(),
            [
                "GAMELIB_OVERLAY_INPUT_FIX",
                "GAMELIB_OVERLAY_INPUT_PROBE",
                "GAMELIB_OVERLAY_RELEASE_EXPERIMENT"
            ]
        );
        assert_eq!(
            env,
            OverlayEnv {
                input_fix: Some("off".to_string()),
                input_probe: None,
                release_experiment: Some("key:release".to_string()),
            }
        );
        // The process read is the same three names over the process environment.
        let process = OverlayEnv::from_process();
        let again = OverlayEnv::from_lookup(&|name| std::env::var(name).ok());
        assert_eq!(process, again);
    }

    #[test]
    fn a_runner_names_the_directories_above_its_wine() {
        let settings: GameSettingsView = serde_json::from_value(serde_json::json!({
            "wineVersion": {
                "bin": "/r/steam-bridge/overlay/runners/crossover-1.2.3/CrossOver/bin/wine",
                "type": "crossover"
            }
        }))
        .expect("settings with a wine");
        let entry = RunnerEntry {
            kind: RunnerKind::Overlay,
            settings,
        };
        assert_eq!(
            runner_dirs(&entry),
            (
                "/r/steam-bridge/overlay/runners/crossover-1.2.3/CrossOver/bin".to_string(),
                "/r/steam-bridge/overlay/runners/crossover-1.2.3".to_string()
            )
        );
    }
}
