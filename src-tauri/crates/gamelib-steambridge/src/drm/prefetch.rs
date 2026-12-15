//! The DRM prefetch op (Phase 97.1-11, D-15): `steambridge_drm_prefetch`, the install-time warm-up of the downloads a DRM
//! launch would otherwise do on its first Play.
//!
//! The TypeScript did this as `runBridgeDrmPrefetch` (`prefetchDrmDownloadsOn`) at the end of a bridge install and a bridge
//! update. It is the one piece of 97.1 that live code reaches (through the two 98 drivers, edited in 97.1-12), so the op's
//! contract is pinned here before any caller exists.
//!
//! **The op.** `{ appId, drmWrapper?, cegMarkers }` strictly (`deny_unknown_fields`; a malformed payload answers
//! `steambridge_drm_prefetch:bad-args`), answering `{ status: 'ok' | 'not-applicable' | 'error', step?, cause? }`. The app
//! folder is never an argument: it is the shell's own (the userData folder, `PrefetchHost::app_folder`). The op never rejects
//! on work failure: a failed step is an `error` reply (Play will retry), and a quit is an `error` reply with the cause
//! `aborted`.
//!
//! **What it does.** [`super::setup::ensure_downloads`]: the CrossOver allowlist, the component, the runner and the Valve
//! client, with no Mac Steam check, no bottle touched and no runner registered. A mode that is not `steamclient-layer` answers
//! `not-applicable`; an appId that is not 1 to 10 digits answers `component-missing` ("invalid prefetch input"). Progress goes
//! out as the `drm-setup` status frames (`Compatibility runner`, `Steam client files`, deduplicated) through the shell's
//! frontend port, and the two log lines (`drm prefetch: appId <id> ready ...`, `... stopped at <stage> (<step>): <cause>; Play
//! will retry`) are worded here ([`ready_line`], [`stopped_line`]) and logged by `ensure_downloads`: appIds, step words and
//! source words only (T-28-04).
//!
//! **Shutdown (STM-05).** `ensure_downloads` holds one `steambridge-drm` registrant for exactly its run and races the quit
//! token through every step, so a quit ends the op with no half-built runner, component or Valve client. The op arrives
//! through [`crate::ops::dispatch`], which holds the `steambridge` registrant and refuses new work once shutdown has begun
//! (`steambridge:shutting-down`). Rust bounds each step; the TypeScript side lists the channel as unbounded (the clone's `cp`
//! alone may take 900 s, past the 10-minute long ceiling).
//!
//! **No new spawn path.** The op runs its async work on the crate's session runtime ([`crate::session::runtime`]), built on
//! first use and never at boot; every child it starts is a step's own `gamelib-proc` helper-class spawn.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::ports::Frontend;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::setup::{
    ensure_downloads, DrmDownloadsInput, DrmDownloadsResult, DrmSetupCtx, SetupFlights,
};
use super::steps::DrmSteps;
use crate::drm_stamp::Wrapper;
use crate::head::ports::NoticePorts;
use crate::head::settings::RunnerRegistry;
use crate::ops::{decode, utf16_len, DRM_PREFETCH_OP, NOT_READY};

/// The most CEG markers a payload may carry. The TypeScript capped none (the install answers an empty list, and the detect
/// only reaches the prefetch with none); the wire bound keeps a payload from being unbounded.
pub const CEG_MARKERS_MAX: usize = 64;

/// The longest CEG marker, in UTF-16 code units.
pub const CEG_MARKER_MAX: usize = 256;

/// The cause a quit answers: a fixed word, never text from the work.
pub const ABORTED_CAUSE: &str = "aborted";

/// The status channel `ensure_downloads`'s progress frames go out on.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// `steambridge_drm_prefetch`'s one argument object. The app folder is not a member: it is the shell's own.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrefetchArgs {
    /// The app id. Checked in the body (not at decode) so a bad one answers the TypeScript's `component-missing` word.
    pub app_id: String,
    /// `steamstub` or `none`; absent is the TypeScript's `undefined` (an exe that did not read), which stays on `tcp`.
    #[serde(default)]
    pub drm_wrapper: Option<String>,
    /// The launch exe's CEG markers.
    pub ceg_markers: Vec<String>,
}

impl PrefetchArgs {
    /// The payload's wire bounds, in UTF-16 code units as zod's `.length` counts them, and the one wrapper vocabulary.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= crate::ops::ID_MAX
            && self.ceg_markers.len() <= CEG_MARKERS_MAX
            && self
                .ceg_markers
                .iter()
                .all(|marker| utf16_len(marker) <= CEG_MARKER_MAX)
            && matches!(
                self.drm_wrapper.as_deref(),
                None | Some("steamstub" | "none")
            )
    }

    /// The wrapper the payload names.
    fn wrapper(&self) -> Option<Wrapper> {
        match self.drm_wrapper.as_deref() {
            Some("steamstub") => Some(Wrapper::Steamstub),
            Some("none") => Some(Wrapper::None),
            _ => None,
        }
    }
}

/// The reply's `status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrefetchStatus {
    /// Steps 2 to 5 passed.
    Ok,
    /// The mode is not `steamclient-layer`: nothing was fetched.
    NotApplicable,
    /// A step failed (Play will retry), or GameLib is quitting.
    Error,
}

/// `{ status, step?, cause? }`: what the op answers. `step` and `cause` only for an `error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefetchReply {
    pub status: PrefetchStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

impl PrefetchReply {
    fn of(status: PrefetchStatus) -> PrefetchReply {
        PrefetchReply {
            status,
            step: None,
            cause: None,
        }
    }

    /// The wire object.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({ "status": "error" }))
    }
}

/// What one prefetch runs over. The sub-steps are production's [`super::steps::ProdDrmSteps`] or a test's script.
pub struct PrefetchCtx<'a> {
    /// The sub-steps; a prefetch calls only the CrossOver allowlist, the component, the runner and the Valve client.
    pub steps: &'a dyn DrmSteps,
    /// The status frames' port (only `send_status` is used).
    pub notices: &'a dyn NoticePorts,
    /// The shutdown registry: the prefetch holds a `steambridge-drm` registrant and races its token. Production is
    /// `gamelib_core::shutdown::global()`.
    pub shutdown: &'a Shutdown,
    /// The shell's app folder (`<appFolder>/steam-bridge/drm/` holds the caches). Rust's own, never an argument.
    pub app_folder: &'a Path,
}

/// The op's answer for `args` over `ctx`. Never fails the caller: every outcome is a reply.
pub async fn run_prefetch(ctx: &PrefetchCtx<'_>, args: PrefetchArgs) -> PrefetchReply {
    // A prefetch touches no runner and no bottle, so the registry and the flights of the setup are empty stand-ins that
    // `ensure_downloads` never reads.
    let runners = RunnerRegistry::new();
    let flights = SetupFlights::new();
    let setup = DrmSetupCtx {
        steps: ctx.steps,
        notices: ctx.notices,
        runners: &runners,
        flights: &flights,
        shutdown: ctx.shutdown,
    };
    let input = DrmDownloadsInput {
        app_id: args.app_id.clone(),
        app_folder: ctx.app_folder.to_path_buf(),
        wrapper: args.wrapper(),
        ceg_markers: args.ceg_markers.clone(),
    };
    match ensure_downloads(&setup, &input).await {
        DrmDownloadsResult::Ok(_) => PrefetchReply::of(PrefetchStatus::Ok),
        DrmDownloadsResult::NotApplicable => PrefetchReply::of(PrefetchStatus::NotApplicable),
        DrmDownloadsResult::Failed { step, cause, .. } => PrefetchReply {
            status: PrefetchStatus::Error,
            step: Some(step.as_str().to_string()),
            cause: Some(cause),
        },
        DrmDownloadsResult::Aborted => PrefetchReply {
            status: PrefetchStatus::Error,
            step: None,
            cause: Some(ABORTED_CAUSE.to_string()),
        },
    }
}

// ---------------------------------------------------------------------------------------------
// The shell's context
// ---------------------------------------------------------------------------------------------

/// Where the host finds the production sub-steps at every call: `None` before the shell's engine exists, which the op reads as
/// not ready. The shell builds the steps once and hands the same instance to each call, so the flight tables are per process.
pub type StepsProvider = Box<dyn Fn() -> Option<Arc<dyn DrmSteps>> + Send + Sync>;

/// What the shell installs for the op: no file is read and nothing is built at install (the steps are built on first use).
pub struct PrefetchHost {
    /// The production sub-steps, or `None` before they can be built.
    pub steps: StepsProvider,
    /// The renderer and the app-runtime bus, the progress frames' way out.
    pub frontend: Arc<dyn Frontend>,
    /// The shell's app folder.
    pub app_folder: PathBuf,
    /// The app-wide shutdown (production: `gamelib_core::shutdown::global()`).
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<PrefetchHost>>> = RwLock::new(None);

/// Serialises the unit tests that touch the slot (here and in the op dispatcher).
#[cfg(test)]
pub(crate) static SLOT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs the process's one prefetch host. `false` when one is already installed (the first stays).
pub fn install(host: Arc<PrefetchHost>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(host);
    true
}

/// The installed host, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<PrefetchHost>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed host (a test's own).
pub fn install_for_test(host: Arc<PrefetchHost>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(host);
}

/// Empties the slot (a test's own).
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// [`NoticePorts`] over the frontend: the prefetch sends status frames and nothing else, so every other method is inert.
struct FrontendNotices {
    frontend: Arc<dyn Frontend>,
}

impl NoticePorts for FrontendNotices {
    fn copy(&self, _key: &str, default: &str, _params: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn info(&self, line: &str) {
        log::info!("{line}");
    }
    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }
    fn notify(&self, _title: &str, _body: &str) {}
    fn raise_main_window(&self) {}
    fn new_ack_id(&self) -> String {
        String::new()
    }
    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        false
    }
    fn claim_drm_notice(&self, _key: &str) -> bool {
        false
    }
    fn send_frame(&self, channel: &str, payload: Value) {
        self.frontend.emit(channel, payload);
    }
    fn send_status(&self, payload: Value) {
        self.frontend.emit(STATUS_CHANNEL, payload.clone());
        self.frontend.bus(STATUS_CHANNEL, payload);
    }
    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("steambridge:prefetch-no-notices".to_string())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

/// The log line of a prefetch that passed (`prefetchDrmDownloadsOn`): the app id, the CrossOver build, the Valve client's
/// manifest version and the three source words, nothing else (T-28-04). The build and the version are digits and dots; each source
/// is a fixed word (`cache`, `download`, `clone`).
pub fn ready_line(
    app_id: &str,
    crossover_build: &str,
    client_version: &str,
    component_source: &str,
    runner_source: &str,
    valve_source: &str,
) -> String {
    format!(
        "drm prefetch: appId {app_id} ready crossover={crossover_build} client={client_version} component={component_source} runner={runner_source} valve={valve_source}"
    )
}

/// The log line of a prefetch that stopped (`prefetchDrmDownloadsOn`): the app id, the orchestrator's stage word, the step word and
/// the step's own fixed cause, then the retry note. The cause is the module's own fixed word or shape, never text from a response,
/// a path or a URL (T-28-04).
pub fn stopped_line(app_id: &str, stage: &str, step: &str, cause: &str) -> String {
    format!("drm prefetch: appId {app_id} stopped at {stage} ({step}): {cause}; Play will retry")
}

/// The `bad-args` word of this op.
fn bad_args() -> String {
    format!("{DRM_PREFETCH_OP}:bad-args")
}

/// `steambridge_drm_prefetch` over the installed host: decodes strictly, then runs [`run_prefetch`] to its end on the session
/// runtime. A synchronous entry on the shell's rustInvoke worker thread (the crate's sync-entry rule).
pub fn prefetch_op(args: &[Value]) -> Result<Value, String> {
    let wanted: PrefetchArgs = decode(DRM_PREFETCH_OP, args)?;
    if !wanted.within_bounds() {
        return Err(bad_args());
    }
    let host = current().ok_or_else(|| NOT_READY.to_string())?;
    prefetch_op_with(&host, wanted)
}

/// [`prefetch_op`] over an explicit host (a test's own).
pub fn prefetch_op_with(host: &PrefetchHost, wanted: PrefetchArgs) -> Result<Value, String> {
    if !wanted.within_bounds() {
        return Err(bad_args());
    }
    let steps = (host.steps)().ok_or_else(|| NOT_READY.to_string())?;
    let notices = FrontendNotices {
        frontend: Arc::clone(&host.frontend),
    };
    let ctx = PrefetchCtx {
        steps: &*steps,
        notices: &notices,
        shutdown: &host.shutdown,
        app_folder: &host.app_folder,
    };
    let runtime =
        crate::session::runtime::runtime().map_err(|_| format!("{DRM_PREFETCH_OP}:no-runtime"))?;
    Ok(runtime.block_on(run_prefetch(&ctx, wanted)).to_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clone::build::CloneOutcome;
    use crate::clone::detect::{CrossoverAllowed, DetectRefusal};
    use crate::clone::verify::{ready_for, RunnerReady, RunnerSource};
    use crate::drm::component::{ComponentFiles, ComponentReady, ComponentSource};
    use crate::drm::mode::DrmStep;
    use crate::drm::mode::{drm_step_error, DrmStepError};
    use crate::drm::stage::{StageAnswer, StageInput};
    use crate::drm::steps::{DrmBottleSettings, OnStart, StepFuture};
    use crate::drm::valve_client::{ValveClientReady, ValveDlls, ValveSource};
    use std::sync::Mutex;
    use tokio_util::sync::CancellationToken;

    const APP_FOLDER: &str = "/h/GameLib";

    /// What the scripted steps answer at one stage.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fail {
        None,
        Crossover,
        Component,
        Runner,
        Valve,
    }

    /// Sub-steps that answer a fixed success or a failure at one stage and record each call; every step a prefetch must not
    /// reach panics.
    struct Fake {
        fail: Fail,
        calls: Mutex<Vec<&'static str>>,
        fetch_start: bool,
    }

    impl Fake {
        fn new(fail: Fail) -> Fake {
            Fake {
                fail,
                calls: Mutex::new(Vec::new()),
                fetch_start: false,
            }
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }

        fn note(&self, name: &'static str) {
            self.calls.lock().unwrap().push(name);
        }
    }

    fn crossover() -> CrossoverAllowed {
        let root = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver".to_string();
        CrossoverAllowed {
            app_path: "/Applications/CrossOver.app".to_string(),
            bin_dir: format!("{root}/bin"),
            cx_root: root,
            crossover_build: "26.3.0.39832".to_string(),
            ntdll: None,
            supported_builds: Vec::new(),
        }
    }

    fn component() -> ComponentReady {
        let dir = PathBuf::from(format!(
            "{APP_FOLDER}/steam-bridge/drm/component/steamclient-layer-cx26.3.0.39832"
        ));
        let child = |name: &str| dir.join(name);
        ComponentReady {
            id: "steamclient-layer-cx26.3.0.39832".to_string(),
            files: ComponentFiles {
                lsteamclient_dll: child("lsteamclient.dll"),
                lsteamclient_so: child("lsteamclient.so"),
                detour_payload: child("detour-cx26.3.0.39832.bin"),
                helper_exe: child("steam.exe"),
                licence: child("LICENSE.lsteamclient"),
                notice: child("NOTICE"),
            },
            dir: dir.clone(),
            crossover_build: "26.3.0.39832".to_string(),
            source: ComponentSource::Cache,
        }
    }

    fn runner() -> RunnerReady {
        ready_for(
            &format!("{APP_FOLDER}/steam-bridge/drm/runners/crossover-26.3.0.39832"),
            "26.3.0.39832",
            RunnerSource::Cache,
        )
    }

    fn valve() -> ValveClientReady {
        let dir = PathBuf::from(format!(
            "{APP_FOLDER}/steam-bridge/drm/valve-client/1792618285"
        ));
        ValveClientReady {
            dlls: ValveDlls {
                steamclient64: dir.join("steamclient64.dll"),
                tier0: dir.join("tier0_s64.dll"),
                vstdlib: dir.join("vstdlib_s64.dll"),
            },
            client_dir: dir,
            manifest_version: "1792618285".to_string(),
            source: ValveSource::Cache,
        }
    }

    impl DrmSteps for Fake {
        fn mac_steam_running(&self) -> StepFuture<'_, Result<bool, &'static str>> {
            panic!("a prefetch never probes Mac Steam");
        }

        fn detect_crossover<'a>(
            &'a self,
            _app_folder: &'a Path,
        ) -> StepFuture<'a, Result<CrossoverAllowed, DetectRefusal>> {
            Box::pin(async move {
                self.note("detect_crossover");
                if self.fail == Fail::Crossover {
                    return Err(DetectRefusal {
                        step: "unsupported-crossover",
                        cause: "CrossOver 99 is not on the allowlist".to_string(),
                    });
                }
                Ok(crossover())
            })
        }

        fn ensure_component<'a>(
            &'a self,
            _app_folder: &'a Path,
            _crossover_build: &'a str,
            on_fetch_start: OnStart<'a>,
        ) -> StepFuture<'a, Result<ComponentReady, DrmStepError>> {
            Box::pin(async move {
                self.note("ensure_component");
                if self.fetch_start {
                    on_fetch_start();
                }
                if self.fail == Fail::Component {
                    return Err(drm_step_error(DrmStep::ComponentMissing, "no component"));
                }
                Ok(component())
            })
        }

        fn ensure_runner<'a>(
            &'a self,
            _app_folder: &'a Path,
            _crossover: &'a CrossoverAllowed,
            _component_dir: &'a Path,
            on_clone_start: OnStart<'a>,
            _token: &'a CancellationToken,
        ) -> StepFuture<'a, CloneOutcome> {
            Box::pin(async move {
                self.note("ensure_runner");
                if self.fetch_start {
                    on_clone_start();
                }
                if self.fail == Fail::Runner {
                    return CloneOutcome::Failed {
                        step: "runner-clone",
                        cause: "the clone failed".to_string(),
                    };
                }
                CloneOutcome::Ready(runner())
            })
        }

        fn ensure_valve_client<'a>(
            &'a self,
            _app_folder: &'a Path,
            on_fetch_start: OnStart<'a>,
        ) -> StepFuture<'a, Result<ValveClientReady, DrmStepError>> {
            Box::pin(async move {
                self.note("ensure_valve_client");
                if self.fetch_start {
                    on_fetch_start();
                }
                if self.fail == Fail::Valve {
                    return Err(drm_step_error(DrmStep::ValveFetch, "the fetch failed"));
                }
                Ok(valve())
            })
        }

        fn build_bottle_settings(
            &self,
            _app_id: &str,
            _runner: &RunnerReady,
        ) -> Result<DrmBottleSettings, &'static str> {
            panic!("a prefetch builds no bottle settings");
        }

        fn bottle_dir(&self, _bottle_name: &str) -> PathBuf {
            panic!("a prefetch touches no bottle");
        }

        fn default_steam_path(&self) -> Option<String> {
            panic!("a prefetch reads no Steam path");
        }

        fn stage_bottle<'a>(
            &'a self,
            _input: &'a StageInput,
            _cancel: &'a CancellationToken,
        ) -> StepFuture<'a, StageAnswer> {
            panic!("a prefetch stages no bottle");
        }

        fn end_bottle_session<'a>(
            &'a self,
            _app_id: &'a str,
            _bottle_name: &'a str,
            _runner_bin_dir: &'a str,
            _timeout_ms: u64,
        ) -> StepFuture<'a, bool> {
            panic!("a prefetch ends no session");
        }

        fn end_stock_bottle_session<'a>(
            &'a self,
            _app_id: &'a str,
            _bottle_name: &'a str,
            _timeout_ms: u64,
        ) -> StepFuture<'a, bool> {
            panic!("a prefetch ends no session");
        }
    }

    /// A [`NoticePorts`] that keeps the status frames it is handed.
    #[derive(Default)]
    struct Frames(Mutex<Vec<Value>>);

    impl NoticePorts for Frames {
        fn copy(&self, _key: &str, default: &str, _params: &Map<String, Value>) -> String {
            default.to_string()
        }
        fn info(&self, _line: &str) {}
        fn warn(&self, _line: &str) {}
        fn notify(&self, _title: &str, _body: &str) {}
        fn raise_main_window(&self) {}
        fn new_ack_id(&self) -> String {
            String::new()
        }
        fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
        fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
            false
        }
        fn claim_drm_notice(&self, _key: &str) -> bool {
            false
        }
        fn send_frame(&self, _channel: &str, _payload: Value) {}
        fn send_status(&self, payload: Value) {
            self.0.lock().unwrap().push(payload);
        }
        fn library_title(&self, _app_id: &str) -> String {
            String::new()
        }
        fn next_notice_seq(&self) -> Result<Value, String> {
            Err("none".to_string())
        }
        fn notice_seq_last(&self) -> f64 {
            0.0
        }
        fn set_notice_seq_last(&self, _last: f64) {}
    }

    fn args(app_id: &str, wrapper: Option<&str>, markers: &[&str]) -> PrefetchArgs {
        PrefetchArgs {
            app_id: app_id.to_string(),
            drm_wrapper: wrapper.map(str::to_string),
            ceg_markers: markers.iter().map(|m| m.to_string()).collect(),
        }
    }

    fn run(fake: &Fake, wanted: PrefetchArgs) -> (PrefetchReply, Vec<Value>, Shutdown) {
        let frames = Frames::default();
        let shutdown = Shutdown::new();
        let folder = PathBuf::from(APP_FOLDER);
        let ctx = PrefetchCtx {
            steps: fake,
            notices: &frames,
            shutdown: &shutdown,
            app_folder: &folder,
        };
        let reply = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run_prefetch(&ctx, wanted));
        let sent = frames.0.lock().unwrap().clone();
        (reply, sent, shutdown)
    }

    #[test]
    fn a_title_without_a_steamstub_wrapper_is_not_applicable_and_calls_no_step() {
        for (wrapper, markers) in [
            (Some("none"), vec![]),
            (None, vec![]),
            (Some("steamstub"), vec!["CEG"]),
        ] {
            let fake = Fake::new(Fail::None);
            let (reply, frames, _) = run(&fake, args("219990", wrapper, &markers));
            assert_eq!(reply, PrefetchReply::of(PrefetchStatus::NotApplicable));
            assert_eq!(reply.to_json(), json!({ "status": "not-applicable" }));
            assert!(fake.calls().is_empty());
            assert!(frames.is_empty());
        }
    }

    #[test]
    fn an_invalid_app_id_answers_component_missing_and_calls_no_step() {
        for bad in ["", "12a", "12345678901", "../1"] {
            let fake = Fake::new(Fail::None);
            let (reply, _, _) = run(&fake, args(bad, Some("steamstub"), &[]));
            assert_eq!(reply.status, PrefetchStatus::Error);
            assert_eq!(reply.step.as_deref(), Some("component-missing"));
            assert!(
                reply
                    .cause
                    .as_deref()
                    .unwrap_or_default()
                    .contains("invalid prefetch input"),
                "{reply:?}"
            );
            assert!(fake.calls().is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn a_success_answers_ok_and_runs_the_four_downloads_in_order() {
        let fake = Fake::new(Fail::None);
        let (reply, _, shutdown) = run(&fake, args("219990", Some("steamstub"), &[]));
        assert_eq!(reply.to_json(), json!({ "status": "ok" }));
        assert_eq!(
            fake.calls(),
            vec![
                "detect_crossover",
                "ensure_component",
                "ensure_runner",
                "ensure_valve_client"
            ]
        );
        assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    }

    #[test]
    fn each_failed_stage_answers_an_error_with_its_step_and_stops_there() {
        let cases = [
            (Fail::Crossover, "unsupported-crossover", 1),
            (Fail::Component, "component-missing", 2),
            (Fail::Runner, "runner-clone", 3),
            (Fail::Valve, "valve-fetch", 4),
        ];
        for (fail, step, calls) in cases {
            let fake = Fake::new(fail);
            let (reply, _, _) = run(&fake, args("219990", Some("steamstub"), &[]));
            assert_eq!(reply.status, PrefetchStatus::Error, "{step}");
            assert_eq!(reply.step.as_deref(), Some(step));
            assert!(DrmStep::from_wire(step).is_some());
            assert!(reply.cause.is_some());
            assert_eq!(fake.calls().len(), calls, "{step}");
        }
    }

    #[test]
    fn progress_carries_only_the_two_contexts_each_once() {
        let mut fake = Fake::new(Fail::None);
        fake.fetch_start = true;
        let (reply, frames, _) = run(&fake, args("219990", Some("steamstub"), &[]));
        assert_eq!(reply.status, PrefetchStatus::Ok);
        let contexts: Vec<&str> = frames
            .iter()
            .map(|f| f["context"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(contexts, vec!["Compatibility runner", "Steam client files"]);
        for frame in &frames {
            assert_eq!(frame["appName"], "219990");
            assert_eq!(frame["runner"], "steam");
            assert_eq!(frame["status"], "drm-setup");
        }
    }

    #[test]
    fn a_quit_before_the_run_answers_aborted_without_a_step() {
        let fake = Fake::new(Fail::None);
        let frames = Frames::default();
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
        let folder = PathBuf::from(APP_FOLDER);
        let ctx = PrefetchCtx {
            steps: &fake,
            notices: &frames,
            shutdown: &shutdown,
            app_folder: &folder,
        };
        let reply = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run_prefetch(&ctx, args("219990", Some("steamstub"), &[])));
        assert_eq!(
            reply.to_json(),
            json!({ "status": "error", "cause": ABORTED_CAUSE })
        );
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn the_two_log_lines_are_the_typescripts_words() {
        assert_eq!(
            ready_line(
                "219990",
                "26.3.0.39832",
                "1792618285",
                "cache",
                "cache",
                "download"
            ),
            "drm prefetch: appId 219990 ready crossover=26.3.0.39832 client=1792618285 component=cache runner=cache valve=download"
        );
        assert_eq!(
            stopped_line("219990", "valve-client", "valve-fetch", "the fetch failed"),
            "drm prefetch: appId 219990 stopped at valve-client (valve-fetch): the fetch failed; Play will retry"
        );
    }

    #[test]
    fn the_payload_decodes_strictly() {
        let good = json!({ "appId": "219990", "drmWrapper": "steamstub", "cegMarkers": [] });
        assert!(decode::<PrefetchArgs>(DRM_PREFETCH_OP, &[good]).is_ok());
        let bad: [Vec<Value>; 8] = [
            vec![],
            vec![json!({})],
            vec![json!([])],
            vec![json!({ "appId": 7, "cegMarkers": [] })],
            vec![json!({ "appId": "1", "cegMarkers": [], "appFolder": "/x" })],
            vec![json!({ "appId": "1" })],
            vec![json!({ "appId": "1", "cegMarkers": [1] })],
            vec![json!({ "appId": "1", "cegMarkers": [] }), json!({})],
        ];
        for payload in bad {
            assert_eq!(
                decode::<PrefetchArgs>(DRM_PREFETCH_OP, &payload).map(|_| ()),
                Err("steambridge_drm_prefetch:bad-args".to_string()),
                "{payload:?}"
            );
        }
    }

    #[test]
    fn the_bounds_refuse_an_unknown_wrapper_and_an_oversized_payload() {
        assert!(args("1", Some("steamstub"), &[]).within_bounds());
        assert!(args("1", Some("none"), &[]).within_bounds());
        assert!(args("1", None, &[]).within_bounds());
        assert!(!args("1", Some("other"), &[]).within_bounds());
        assert!(!args(&"9".repeat(65), Some("steamstub"), &[]).within_bounds());
        let many = vec!["m"; CEG_MARKERS_MAX + 1];
        assert!(!args("1", Some("steamstub"), &many).within_bounds());
        let long = "x".repeat(CEG_MARKER_MAX + 1);
        assert!(!args("1", Some("steamstub"), &[long.as_str()]).within_bounds());
    }

    #[test]
    fn the_op_answers_not_ready_before_the_shell_installed_the_host_and_refuses_a_bad_payload_first(
    ) {
        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert_eq!(
            prefetch_op(&[json!({ "appId": "1", "drmWrapper": "steamstub", "cegMarkers": [] })]),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            prefetch_op(&[json!({ "appId": "1", "drmWrapper": "other", "cegMarkers": [] })]),
            Err("steambridge_drm_prefetch:bad-args".to_string())
        );
        assert_eq!(
            prefetch_op(&[]),
            Err("steambridge_drm_prefetch:bad-args".to_string())
        );
    }

    struct Quiet;

    impl Frontend for Quiet {
        fn emit(&self, _channel: &str, _payload: Value) {}
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    #[test]
    fn a_host_whose_steps_do_not_exist_yet_answers_not_ready_and_a_ready_one_answers_through_the_op(
    ) {
        let none = PrefetchHost {
            steps: Box::new(|| None),
            frontend: Arc::new(Quiet),
            app_folder: PathBuf::from(APP_FOLDER),
            shutdown: Shutdown::new(),
        };
        assert_eq!(
            prefetch_op_with(&none, args("219990", Some("none"), &[])),
            Err(NOT_READY.to_string())
        );
        let steps: Arc<dyn DrmSteps> = Arc::new(Fake::new(Fail::None));
        let ready = PrefetchHost {
            steps: Box::new(move || Some(Arc::clone(&steps))),
            frontend: Arc::new(Quiet),
            app_folder: PathBuf::from(APP_FOLDER),
            shutdown: Shutdown::new(),
        };
        assert_eq!(
            prefetch_op_with(&ready, args("219990", Some("none"), &[])),
            Ok(json!({ "status": "not-applicable" }))
        );
        assert_eq!(
            prefetch_op_with(&ready, args("219990", Some("steamstub"), &[])),
            Ok(json!({ "status": "ok" }))
        );
    }
}
