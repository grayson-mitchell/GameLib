//! The seams the bridge crate fills against, and the [`BridgeCtx`] that bundles them (95-01).
//!
//! The crate reads the stored `.bridge` record and, from later 95 plans, writes it. Both go through
//! [`BridgeStore`], whose production impl (`prod.rs`) touches only the `.bridge` sub-record of the
//! `steam_metadata` entry, never the whole entry (Pitfall 5). The user home and the built shims are
//! plain facts the shell fills ([`BridgePaths`]); nothing here reads the environment.
//!
//! 95-07 adds the two ports the walk, launch-exe and place ports reach through: [`PeScans`] (the five PE
//! scans the bridge uses, answered in process by `gamelib-scan`, D-17) and the install crate's
//! `InstallCm` (anonymous and open-session PICS reads, never a new logon).
//!
//! Secret hygiene (T-28-04): no trait here derives `Debug`, and no argument or reply is ever formatted
//! into a log line or an error.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::InstallCm;
use serde_json::Value;

/// The persisted `.bridge` record of one title (the scan verdict), read and written through the
/// gamelib-steamlib owner in production.
pub trait BridgeStore: Send + Sync + 'static {
    /// The `.bridge` member of the app's `steam_metadata` entry (the scan verdict record).
    fn bridge_record(&self, app_id: &str) -> Option<Value>;
    /// Replaces the `.bridge` member of an existing `steam_metadata` entry, or drops it on `None`.
    /// `Ok(false)` when the app has no entry (nothing is written).
    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String>;
}

/// The PE scans the bridge uses, each answering the same JSON the `scan_*` channel of `gamelib-scan`
/// answers. An `Err` is the scan's own refusal word (`scan_steam_drm:bad-args`, `<op>:panic`), never a path.
pub trait PeScans: Send + Sync + 'static {
    /// `scan_steam_api_imports`: the Steam API dll a game's closure imports, and the symbols it needs.
    fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String>;
    /// `scan_pe_imported_dlls`: the dll names a PE imports.
    fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String>;
    /// `scan_contained_real`: `path` resolved through links, and whether it stays inside `root`.
    fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String>;
    /// `scan_steam_drm`: the CEG markers and bind section of a PE.
    fn steam_drm(&self, exe: &Path) -> Result<Value, String>;
    /// `scan_steamstub_section`: the SteamStub wrapper of a PE.
    fn steamstub_section(&self, exe: &Path) -> Result<Value, String>;
}

/// The host paths the bridge ops read. Filled by the shell at boot with no I/O.
#[derive(Clone, Debug)]
pub struct BridgePaths {
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// The built 32-bit bridge shim (`<public>/bin/<arch>/darwin/steam_api.dll`). Unlike
    /// `LaunchPaths`, which carries the 64-bit one only.
    pub built_shim86: PathBuf,
    /// The built 64-bit bridge shim (`<public>/bin/<arch>/darwin/steam_api64.dll`).
    pub built_shim64: PathBuf,
}

/// Everything a bridge op runs against.
#[derive(Clone)]
pub struct BridgeCtx {
    pub store: Arc<dyn BridgeStore>,
    pub paths: BridgePaths,
    /// The PE scans (production: [`crate::prod::InProcessScans`], no rustInvoke hop).
    pub scans: Arc<dyn PeScans>,
    /// The CM client, as the install crate uses it. Only anonymous PICS reads and an already-open session
    /// (`acquire_open`) are used: no op in this crate starts a new logon, so Mac Steam's Friends session is
    /// never signed out.
    pub cm: Arc<dyn InstallCm>,
    /// The app-wide shutdown every op registers with (G-95-2, the Rust shutdown contract): an op holds a
    /// `steambridge` registrant for its duration, and a write or PICS read not yet started is refused once
    /// the token is cancelled. Tests pass a fresh `Shutdown::new()`; the shell passes `global().clone()`.
    pub shutdown: gamelib_core::shutdown::Shutdown,
}

/// What one wine step answered (the shared-redist runner's seam, 95.1-03).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WineOutcome {
    /// The wine child's exit code. `None` when nothing ran, the child was killed or a signal ended it.
    pub code: Option<i32>,
    /// What the child wrote to stdout (capped by the wine crate).
    pub stdout: String,
    /// The bound passed: the child and its tree were killed.
    pub timed_out: bool,
    /// The run's cancel, or the app's shutdown, ended the step.
    pub cancelled: bool,
}

/// Runs one wine step (the `WineCommandArgs` JSON object the wine crate decodes) in a bottle, bounded and
/// cancellable. The production impl ([`crate::prod::ProcWineRunner`]) spawns only through gamelib-proc's helper
/// class, so the child and its tree are reclaimed on the bound, on `cancel` and on app exit; a test's scripted
/// impl answers without spawning. Synchronous: ops run on the shell's rustInvoke worker thread.
///
/// The `Debug` derive is deliberately absent (T-28-04): a command carries a bottle path and an installer path.
pub trait WineRunner: Send + Sync + 'static {
    fn run(&self, command: &Value, bound: Duration, cancel: &CancelToken) -> WineOutcome;
}

/// The string-op engine seam (95.1-03): the engine's ops the bridge session end needs
/// (`engine_bottle_kill_wineserver`, `engine_bottle_reap_survivors`, `engine_cx_resolve_bin_dir`), reached by
/// name so a golden replay answers them from recorded entries and `gamelib-engine` stays a dependency of the
/// shell only. Mirrors `gamelib-steamlaunch`'s `EngineOps`. An `Err` is the engine's own fixed word.
pub trait BridgeEngine: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// The shared-redist download, as the install crate runs it (`download_shared_redist_with`). `args` is the
/// `RedistArgs`-shaped object (`gameAppId`, `cacheSteamappsDir`, `optInDepotIds`, `allowLogon`); `cancel` is
/// the run's token, the same one the wine steps take; `on_component` hears each component label before its
/// depot's download starts. The answer is the download result JSON, or a fixed word (`download-failed`,
/// `steambridge_redist_install:not-ready`); never a message that could carry a path (T-28-04).
pub trait RedistDownload: Send + Sync + 'static {
    fn download(
        &self,
        args: &Value,
        cancel: &CancelToken,
        on_component: &dyn Fn(&str),
    ) -> Result<Value, String>;
}

/// The known-fix opt-in (D-03: Rust never calls TS for it): the raw `steamSharedRedists` member of the game's
/// tier-2 profile, read local-then-bundled only. The runner normalises it; this port does not interpret it.
pub trait RedistOptIn: Send + Sync + 'static {
    fn steam_shared_redists(&self, app_id: &str) -> Option<Value>;
}

/// A CM that answers every read as down and holds no session: the unit tests of this crate never reach a
/// real one (a real one would open the Steam services).
#[cfg(test)]
pub(crate) mod test_support {
    use std::time::Duration;

    use gamelib_steaminstall::ports::{Acquired, InstallCm};
    use serde_json::{json, Value};

    /// A CM that answers every read as down and holds no session: the unit tests never reach a real one.
    pub struct NoCm;

    impl InstallCm for NoCm {
        fn acquire(&self, _: &str, _: Option<&str>) -> Acquired {
            Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _: &str) -> Option<u32> {
            None
        }
        fn release(&self, _: u32) {}
        fn licenses(&self, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn product_info(
            &self,
            _: u32,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn manifest_request_code(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: String,
            _: String,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn anon_product_info(
            &self,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn ensure_client_ready(&self, _: &str) -> Value {
            json!({ "status": "needs-install", "ready": false })
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }
}
