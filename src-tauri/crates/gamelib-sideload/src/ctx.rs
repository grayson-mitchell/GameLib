//! What every sideload op is handed: the launch context (and through it the engine, wine, known-fix and information contexts),
//! the platform and the ports the shell fills (shortcuts, recent games, the guarded removal). The crate reads no environment
//! variable and no profile path of its own: the shell or a test hands the roots in, and building a context spawns nothing and
//! waits on nothing (D-17).

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_log::{Level, Prefix};
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{RemoveReply, Reply, Request};
use gamelib_store::host::Store;
use gamelib_store::table::row_for_key;

/// The host operating system, handed in by the caller (no `cfg!` of this crate's own decides behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

/// The cross-store install census a removing op is handed as an argument (`None`: the caller has none, which
/// `gamelib-safety` answers `unknown`, so the removal refuses). The crate never reads it from anywhere else.
pub type KnownInstalls = Option<Vec<gamelib_safety::wire::Known>>;

/// A boxed future the ports answer with, so they can be trait objects.
pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the shell owns that this crate may not reach: the shortcut writes and the recent-games list (the TypeScript called them
/// through `rustInvoke` channels) and the guarded removal (the TypeScript's `safety_*` channels). An `Err` is the fixed word
/// of the call that failed, which the caller logs or turns into a refusal; it is never a path.
///
/// Every method has a default: the shortcut and recent-games calls answer `unavailable` until the shell installs its own (92.3),
/// and the removal runs `gamelib-safety` in this process.
pub trait SideloadPorts: Send + Sync {
    /// `addShortcuts` for the game with this app name.
    fn add_shortcuts<'a>(&'a self, _app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("unavailable".to_string()) })
    }

    /// `removeShortcuts` for the game with this app name.
    fn remove_shortcuts<'a>(&'a self, _app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("unavailable".to_string()) })
    }

    /// `removeNonSteamGame`: the Steam shortcut of the game.
    fn remove_steam_shortcut<'a>(
        &'a self,
        _app_name: &'a str,
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("unavailable".to_string()) })
    }

    /// `removeRecentGame`.
    fn remove_recent<'a>(&'a self, _app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("unavailable".to_string()) })
    }

    /// `gamelib_safety::remove::check_removal`: read-only.
    fn check_removal<'a>(&'a self, request: &'a Request) -> PortFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            let request = request.clone();
            tokio::task::spawn_blocking(move || {
                gamelib_safety::remove::check_removal(&request, CaseMode::Auto)
            })
            .await
            .map_err(|_| "rust-invoke-failed".to_string())
        })
    }

    /// `gamelib_safety::remove::remove_tree`: re-checks every target itself, then deletes.
    fn remove_tree<'a>(
        &'a self,
        request: &'a Request,
    ) -> PortFuture<'a, Result<RemoveReply, String>> {
        Box::pin(async move {
            let request = request.clone();
            tokio::task::spawn_blocking(move || {
                gamelib_safety::remove::remove_tree(&request, CaseMode::Auto)
            })
            .await
            .map_err(|_| "rust-invoke-failed".to_string())
        })
    }
}

/// The ports a context has until the shell installs its own: the removal is in-process, the rest are unavailable.
pub struct LocalPorts;

impl SideloadPorts for LocalPorts {}

/// The shell (or a test) builds one `SideloadCtx` and every op takes `&SideloadCtx`. A clone shares the launch context and the
/// ports.
#[derive(Clone)]
pub struct SideloadCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// The host operating system.
    pub platform: Platform,
    ports: Arc<dyn SideloadPorts>,
    /// Held for every read-modify-write of `games` (92.3 WR-04): an add and an uninstall's drop each re-read the list and write
    /// it back under it, so neither writes over the other's change. Shared by every clone. Never held across an `.await`.
    library_lock: Arc<std::sync::Mutex<()>>,
}

impl SideloadCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(launch: Arc<LaunchCtx>, platform: Platform) -> SideloadCtx {
        SideloadCtx {
            launch,
            platform,
            ports: Arc::new(LocalPorts),
            library_lock: Arc::default(),
        }
    }

    /// Replaces the ports (the shell's, or a scripted set in a test).
    pub fn with_ports(mut self, ports: Arc<dyn SideloadPorts>) -> SideloadCtx {
        self.ports = ports;
        self
    }

    /// The lock every read-modify-write of `games` holds (92.3 WR-04). A poisoned lock is still a lock: the list is re-read under
    /// it, so a writer that panicked left nothing half-applied to guard against.
    pub(crate) fn library_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.library_lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The shell-owned calls.
    pub fn ports(&self) -> &dyn SideloadPorts {
        self.ports.as_ref()
    }

    /// The renderer push (`gameStatusUpdate`, `refreshLibrary`, `removalRefusedNotice`).
    pub fn emitter(&self) -> Arc<dyn FrontendEmitter> {
        self.launch.engine.emitter.clone()
    }

    /// The window-facing sinks (notify, dialog, raise); `None` headless.
    pub fn ui(&self) -> Option<Arc<dyn EngineUi>> {
        self.launch.engine.ui.clone()
    }

    /// The engine's clock.
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.launch.engine.clock.clone()
    }

    /// The shutdown handle: an op holds a registrant of it and races its token.
    pub fn shutdown(&self) -> &Shutdown {
        &self.launch.engine.shutdown
    }

    /// A line for `gamelib.log`. The text is fixed: no path, no URL, no argument.
    pub fn log(&self, prefix: Prefix, level: Level, text: &str) {
        self.launch.log_sink.general(prefix, level, text);
    }

    /// `sendFrontendMessage('refreshLibrary', 'sideload')` and its kin.
    pub fn send(&self, channel: &str, args: Vec<serde_json::Value>) {
        self.emitter().emit(channel, args);
    }

    /// `<user data>/sideload_apps/library.json`.
    pub fn library_path(&self) -> PathBuf {
        self.launch
            .engine
            .paths
            .user_data
            .join("sideload_apps")
            .join("library.json")
    }
}

/// The store could not be opened; nothing else is said (a store failure is never worded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

/// `sideloadedStore`: `sideload_apps/library.json` through its row in the shared store table, so the host applies the kind,
/// family and dot-path rules the TypeScript `TypeCheckedStoreBackend` used. A file the host cannot read opens read-only (its
/// bytes copied aside, never overwritten) and writes through it are refused.
pub fn library_store(ctx: &SideloadCtx) -> Result<Arc<Store>, StoreUnavailable> {
    let row = row_for_key("sideload_apps/library").ok_or(StoreUnavailable)?;
    ctx.launch
        .engine
        .host
        .open_row(row, ctx.library_path())
        .map_err(|_| StoreUnavailable)
}
