//! The production DRM seam (Phase 97.1-10): the preflight, the setup, the other-session guard and the launch preparation behind
//! the head's two-phase [`DrmSeam`].
//!
//! [`ProdDrmSeam::prepare`] runs, in the TypeScript's order (`gameBridgeLaunch.ts`):
//!
//! 1. [`run_preflight`]: the marker reconcile, the offline pre-check, the CrossOver-only pre-flight and the bottle's return to
//!    CrossOver. A refusal sent its notice; the seam sends the terminal `done`.
//! 2. [`run_setup`]: the whole DRM setup (97.1-09). It sends its own notice on a failure and, when a progress frame went out,
//!    its own one `done`, so the seam sends none for a failed or an aborted setup (Pitfall 7).
//! 3. [`prepare_drm_launch`]: the other-session guard, Mac Steam's dylib, the trace file, the anchor and the `C:\` paths, then
//!    the Steam Cloud download (261230-vn4), which gates nothing and stops nothing. A stop sends its notice ([`report_stop`])
//!    and the seam sends the terminal `done` (WR-01).
//! 4. the overlay's DRM route (97.2-06, D-05): `launchDrmModeGame`'s overlay block, asked of the head's own overlay seam
//!    ([`ProdDrmSeamParts::overlay`]). It is fail-open (a refusal is a notice and no tokens, never a stopped launch), where
//!    steps 1 to 3 are fail-closed.
//!
//! It answers [`DrmPrepared::Ready`] with the [`DrmReady`] the head's one fire step starts, or [`DrmPrepared::NotStarted`] after
//! every notice and the terminal `done` are out. It never marks the bridge failed and never reroutes to bottled Steam (D-12).
//!
//! **Dark (D-13).** Nothing live builds this: Play, a renderer channel and boot do not name it. The 97.3 cutover builds it
//! beside `HeadCtx`: one [`ProdDrmSeam`] per process, over the one [`crate::drm::steps::ProdDrmSteps`], the head's notice and
//! engine ports and the head's shared [`RunnerRegistry`].
//!
//! **The shutdown contract.** The setup holds the `steambridge-drm` registrant for exactly its duration and ends on the
//! quit token, and the head's run holds its own. The seam spawns nothing but two bounded helper runs: the other-session
//! reading, a blocking read the op itself ran (`steambridge_other_session`), and the Steam Cloud download, on a plain OS
//! thread that holds `steambridge-cloud-sync` for as long as it runs (at most 45 s; the helper runner ends its child at the
//! quit token).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use serde_json::json;

use super::launch::{prepare_drm_launch, report_stop, DrmLaunchPorts};
use super::preflight::{run_preflight, PreflightOutcome, PreflightPorts};
use super::setup::{
    run_setup, DrmSetupArgs as SetupArgs, DrmSetupCtx, DrmSetupResult, SetupFlights,
};
use super::steps::DrmSteps;
use crate::head::notices::send_launch_done;
use crate::head::ports::{
    DrmOverlayRequest, DrmPrepared, DrmSeam, DrmSetupArgs, EnginePorts, NoticePorts, OverlaySeam,
    SettingsSource,
};
use crate::head::settings::RunnerRegistry;
use crate::helper::cloud_sync::{sync_before_launch, CloudOff, CloudVerdict};
use crate::session::server_watch::off_runtime;

/// The registrant the Steam Cloud download holds while it runs.
const CLOUD_REGISTRANT: &str = "steambridge-cloud-sync";

/// What the production seam reads of the machine: the user's home, the existence check, the clock and the other-session
/// reading (`steambridge_other_session`, in process).
pub struct ProdDrmLaunchPorts {
    user_home: PathBuf,
}

impl ProdDrmLaunchPorts {
    pub fn new(user_home: PathBuf) -> ProdDrmLaunchPorts {
        ProdDrmLaunchPorts { user_home }
    }
}

impl DrmLaunchPorts for ProdDrmLaunchPorts {
    fn user_home(&self) -> PathBuf {
        self.user_home.clone()
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(0))
    }

    fn other_session_playing(&self, app_id: &str) -> BoxFuture<bool> {
        let args = json!({ "appId": app_id });
        Box::pin(async move {
            // The guard reads Mac Steam through its helper and may settle for a couple of seconds: a bounded blocking read, off
            // the async workers. Only a positive `playing` blocks; a failed or unreadable reading does not (as the TypeScript's
            // guard did).
            let reading = tokio::task::spawn_blocking(move || {
                crate::helper::ops::other_session_op(std::slice::from_ref(&args))
            })
            .await;
            matches!(
                reading,
                Ok(Ok(reply)) if reply.get("kind").and_then(serde_json::Value::as_str) == Some("playing")
            )
        })
    }

    fn cloud_sync(&self, app_id: &str, offline: bool) -> BoxFuture<CloudVerdict> {
        let app_id = app_id.to_string();
        Box::pin(async move {
            let Some(ctx) = crate::helper::current() else {
                return CloudVerdict::off(CloudOff::NoAnswer);
            };
            // Up to 45 s of blocking read: a plain OS thread, never `spawn_blocking` (96.1 CR-01).
            let shutdown = ctx.shutdown.clone();
            off_runtime(&shutdown, CLOUD_REGISTRANT, move || {
                sync_before_launch(&ctx, &app_id, offline)
            })
            .await
            .unwrap_or(CloudVerdict::off(CloudOff::NoAnswer))
        })
    }
}

/// What the seam is built over. The head's own `Arc`s are handed in (the notice and engine ports, the settings source and the
/// one runner registry); the single-flight table is fresh (one per process).
pub struct ProdDrmSeamParts {
    /// The setup's sub-steps (production: [`crate::drm::steps::ProdDrmSteps`]).
    pub steps: Arc<dyn DrmSteps>,
    /// The engine ports the preflight calls.
    pub engine: Arc<dyn EnginePorts>,
    /// The settings the preflight's prepare request is composed from.
    pub settings: Arc<dyn SettingsSource>,
    /// The notices and the status frames.
    pub notices: Arc<dyn NoticePorts>,
    /// The head's runner registry, which the setup registers the DRM runner in.
    pub runners: Arc<RunnerRegistry>,
    /// What the launch preparation reads of the machine.
    pub launch: Arc<dyn DrmLaunchPorts>,
    /// The shutdown registry the setup registers with (production: `gamelib_core::shutdown::global()`).
    pub shutdown: Shutdown,
    /// The head's own overlay seam, shared with the head (one `Arc`), so the policy, the notices and the paths are one: the
    /// DRM clone's overlay tokens are asked of it right after the launch preparation (97.2-06, D-05).
    pub overlay: Arc<dyn OverlaySeam>,
}

struct Inner {
    parts: ProdDrmSeamParts,
    flights: SetupFlights,
}

/// The production [`DrmSeam`]. Cheap to clone; one per process.
#[derive(Clone)]
pub struct ProdDrmSeam {
    inner: Arc<Inner>,
}

impl ProdDrmSeam {
    pub fn new(parts: ProdDrmSeamParts) -> ProdDrmSeam {
        ProdDrmSeam {
            inner: Arc::new(Inner {
                parts,
                flights: SetupFlights::new(),
            }),
        }
    }
}

/// The setup's args from the head's hand-off.
fn setup_args(args: &DrmSetupArgs) -> SetupArgs {
    SetupArgs {
        app_id: args.app_id.clone(),
        app_folder: args.app_folder.clone(),
        bottle_name: args.bottle_name.clone(),
        exe_path: args.exe_path.clone(),
        install_root: args.install_root.clone(),
        installdir: args.installdir.clone(),
        wrapper: args.drm_wrapper,
        ceg_markers: args.ceg_markers.clone(),
        drm_exe: Some(args.drm_exe.clone()),
    }
}

impl Inner {
    async fn prepare(&self, args: DrmSetupArgs) -> DrmPrepared {
        let parts = &self.parts;
        let notices = &*parts.notices;
        let app_id = args.app_id.as_str();

        let preflight = PreflightPorts {
            engine: &*parts.engine,
            notices,
            settings: &*parts.settings,
            runners: &parts.runners,
        };
        if run_preflight(&preflight, &args).await == PreflightOutcome::Refused {
            send_launch_done(notices, app_id);
            return DrmPrepared::NotStarted;
        }

        let ctx = DrmSetupCtx {
            steps: &*parts.steps,
            notices,
            runners: &parts.runners,
            flights: &self.flights,
            shutdown: &parts.shutdown,
        };
        let ready = match run_setup(&ctx, &setup_args(&args)).await {
            DrmSetupResult::Ready(ready) => ready,
            // A failure sent its own notice and, when progress went out, its one `done`; a quit sent no notice. Neither
            // marks the bridge failed or reroutes (D-12).
            DrmSetupResult::Failed { .. } | DrmSetupResult::Aborted => {
                return DrmPrepared::NotStarted;
            }
            DrmSetupResult::NotApplicable => {
                // The head decided the mode from the same read: a launch that is not DRM never reaches the seam.
                notices.warn(&format!(
                    "SteamGame: appId {app_id} DRM setup answered not-applicable; not launching"
                ));
                send_launch_done(notices, app_id);
                return DrmPrepared::NotStarted;
            }
        };

        let prepared = prepare_drm_launch(&*parts.launch, &ready, &args).await;
        match prepared {
            Ok(mut launch) => {
                // `launchDrmModeGame`'s overlay block: after the anchor and the `C:\` path, before the fire. The DRM component is
                // fail-closed (above); the overlay is fail-open, so a refusal here only means no tokens.
                launch.overlay_tokens = parts
                    .overlay
                    .prepare_drm_tokens(DrmOverlayRequest {
                        app_id: args.app_id.clone(),
                        wineloader_resigned: ready.runner.wineloader_resigned == Some(true),
                        mac_steam_client_dir: launch.mac_steam_client_dir.clone(),
                    })
                    .await;
                DrmPrepared::Ready(Box::new(launch))
            }
            Err(stop) => {
                report_stop(notices, app_id, &stop);
                send_launch_done(notices, app_id);
                DrmPrepared::NotStarted
            }
        }
    }
}

impl DrmSeam for ProdDrmSeam {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared> {
        let inner = Arc::clone(&self.inner);
        Box::pin(async move { inner.prepare(args).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::{reset_for_test, SLOT_TURN};

    /// Whether the other-session reading of `app_id` blocks, with the helper slot empty (the slot is process-wide, so the test
    /// holds its turn).
    fn blocks_with_no_helper(app_id: &str) -> bool {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let ports = ProdDrmLaunchPorts::new(PathBuf::from("/home/player"));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build the test runtime")
            .block_on(ports.other_session_playing(app_id))
    }

    #[test]
    fn an_other_session_reading_before_the_helper_is_installed_does_not_block() {
        assert!(
            !blocks_with_no_helper("206060"),
            "not-ready is an unreadable reading, which never blocks (as the TypeScript's guard)"
        );
    }

    #[test]
    fn a_cloud_download_before_the_helper_is_installed_is_off() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let ports = ProdDrmLaunchPorts::new(PathBuf::from("/home/player"));
        let verdict = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build the test runtime")
            .block_on(ports.cloud_sync("206060", false));
        assert_eq!(verdict, CloudVerdict::off(CloudOff::NoAnswer));
    }

    #[test]
    fn a_malformed_app_id_is_not_a_block_either() {
        assert!(!blocks_with_no_helper(&"9".repeat(500)));
    }

    #[test]
    fn the_production_ports_read_the_real_clock_and_disk() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let ports = ProdDrmLaunchPorts::new(dir.path().to_path_buf());
        assert_eq!(ports.user_home(), dir.path());
        assert!(ports.file_exists(dir.path()));
        assert!(!ports.file_exists(&dir.path().join("absent")));
        assert!(ports.now_ms() > 1_700_000_000_000);
    }
}
