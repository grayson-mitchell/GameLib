//! What every Amazon op is handed: the launch context (and through it the engine, wine, known-fix and information
//! contexts), the on-disk layout of nile's config directory and the platform. The crate reads no environment variable
//! and no profile path of its own: the shell or the CLI hands the roots in, and building a context spawns nothing and
//! waits on nothing (D-17).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::dialogs::LaunchDialogs;

/// The host operating system, handed in by the caller (no `cfg!` of this crate's own decides behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

/// The nile on-disk locations, derived from the boot's roots exactly as the TypeScript `deriveNilePaths` does
/// (`storeManagers/nile/constants.ts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NilePaths {
    /// The app folder the layout hangs off.
    pub app_folder: PathBuf,
    /// The user-data folder.
    pub user_data: PathBuf,
    /// The tools folder.
    pub tools_path: PathBuf,
    /// `<appFolder>/nile_config`: the `NILE_CONFIG_PATH` value (D-02; `runRunnerCommand` sets it to the parent of
    /// `nileConfigPath`, and nile appends `nile` to it).
    pub config_dir: PathBuf,
    /// `<config_dir>/nile`: the TS `nileConfigPath`, the folder nile keeps its state in.
    pub nile_config: PathBuf,
    /// `<nile_config>/installed.json`.
    pub installed_json: PathBuf,
    /// `<nile_config>/library.json`.
    pub library_json: PathBuf,
    /// `<nile_config>/current_user.json`.
    pub user_json: PathBuf,
}

impl NilePaths {
    /// Derives the layout from the app folder, the user-data folder and the tools folder (D-01).
    pub fn derive(app_folder: &Path, user_data: &Path, tools_path: &Path) -> NilePaths {
        let config_dir = app_folder.join("nile_config");
        let nile_config = config_dir.join("nile");
        NilePaths {
            app_folder: app_folder.to_path_buf(),
            user_data: user_data.to_path_buf(),
            tools_path: tools_path.to_path_buf(),
            installed_json: nile_config.join("installed.json"),
            library_json: nile_config.join("library.json"),
            user_json: nile_config.join("current_user.json"),
            config_dir,
            nile_config,
        }
    }
}

/// The shell (or the CLI) builds one `NileCtx` and every op takes `&NileCtx`. A clone shares the launch context.
#[derive(Clone)]
pub struct NileCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where nile's files live.
    pub paths: NilePaths,
    /// The host operating system.
    pub platform: Platform,
}

impl NileCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(launch: Arc<LaunchCtx>, paths: NilePaths, platform: Platform) -> NileCtx {
        NileCtx {
            launch,
            paths,
            platform,
        }
    }

    /// The renderer push (`gameStatusUpdate`, the progress channels).
    pub fn emitter(&self) -> Arc<dyn FrontendEmitter> {
        self.launch.engine.emitter.clone()
    }

    /// The window-facing sinks (notify, dialog, raise, send to the sidecar); `None` headless.
    pub fn ui(&self) -> Option<Arc<dyn EngineUi>> {
        self.launch.engine.ui.clone()
    }

    /// The modal the prepare steps ask; `None` headless (every ask is then a dismissal).
    pub fn dialogs(&self) -> Option<Arc<dyn LaunchDialogs>> {
        self.launch.dialogs.clone()
    }

    /// The launch context itself.
    pub fn launch(&self) -> &Arc<LaunchCtx> {
        &self.launch
    }

    /// The engine's clock.
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.launch.engine.clock.clone()
    }

    /// The shutdown handle: an op holds a registrant of it and races its token.
    pub fn shutdown(&self) -> &Shutdown {
        &self.launch.engine.shutdown
    }
}
