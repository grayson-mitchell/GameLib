//! The head's overlay seam, production fill (Phase 97.2-05, D-05, D-11, D-13).
//!
//! [`ProdOverlaySeam`] is the [`OverlaySeam`] the launch head runs its TCP arm over once the overlay is ported. It owns the two
//! halves of the TypeScript's overlay that the head reaches:
//!
//! - **`prepare_tcp`** (`prepareTcpOverlay`): the head's [`TcpOverlayRequest`] mapped onto [`prepare_tcp`] (97.2-04). The request
//!   carries what only the head knows (the settings the engine choice produced, the runner the title held, the reason of the
//!   selection this run registered, whether the launch is without Steam, the bottle's facts); everything else the TypeScript
//!   reached through its deps (the policy's reads, the paths, the dylibs, the tool port, the registry) is handed to the seam
//!   once, at construction ([`ProdOverlaySeamParts`], as `ProdDrmSeamParts` does for the DRM seam, Open Question 4).
//! - **`prepare_drm_tokens`** (the overlay block of `launchDrmModeGame`, 97.2-06): the DRM clone's route, called by the DRM seam
//!   ([`crate::drm::seam`]) with the head's own overlay seam, so the policy, the notices and the paths are one.
//! - **`merge_for_launch`** (the overlay block of `fireBridgeWineLaunch`): the fire step's two merge branches. `env` merges the
//!   fallback engine's overlay variables into the environment options (its own runner stands, no restore). `cx-env` first puts
//!   the registered clone runner back when a launch step changed the wine (one runner per bottle, T-60-08-04), then appends the
//!   `CX_ENV` tokens. Overlay tokens are injected only when they were actually applied, and a merge that is refused notifies
//!   step `env` and launches without the overlay (fail open).
//!
//! **The wine log (D-11, T-97.2-18, T-97.2-19).** An injected launch is handed the path of the overlay's wine log: the trace root
//! is made (`0700`, a real directory) and the old logs pruned by [`prepare_overlay_wine_log`], and the launch op's `O_NOFOLLOW`
//! open creates the file. The info line says the log is ready and names no path (a recorded delta of the TypeScript's line).
//!
//! **Notes on what differs from the TypeScript, none reachable by a player.**
//! - The `env` branch's merge cannot fail here ([`merge_overlay_env_vars`] is total), where the TypeScript wrapped it in a
//!   `try`; the `cx-env` merge's refusal (a token that closes its quoted value early) is the TypeScript's own check, and no
//!   token the preparation builds can hold a quote (`safePath` refuses one), so it is unit-tested here, not recorded.
//! - A restore that cannot read the bridge settings (the TypeScript's throw) launches without the overlay, with one warning.
//!
//! Built dark (D-13): nothing in `src-tauri/src` constructs this before the 97.3 cutover.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;

use super::notice::{notify_overlay_setup_failed, OverlayStep};
use super::prepare::{
    prepare_drm_tokens, prepare_tcp, OverlayContext, OverlayPrepareCtx, RegisteredSelection,
    TcpPrepareInput,
};
use super::steps::{OverlayStatePort, OverlaySteps};
use super::tokens::{append_cx_env_tokens, merge_overlay_env_vars};
use super::wine_log::prepare_overlay_wine_log;
use crate::clone::flights::RunnerFlights;
use crate::clone::ports::RunToolPort;
use crate::head::ports::{
    DrmOverlayRequest, NoticePorts, OverlayLaunch, OverlayMergeRequest, OverlayMerged, OverlaySeam,
    SettingsSource, TcpOverlay, TcpOverlayRequest,
};
use crate::head::settings::RunnerRegistry;

/// The cause of a `cx-env` merge the tokens refused (the TypeScript's `appendCxEnvTokens` answer).
const INVALID_CX_ENV: &str = "invalid CX_ENV value";

/// The three dylibs `pnpm build-steam-bridge` builds for the overlay, under one directory (`public/bin/<arch>/darwin` in a
/// checkout, the packaged resource directory in a release). The shell passes the directory it already resolves for the
/// bridge shims, and these are the names in it (`builtOverlayShimPath`, `builtOverlayInputPath`,
/// `builtOverlayInputProbePath`). The paths are the seam's, not `BridgePaths`' (97.2-05: `BridgePaths` is built in fourteen
/// files and would hold paths nothing reads until 97.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayDylibs {
    /// `overlay_shim.dylib`: injected first.
    pub shim: PathBuf,
    /// `overlay_input.dylib`: the input fix, injected after Mac Steam's renderer.
    pub input: PathBuf,
    /// `overlay_input_probe.dylib`: the developer probe, armed only by a process variable.
    pub input_probe: PathBuf,
}

impl OverlayDylibs {
    /// The three built dylibs in `built_dir`.
    pub fn under(built_dir: &Path) -> OverlayDylibs {
        OverlayDylibs {
            shim: built_dir.join("overlay_shim.dylib"),
            input: built_dir.join("overlay_input.dylib"),
            input_probe: built_dir.join("overlay_input_probe.dylib"),
        }
    }
}

/// What the seam is built over: the machine and install the overlay reads, its two ports, and the head's own `Arc`s (the
/// notice and settings ports and the one runner registry), so the seam and the head see one registry.
pub struct ProdOverlaySeamParts {
    /// The platform, the app folder, the user's home, the built dylibs and the three process variables (read once by the
    /// caller, T-88-33).
    pub context: OverlayContext,
    /// The preparation's reads and the wineserver end (production: [`super::steps::ProdOverlaySteps`]).
    pub steps: Arc<dyn OverlaySteps>,
    /// The two engine pushes (production: [`super::steps::ProdOverlayStatePort`]).
    pub state: Arc<dyn OverlayStatePort>,
    /// The notices and the log lines.
    pub notices: Arc<dyn NoticePorts>,
    /// The global settings and CrossOver's wine, which the registered runner's settings are composed from; also the registry of
    /// non-CrossOver engine selections.
    pub settings: Arc<dyn SettingsSource>,
    /// The head's runner registry: the overlay runner is registered here.
    pub runners: Arc<RunnerRegistry>,
    /// The clone core's five tools.
    pub tools: Arc<dyn RunToolPort>,
    /// The single-flight map of the clone core, one per boot.
    pub flights: Arc<RunnerFlights>,
    /// Production: `gamelib_core::shutdown::global().clone()`.
    pub shutdown: Shutdown,
    /// Milliseconds since the epoch: the clone's marker clock, the probe log's stamp and the wine log's name.
    pub clock_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// The name of a new partial directory after `.crossover-<build>.partial-`; `None` is the random name (a test pins it).
    pub partial_suffix: Option<Arc<dyn Fn() -> String + Send + Sync>>,
}

struct Inner {
    prepare: OverlayPrepareCtx,
    app_folder: PathBuf,
    clock_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
}

/// The production [`OverlaySeam`]. Cheap to clone; one per process.
#[derive(Clone)]
pub struct ProdOverlaySeam {
    inner: Arc<Inner>,
}

impl ProdOverlaySeam {
    pub fn new(parts: ProdOverlaySeamParts) -> ProdOverlaySeam {
        let app_folder = parts.context.app_folder.clone();
        let clock_ms = parts.clock_ms.clone();
        ProdOverlaySeam {
            inner: Arc::new(Inner {
                prepare: OverlayPrepareCtx {
                    context: parts.context,
                    steps: parts.steps,
                    notices: parts.notices,
                    state: parts.state,
                    runners: parts.runners,
                    settings: parts.settings,
                    tools: parts.tools,
                    flights: parts.flights,
                    shutdown: parts.shutdown,
                    clock: parts.clock_ms,
                    partial_suffix: parts.partial_suffix,
                },
                app_folder,
                clock_ms,
            }),
        }
    }
}

impl OverlaySeam for ProdOverlaySeam {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        let inner = self.inner.clone();
        Box::pin(async move { inner.prepare_tcp(request).await })
    }

    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        let inner = self.inner.clone();
        Box::pin(async move { inner.merge_for_launch(request).await })
    }

    fn prepare_drm_tokens(&self, request: DrmOverlayRequest) -> BoxFuture<Vec<String>> {
        let inner = self.inner.clone();
        Box::pin(async move { prepare_drm_tokens(&inner.prepare, &request).await })
    }
}

impl Inner {
    /// `prepareTcpOverlay` for the head's request.
    async fn prepare_tcp(&self, request: TcpOverlayRequest) -> TcpOverlay {
        // `engineSelectionView.get(appId)`: the reason the head registered, and whether the choice was a non-CrossOver
        // engine (read from the head's own selection registry, so the seam holds no second copy).
        let selection = request.selection_reason.map(|reason| RegisteredSelection {
            non_crossover: self
                .prepare
                .settings
                .engine_selection(&request.app_id)
                .is_some(),
            reason,
        });
        prepare_tcp(
            &self.prepare,
            TcpPrepareInput {
                app_id: request.app_id,
                settings: request.settings,
                previous_runner: request.previous_runner,
                selection,
                overlay_off: request.overlay_off,
                facts: request.facts,
            },
        )
        .await
    }

    /// The fire step's overlay merge (`fireBridgeWineLaunch`). With no overlay the settings come back as they went in.
    async fn merge_for_launch(&self, request: OverlayMergeRequest) -> OverlayMerged {
        let OverlayMergeRequest {
            app_id,
            settings,
            overlay,
        } = request;
        let none = |settings| OverlayMerged {
            settings,
            injected: false,
            wine_log: None,
            shim_lines: Vec::new(),
        };
        let Some(overlay) = overlay else {
            return none(settings);
        };
        let notices = &*self.prepare.notices;
        let settings = match overlay {
            // Fallback engine (D-07): its own runner stands; no restore.
            OverlayLaunch::Env { vars } => {
                let mut settings = settings;
                settings.environment_options =
                    merge_overlay_env_vars(&settings.environment_options, &vars);
                settings
            }
            OverlayLaunch::CxEnv { tokens, runner_bin } => {
                // One runner per bottle (T-60-08-04): a known fix must not swap it.
                let mut settings = settings;
                if settings.wine_version.bin != runner_bin {
                    notices.warn(&format!(
                        "SteamGame: a launch step changed the wine runner for appId {app_id}; restoring the overlay clone runner"
                    ));
                    match self.prepare.steps.bridge_bottle_settings(&app_id) {
                        Ok(registered) => settings.wine_version = registered.wine_version,
                        Err(_) => {
                            notices.warn(&format!(
                                "SteamGame: appId {app_id} the overlay clone runner could not be restored, launching without the overlay"
                            ));
                            return none(settings);
                        }
                    }
                }
                match append_cx_env_tokens(&settings.environment_options, &tokens) {
                    Some(env) => {
                        settings.environment_options = env;
                        settings
                    }
                    None => {
                        notify_overlay_setup_failed(
                            notices,
                            &*self.prepare.state,
                            &app_id,
                            OverlayStep::Env,
                            INVALID_CX_ENV,
                        )
                        .await;
                        return none(settings);
                    }
                }
            }
        };
        // An injected launch gets the overlay's own wine log: the path only (the op opens it, `O_NOFOLLOW`, D-11).
        let wine_log =
            prepare_overlay_wine_log(Path::new(&self.app_folder), &app_id, (self.clock_ms)())
                .map(|path| path.to_string_lossy().into_owned());
        if wine_log.is_some() {
            notices.info(&format!(
                "SteamGame: overlay launch appId {app_id}: wine log ready"
            ));
        }
        OverlayMerged {
            settings,
            injected: true,
            wine_log,
            shim_lines: Vec::new(),
        }
    }
}
