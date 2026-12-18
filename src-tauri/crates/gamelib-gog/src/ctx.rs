//! What every GOG op is handed: the launch context (and through it the engine, wine, known-fix and information
//! contexts), the on-disk layout of gogdl's config directory, the platform, the port slots and the five state
//! cells. The crate reads no environment variable and no profile path of its own: the shell or the CLI hands the
//! roots in, and building a context spawns nothing and waits on nothing (D-17).
//!
//! Every port slot and state cell is declared here once (92-03), so a later plan fills a cell's fields in its own
//! module and never edits this file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::login_window::{LoginWindow, NoLoginWindow};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_launch::prepare::installed_games::FailedSetups;

use crate::auth::AuthState;
use crate::http::Http;
use crate::library::LibraryState;
use crate::mirror::MirrorState;
use crate::presence::PresenceState;
use crate::runner::{CallRunnerSeam, GogRunner};

/// The host operating system, handed in by the caller (no `cfg!` of this crate's own decides behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

/// The GOG on-disk locations, derived from the boot's roots exactly as the TypeScript `deriveGogPaths` does
/// (`storeManagers/gog/constants.ts`), plus the two store files the GOG user and library state live in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogPaths {
    /// `<appFolder>/gogdlConfig`: the `GOGDL_CONFIG_PATH` value (gogdl appends `heroic_gogdl` to it).
    pub gogdl_config_root: PathBuf,
    /// `<root>/heroic_gogdl`: the folder gogdl keeps its state in.
    pub gogdl_config_path: PathBuf,
    /// `<config>/gog-support`.
    pub gog_support_path: PathBuf,
    /// `<config>/manifests`.
    pub manifests_dir: PathBuf,
    /// `<toolsPath>/redist/gog`.
    pub gog_redist_path: PathBuf,
    /// `<userData>/gog_store`.
    pub store_dir: PathBuf,
    /// `<store>/auth.json`: gogdl's `gogdlAuthConfig`.
    pub auth_json: PathBuf,
    /// `<store>/installed.json`.
    pub installed_json: PathBuf,
}

impl GogPaths {
    /// Derives the layout from the app folder, the user-data folder and the tools folder.
    pub fn derive(app_folder: &Path, user_data: &Path, tools_path: &Path) -> GogPaths {
        let gogdl_config_root = app_folder.join("gogdlConfig");
        let gogdl_config_path = gogdl_config_root.join("heroic_gogdl");
        let store_dir = user_data.join("gog_store");
        GogPaths {
            gog_support_path: gogdl_config_path.join("gog-support"),
            manifests_dir: gogdl_config_path.join("manifests"),
            gog_redist_path: tools_path.join("redist").join("gog"),
            auth_json: store_dir.join("auth.json"),
            installed_json: store_dir.join("installed.json"),
            gogdl_config_root,
            gogdl_config_path,
            store_dir,
        }
    }
}

/// The cross-store install census a folder-moving or removing op is handed as an argument (`None`: the caller has
/// none). The crate never reads it from anywhere else (RESEARCH Pattern 4).
pub type KnownInstalls = Option<Vec<gamelib_launch::move_install::Known>>;

/// The shell (or the CLI) builds one `GogCtx` and every op takes `&GogCtx`. A clone shares the launch context, the
/// port slots and the five state cells: the sign-in state, the library (one per boot, like the TS runtime state), its mirror,
/// presence and the setups that failed this session.
#[derive(Clone)]
pub struct GogCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where gogdl's files live.
    pub paths: GogPaths,
    /// The host operating system.
    pub platform: Platform,
    /// The one seam every gogdl run goes through (D-17): [`CallRunnerSeam`] unless a test replaces it.
    runner: Arc<dyn GogRunner>,
    /// The one HTTP seam: the launch context's information `Http` unless a test replaces it.
    http: Arc<dyn Http>,
    /// The shell's login window seam: [`NoLoginWindow`] until the shell installs its own, which makes every window
    /// call answer `no-window`.
    login_window: Arc<dyn LoginWindow>,
    /// Whether a window was installed: an op that needs one fails at its start when it was not.
    login_window_installed: bool,
    auth: Arc<AuthState>,
    library: Arc<LibraryState>,
    mirror: Arc<MirrorState>,
    presence: Arc<PresenceState>,
    failed_setups: Arc<FailedSetups>,
}

impl GogCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(launch: Arc<LaunchCtx>, paths: GogPaths, platform: Platform) -> GogCtx {
        GogCtx {
            runner: Arc::new(CallRunnerSeam::new(launch.clone())),
            http: launch.info.http.clone(),
            launch,
            paths,
            platform,
            login_window: Arc::new(NoLoginWindow),
            login_window_installed: false,
            auth: Arc::default(),
            library: Arc::default(),
            mirror: Arc::default(),
            presence: Arc::default(),
            failed_setups: Arc::default(),
        }
    }

    /// The runner seam: every gogdl command is run through it.
    pub fn runner(&self) -> &dyn GogRunner {
        self.runner.as_ref()
    }

    /// Replaces the runner seam (a scripted runner in a test).
    pub fn with_runner(mut self, runner: Arc<dyn GogRunner>) -> GogCtx {
        self.runner = runner;
        self
    }

    /// The HTTP seam.
    pub fn http(&self) -> &dyn Http {
        self.http.as_ref()
    }

    /// Replaces the HTTP seam (a `Replay` in a test).
    pub fn with_http(mut self, http: Arc<dyn Http>) -> GogCtx {
        self.http = http;
        self
    }

    /// The shell's login window seam.
    pub fn login_window(&self) -> &dyn LoginWindow {
        self.login_window.as_ref()
    }

    /// Whether the shell (or a test) installed a login window.
    pub fn has_login_window(&self) -> bool {
        self.login_window_installed
    }

    /// Fills the login window seam (the shell, over its Rust-owned login windows; a recording window in a test).
    pub fn with_login_window(mut self, window: Arc<dyn LoginWindow>) -> GogCtx {
        self.login_window = window;
        self.login_window_installed = true;
        self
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

    /// The engine's clock.
    pub fn clock(&self) -> Arc<dyn Clock> {
        self.launch.engine.clock.clone()
    }

    /// The shutdown handle: an op holds a registrant of it and races its token.
    pub fn shutdown(&self) -> &Shutdown {
        &self.launch.engine.shutdown
    }

    /// The sign-in state.
    pub fn auth(&self) -> &AuthState {
        &self.auth
    }

    /// The in-memory library state.
    pub fn library(&self) -> &LibraryState {
        &self.library
    }

    /// The setups that failed this session: what bounds a launch's retry of one.
    pub fn failed_setups(&self) -> &FailedSetups {
        &self.failed_setups
    }

    /// The library mirror's state.
    pub fn mirror(&self) -> &MirrorState {
        &self.mirror
    }

    /// The presence and playtime state.
    pub fn presence(&self) -> &PresenceState {
        &self.presence
    }
}
