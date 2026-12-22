//! The seams the orchestrator runs over (98.3-02). The launch head's [`EnginePorts`](crate::head::ports::EnginePorts)
//! and [`SettingsSource`](crate::head::ports::SettingsSource) are reused for the engine facts; these are the rest.
//!
//! One rule for every port that answers a future: the call starts the work, the future only carries the answer. The
//! run's drop guard calls [`InstallOps::finish`] and [`Leases::release`] from a `Drop`, where nothing can be awaited.
//! A production fill runs a sync crate op on a plain thread, never on a tokio worker.
//!
//! Every error is a fixed word (T-28-04, T-98.3-05): no port answers an argument, a path or a record.

use gamelib_core::process::BoxFuture;
use gamelib_engine::engines::NonCrossoverEngine;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::bottle::provision::{ProvisionAnswer, ProvisionRequest};
use crate::install::{FinishArgs, InstallArgs};
use crate::maintenance::update::UpdateArgs;
use crate::maintenance::verify::VerifyArgs;

/// What a lease acquire answered.
pub enum LeaseAnswer {
    /// The lease is held until [`Leases::release`].
    Granted(u32),
    /// The session refused, with its fixed word (`shutting-down`, `not-signed-in`, ...).
    Refused(String),
}

/// The signed-in Steam session a depot run holds (`InstallCm`'s acquire and release).
pub trait Leases: Send + Sync + 'static {
    fn acquire(&self, reason: &str, app_name: &str) -> BoxFuture<LeaseAnswer>;
    fn release(&self, lease_id: u32) -> BoxFuture<()>;
}

/// The bridge install ops.
pub trait InstallOps: Send + Sync + 'static {
    /// `steambridge_install`. `cancel` is the run's token: the orchestrator cancels the op through [`FanOut`], and
    /// a fill may re-issue that cancel once its op has registered.
    fn install(
        &self,
        args: InstallArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>>;
    /// `steambridge_install_finish`: `{ sent }`.
    fn finish(&self, args: FinishArgs) -> BoxFuture<Result<Value, String>>;
    /// `steambridge_drm_prefetch`: `{ status, ... }`.
    fn drm_prefetch(
        &self,
        app_id: &str,
        drm_wrapper: &str,
        ceg_markers: &[String],
    ) -> BoxFuture<Result<Value, String>>;
}

/// `steambridge_session_phase`: whether a launch of a bridge game is live or starting.
pub trait SessionPhases: Send + Sync + 'static {
    /// The op's own wire value, `{ phase, launching }`. A rejection, like any shape that is not exactly
    /// `{ phase: null, launching: false }`, counts as running.
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>>;
}

/// The bridge maintenance ops. A cancel reaches them through [`FanOut`]; `cancel` is the run's token, so a fill
/// may re-issue that cancel once its op has registered. An update's finish and either op's DRM prefetch are
/// [`InstallOps`]'.
pub trait MaintenanceOps: Send + Sync + 'static {
    /// `steambridge_verify` (`maintenance::verify::verify_op_with`): `{ outcome, .. }`.
    fn verify(
        &self,
        args: VerifyArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>>;
    /// `steambridge_update` (`maintenance::update::update_op_with`): `{ result, drmPrefetch }`.
    fn update(
        &self,
        args: UpdateArgs,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Value, String>>;
}

/// `steambridge_bridge_bottle_settings`: the composed bridge bottle settings of a title (the answer's `settings`).
pub trait BottleSettings: Send + Sync + 'static {
    fn read(&self, app_id: &str) -> BoxFuture<Result<Value, String>>;
}

/// How a pinned built-in engine's download ended.
pub enum EngineDownload {
    /// The engine is installed and verified.
    Ready(NonCrossoverEngine),
    /// A cancel or a quit ended it; the engine closed the status itself.
    Aborted,
    /// The download failed. `close_status` is `true` when the engine never sent its closing `done` (the request never
    /// reached it, or its reply could not be read), so the run sends it.
    Failed { reason: String, close_status: bool },
}

/// The engine a new bottle is created with: the creation decision, the current pin and the pinned download.
pub trait EngineCreation: Send + Sync + 'static {
    /// `engine_decide_creation`: `{ decision, createCapMs }`, the op's own wire value.
    fn decide_creation(&self, app_id: &str) -> BoxFuture<Result<Value, String>>;
    /// The current pin's id: what a failed CrossOver creation is retried with.
    fn current_pin_id(&self) -> String;
    /// `engine_fallback_ensure`, under a cancel id the run can fan a cancel out to.
    fn ensure(&self, pin_id: &str, app_id: &str, cancel_id: &str) -> BoxFuture<EngineDownload>;
}

/// The per-game bridge bottles (`bottle::provision`). A provision in flight is cancelled through
/// [`FanOut::cancel_provision`].
pub trait Bottles: Send + Sync + 'static {
    /// Whether the bottle is there with its `cxbottle.conf` (`isBridgeBottleReady`).
    fn is_ready(&self, bottle: &str) -> bool;
    /// `bottle::provision::provision`. `Err` when it did not answer.
    fn provision(&self, request: ProvisionRequest) -> BoxFuture<Result<ProvisionAnswer, String>>;
    /// `bottle::provision::discard`: removes a bottle a provision of this process made; `true` when it did.
    fn discard(&self, bottle: &str) -> BoxFuture<Result<bool, String>>;
}

/// What the destructive-path guard needs to decide a dead-end bottle removal (OD-C). The orchestrator adds the
/// title's own `steam:<appId>` key.
pub struct RemovalRead {
    /// Every known install, `None` when the census could not be read (never an empty list, which the guard would
    /// believe).
    pub known_installs: Option<Value>,
    pub protected_roots: Vec<String>,
    pub protected_names: Vec<String>,
}

/// The removal facts. `Err` when they could not be read at all.
pub trait RemovalSource: Send + Sync + 'static {
    fn removal_facts(&self, app_id: &str) -> BoxFuture<Result<RemovalRead, String>>;
}

/// What the frontend hears. Fire and forget: a fill must not block.
pub trait RunEvents: Send + Sync + 'static {
    /// A `gameStatusUpdate` for the Steam title.
    fn status(&self, app_id: &str, status: &str, context: Option<&str>);
    /// The terminal `done`.
    fn done(&self, app_id: &str) {
        self.status(app_id, "done", None);
    }
    /// The `steamBridgeSetupRequired` push, with its payload as it goes to the frontend.
    fn setup_required(&self, payload: Value);
}

/// Where a cancel of a run reaches (`cancel::cancel_app`). Every call is fire and forget, and a call for work
/// that is not running does nothing or is remembered by the callee.
pub trait FanOut: Send + Sync + 'static {
    /// The depot run (`steaminstall_cancel`).
    fn cancel_depot_run(&self, app_id: &str);
    /// The tracked ops on the title.
    fn cancel_tracked_ops(&self, app_id: &str);
    /// A bottle provision, by its cancel id.
    fn cancel_provision(&self, cancel_id: &str);
    /// A pinned-engine download, by its cancel id.
    fn cancel_engine_download(&self, cancel_id: &str);
}

/// The two records a run leaves about a title.
pub trait RunVerdicts: Send + Sync + 'static {
    /// `steamlib_bridge_failed` with `op: mark`: this title is not offered the bridge again this session.
    fn mark_bridge_failed(&self, app_id: &str) -> BoxFuture<()>;
    /// `forcedWindowsViaBottle: true` on an existing metadata entry. Never creates one.
    fn mark_forced_windows(&self, app_id: &str) -> BoxFuture<()>;
}
