//! The seams every 90.1 Rust plan fills against, and the [`InstallCtx`] that bundles them (90.1-02).
//!
//! Every method is synchronous: an op runs on a plain thread or a `spawn_blocking` worker, never inside
//! an async task (the crate's sync-entry rule, `lib.rs`). One method per recorded rustInvoke channel, so
//! a scripted port (`tests/common`) maps a call to a recorded `rust` entry 1:1.
//!
//! What implements them: `prod.rs` holds the Tauri-free production impls ([`InstallCm`], [`LibOwner`],
//! [`PollOps`], [`SafetyOps`], [`JobRunner`], [`Sleeper`]); the shell (90.1-19) implements
//! [`Frontend`], [`Opener`], [`HelperRun`] and [`PromptAcks`] and fills [`InstallPaths`]. The tests use
//! `Scripted`, which implements all of them from a golden.
//!
//! Secret hygiene (T-28-04): no trait here derives `Debug`, and no method's argument or reply (a depot
//! key, an access token, a manifest request code, a CDN URL) is ever formatted into a log line or an
//! error.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use serde_json::Value;

/// The `Err` a read with a timeout answers when the timeout passes: the TS `withTimeout` rejection.
pub const TIMEOUT: &str = "timeout";

/// The answer to a signed-in session acquire (`steamsvc_session_acquire`).
#[derive(Clone, PartialEq, Eq)]
pub enum Acquired {
    /// A lease is held until [`InstallCm::release`]. `steam_id` is the account's SteamID64.
    /// `licenses` is the licence list the acquire reply carries (`None` when it could not be read:
    /// unknown, never "owns nothing", C1/WR-05). The plan's ownership read takes it from here: since
    /// Phase 90 there is no separate `steamcm_licenses` call on the install path (90.1-12).
    Granted {
        lease_id: u32,
        steam_id: String,
        licenses: Option<Value>,
    },
    /// No lease: the TS `AuthSessionRefusal` word (`not-signed-in`, `client-not-ready`, ...).
    Refused { refusal: String },
}

/// The CM client and the Steam services, as the install path uses them. Reads answer the facade's
/// `Value` (a CM failure is a typed `{ok:false, kind}`, never an `Err`); an `Err` is an infrastructure
/// refusal (`steamcm:join`, `steamsvc:not-ready`) or [`TIMEOUT`].
pub trait InstallCm: Send + Sync + 'static {
    /// `steamsvc_session_acquire`: a signed-in lease through the session policy. `app_name` is the
    /// TS `AcquireAuthenticatedOpts.appName` the install callers pass; it is on the wire (and so in a
    /// recording) but the policy does not use it.
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired;
    /// `steamsvc_session_acquire_open`: a lease on the session already open, or `None`.
    fn acquire_open(&self, reason: &str) -> Option<u32>;
    /// [`InstallCm::acquire_open`] with the licence list the open lease's grant carries (the TS
    /// `acquireOpenAuthenticated` lease client's licences, which the opt-in DLC read's ownership
    /// needs, 90.1-17). The same one `steamsvc_session_acquire_open` call. The default carries no
    /// list (unknown, never "owns nothing"); the production port overrides it.
    fn acquire_open_licensed(&self, reason: &str) -> Option<(u32, Option<Value>)> {
        self.acquire_open(reason).map(|lease_id| (lease_id, None))
    }
    /// `steamcm_session_release`, through the session policy.
    fn release(&self, lease_id: u32);
    /// `steamcm_licenses`.
    fn licenses(&self, lease_id: u32) -> Result<Value, String>;
    /// `steamcm_product_info` (signed-in PICS). The reply's access tokens are secrets.
    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String>;
    /// `steamcm_depot_key`. The key in the reply is a secret.
    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String>;
    /// `steamcm_manifest_request_code`. The code in the reply is a secret.
    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String>;
    /// `steamcm_content_servers`.
    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String>;
    /// `steamcm_anon_product_info` (anonymous PICS).
    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String>;
    /// `steamsvc_ensure_client_ready`: the `{status, ready, error?}` wire object.
    fn ensure_client_ready(&self, app_id: &str) -> Value;
    /// The signed-in account's SteamID64 from the config document. A config read, not a channel.
    fn persisted_steam_id64(&self) -> Option<String>;
}

/// The 89 owner (`steamlib_*`).
pub trait LibOwner: Send + Sync + 'static {
    /// Run `op` (a `steamlib_*` channel) with its one argument object; `Value::Null` sends no argument
    /// (the wire `[]`). The same rule holds for [`PollOps::op`] and [`SafetyOps::op`].
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
    /// The library entry for `app_id`, or `None`. Seeded from `seed.library` in tests.
    fn entry(&self, app_id: &str) -> Option<Value>;
    /// Every library entry's app id, in the owner's order: the TS mirror's iteration, which a full
    /// update-detection pass walks (90.1-14). Like [`LibOwner::entry`] a read, not a recorded
    /// channel. The default answers none, so a port that does not override it reads as an empty
    /// library; the production owner does.
    fn app_ids(&self) -> Vec<String> {
        Vec::new()
    }
    /// The update state the owner holds for `app_id` (its `SteamUpdateState` wire object), or `None`:
    /// the TS `getLastKnownSteamUpdateState` mirror read (90.1-17). A read, not a recorded channel;
    /// the default answers none, the production owner reads its snapshot.
    fn update_state(&self, app_id: &str) -> Option<Value> {
        let _ = app_id;
        None
    }
}

/// The poll crate (`steampoll_*`).
pub trait PollOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// The destructive-path guards (`safety_*`).
pub trait SafetyOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// The depot crate (`depot_*`). `run` blocks for the length of the job.
pub trait JobRunner: Send + Sync + 'static {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String>;
    /// Cancel one job. False if it is not running.
    fn cancel(&self, job_id: &str) -> bool;
}

/// What the renderer and the rest of the app see: the sidecar frame and the `appRuntime.events` bus.
pub trait Frontend: Send + Sync + 'static {
    /// A frontend message on `channel` (the TS `sendFrontendMessage(channel, ...args)`). `payload` is
    /// the rest arguments as a JSON array; a non-array value is one argument.
    fn emit(&self, channel: &str, payload: Value);
    /// An app-runtime event (the TS `appRuntime.events.emit`).
    fn bus(&self, event: &str, payload: Value);
    /// Whether the renderer shows the Steam game as playing. `false` for a frontend that does not know.
    fn is_playing(&self, _app_id: &str) -> bool {
        false
    }
}

/// Opens a URL with the OS handler (`steam://...`).
pub trait Opener: Send + Sync + 'static {
    fn open(&self, url: &str) -> Result<(), String>;
}

/// What a helper run answered. `code` is `None` when the helper was killed or timed out.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct HelperOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

/// Why a helper run has no exit code (see [`HelperRun::run_explained`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelperFailure {
    /// The argv is not one the port admits (T-90.1-54); nothing was spawned.
    Refused,
    /// The program could not be started.
    SpawnFailed,
    /// The blocking call that runs the child failed before it answered.
    BlockingCallFailed,
    /// The run passed its timeout.
    TimedOut,
    /// The run's cancel token, or the app's shutdown, ended it.
    Cancelled,
    /// A signal ended the child.
    Killed,
    /// A stream passed its stdout bound; `kept_bytes` is how much of stdout was kept.
    Truncated { kept_bytes: usize },
    /// A port that does not say why: the run has no code and nothing more is known.
    Unexplained,
}

impl HelperFailure {
    /// A fixed phrase for the cause, never the argv or the output (T-90.2-75: the process table carries
    /// other programs' arguments).
    pub fn describe(&self) -> String {
        match self {
            HelperFailure::Refused => "is not an admitted probe".to_string(),
            HelperFailure::SpawnFailed => "could not start".to_string(),
            HelperFailure::BlockingCallFailed => {
                "could not run: the blocking call failed".to_string()
            }
            HelperFailure::TimedOut => "timed out".to_string(),
            HelperFailure::Cancelled => "was cancelled".to_string(),
            HelperFailure::Killed => "was killed".to_string(),
            HelperFailure::Truncated { kept_bytes } => {
                format!("output passed the {kept_bytes}-byte cap")
            }
            HelperFailure::Unexplained => "ended with no exit code".to_string(),
        }
    }
}

/// A helper run's answer with the reason it has no code, when it has none.
#[derive(Clone, PartialEq, Eq)]
pub struct ExplainedOutput {
    pub output: HelperOutput,
    /// `None` when the run ended with an exit code; otherwise why it did not.
    pub failure: Option<HelperFailure>,
}

/// Runs a helper to completion within `timeout` (the shell spawns it through `gamelib-proc`).
///
/// The contract the callers read (90.1-13): `code` is `None` for a spawn failure, a timeout, a kill
/// or a stdout over the cap, and a spawn failure answers empty output. The cap is per probe kind
/// (64 KiB for the helper and the fixed probes; the uninstall's process-table read has a far larger
/// one, 90.2-32). The callers parse the last non-empty stdout line only from a run that exited:
/// `call_helper` treats a `None` code as `helper-failed` whatever the run printed, as the
/// gamelib-steampoll twin does (90.3-07). [`HelperRun::run_explained`] says why a run has no code.
pub trait HelperRun: Send + Sync + 'static {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput;

    /// [`HelperRun::run`] that also says why the run has no exit code. The default calls `run` and
    /// answers [`HelperFailure::Unexplained`] for a `None` code, so a port that cannot tell keeps the
    /// 90.1 contract; the shell's port overrides it.
    fn run_explained(&self, argv: Vec<String>, timeout: Duration) -> ExplainedOutput {
        let output = self.run(argv, timeout);
        let failure = output.code.is_none().then_some(HelperFailure::Unexplained);
        ExplainedOutput { output, failure }
    }

    /// The bundled `steam-bridge-helper`, or `None` when this build has none. Only the shell knows it
    /// (no channel carries a helper path, T-90.1-54). The default answers `None`, so a port that does
    /// not override it reads as "helper missing".
    fn helper_path(&self) -> Option<PathBuf> {
        None
    }

    /// [`HelperRun::run`] that also ends the child when `cancel` fires (the TS `AbortSignal` on a
    /// `--wait` request). The default ignores `cancel`; the shell's port overrides it.
    fn run_cancellable(
        &self,
        argv: Vec<String>,
        timeout: Duration,
        cancel: &crate::plan::CancelToken,
    ) -> HelperOutput {
        let _ = cancel;
        self.run(argv, timeout)
    }
}

/// The `steam_update_prompt_ack` store document: the build each app's update prompt was acknowledged at.
pub trait PromptAcks: Send + Sync + 'static {
    fn get(&self, app_id: &str) -> Option<String>;
    fn set(&self, app_id: &str, target_build: &str) -> Result<(), String>;
}

/// Waits. Production sleeps; a scripted port records and returns at once.
pub trait Sleeper: Send + Sync + 'static {
    fn sleep(&self, duration: Duration);
}

/// The paths an op needs. Plain data the shell fills (90.1-19); a test fills it from its fake HOME.
#[derive(Clone, PartialEq, Eq)]
pub struct InstallPaths {
    pub home: PathBuf,
    pub user_data: PathBuf,
    pub manifest_cache_dir: PathBuf,
    pub locales_dir: PathBuf,
}

/// Everything one op runs against. The shell builds one with the production impls and
/// `gamelib_core::shutdown::global().clone()`; a test builds one per case with its own `Shutdown`, so a
/// test cancelling never cancels the process-wide token (the 90-13 precedent).
#[derive(Clone)]
pub struct InstallCtx {
    pub cm: Arc<dyn InstallCm>,
    pub owner: Arc<dyn LibOwner>,
    pub poll: Arc<dyn PollOps>,
    pub safety: Arc<dyn SafetyOps>,
    pub jobs: Arc<dyn JobRunner>,
    pub frontend: Arc<dyn Frontend>,
    pub opener: Arc<dyn Opener>,
    pub helper: Arc<dyn HelperRun>,
    pub acks: Arc<dyn PromptAcks>,
    pub sleeper: Arc<dyn Sleeper>,
    pub clock: Arc<dyn Clock>,
    pub paths: InstallPaths,
    pub catalog: Arc<Catalog>,
    /// `darwin`, `linux` or `win32`: the TS `process.platform` the op branches on.
    pub platform: &'static str,
    pub shutdown: Shutdown,
}
