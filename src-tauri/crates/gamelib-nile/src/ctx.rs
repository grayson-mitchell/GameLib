//! What every Amazon op is handed: the launch context (and through it the engine, wine, known-fix and information
//! contexts), the on-disk layout of nile's config directory and the platform. The crate reads no environment variable
//! and no profile path of its own: the shell or the CLI hands the roots in, and building a context spawns nothing and
//! waits on nothing (D-17).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::login_window::{LoginWindow, NoLoginWindow};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::sinks::EngineUi;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::installed_games::FailedSetups;
use tokio_util::sync::CancellationToken;

use crate::auth::AuthState;
use crate::game::{files, plain_app_name};
use crate::library::LibraryState;
use crate::runner::{CallRunnerSeam, NileRunner};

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

    /// `<nile_config>/manifests/<app>.raw`, the manifest nile stored for a game; only for a name [`plain_app_name`]
    /// accepts, so it is never a path outside that folder.
    pub fn manifest(&self, app: &str) -> Option<PathBuf> {
        plain_app_name(app).then(|| {
            self.nile_config
                .join("manifests")
                .join(format!("{app}.raw"))
        })
    }
}

/// The Verifies in flight, by app name, each with the token its reading of the files looks at. No run is registered while
/// GameLib reads, so this is what a Stop reaches then.
type Verifies = Arc<Mutex<HashMap<String, CancellationToken>>>;

fn lock(verifies: &Verifies) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
    verifies.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One Verify a Stop or a shutdown can end, until this is dropped. The app's abort claim keeps a second one out.
pub struct VerifyWatch {
    verifies: Verifies,
    app_name: String,
    /// A child of the shutdown token.
    pub token: CancellationToken,
}

impl Drop for VerifyWatch {
    fn drop(&mut self) {
        lock(&self.verifies).remove(&self.app_name);
    }
}

/// The shell (or the CLI) builds one `NileCtx` and every op takes `&NileCtx`. A clone shares the launch context, the
/// port slots and the state cells: the sign-in, the library (one library per boot, like the TS runtime
/// state) and the setups that failed this session.
#[derive(Clone)]
pub struct NileCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where nile's files live.
    pub paths: NilePaths,
    /// The host operating system.
    pub platform: Platform,
    /// The one seam every nile run goes through (D-17): [`CallRunnerSeam`] unless a test replaces it.
    runner: Arc<dyn NileRunner>,
    /// The shell's login window seam (the sign-out's cookie clear). [`NoLoginWindow`] until the shell installs one.
    login_window: Arc<dyn LoginWindow>,
    /// Whether [`NileCtx::with_login_window`] was called: the CLI installs none, and the sign-out then skips its cookie
    /// step and says so.
    login_window_installed: bool,
    auth: Arc<AuthState>,
    library: Arc<LibraryState>,
    failed_setups: Arc<FailedSetups>,
    /// How the free space of a game's disk is read: [`files::free_bytes`] unless a test answers instead.
    free_space: fn(&Path) -> Option<u64>,
    verifies: Verifies,
}

impl NileCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(launch: Arc<LaunchCtx>, paths: NilePaths, platform: Platform) -> NileCtx {
        NileCtx {
            runner: Arc::new(CallRunnerSeam::new(launch.clone())),
            launch,
            paths,
            platform,
            login_window: Arc::new(NoLoginWindow),
            login_window_installed: false,
            auth: Arc::default(),
            library: Arc::default(),
            failed_setups: Arc::default(),
            free_space: files::free_bytes,
            verifies: Arc::default(),
        }
    }

    /// The runner seam: every nile command is run through it.
    pub fn runner(&self) -> &dyn NileRunner {
        self.runner.as_ref()
    }

    /// Replaces the runner seam (the production runner, or a scripted one in a test).
    pub fn with_runner(mut self, runner: Arc<dyn NileRunner>) -> NileCtx {
        self.runner = runner;
        self
    }

    /// The free bytes of the disk `folder` is on; `None` where the system does not say.
    pub fn free_bytes(&self, folder: &Path) -> Option<u64> {
        (self.free_space)(folder)
    }

    /// Replaces how the free space is read (a test's answer).
    pub fn with_free_space(mut self, free_space: fn(&Path) -> Option<u64>) -> NileCtx {
        self.free_space = free_space;
        self
    }

    /// Lists a Verify of the app as one that [`NileCtx::stop_verify`] ends.
    pub fn watch_verify(&self, app_name: &str) -> VerifyWatch {
        let token = self.shutdown().token().child_token();
        lock(&self.verifies).insert(app_name.to_string(), token.clone());
        VerifyWatch {
            verifies: self.verifies.clone(),
            app_name: app_name.to_string(),
            token,
        }
    }

    /// Cancels the token of the app's Verify. `false` when none is listed, or it was cancelled already.
    pub fn stop_verify(&self, app_name: &str) -> bool {
        match lock(&self.verifies).get(app_name) {
            Some(token) if !token.is_cancelled() => {
                token.cancel();
                true
            }
            _ => false,
        }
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
    pub fn with_login_window(mut self, window: Arc<dyn LoginWindow>) -> NileCtx {
        self.login_window = window;
        self.login_window_installed = true;
        self
    }

    /// The sign-in state.
    pub fn auth(&self) -> &AuthState {
        &self.auth
    }

    /// The in-memory library state.
    pub fn library(&self) -> &LibraryState {
        &self.library
    }

    /// The setups that failed this session with an error a retry can cure: the launch hook's one-retry bound.
    pub fn failed_setups(&self) -> &FailedSetups {
        &self.failed_setups
    }

    /// The renderer push (`gameStatusUpdate`, the progress channels).
    pub fn emitter(&self) -> Arc<dyn FrontendEmitter> {
        self.launch.engine.emitter.clone()
    }

    /// The window-facing sinks (notify, dialog, raise, send to the sidecar); `None` headless.
    pub fn ui(&self) -> Option<Arc<dyn EngineUi>> {
        self.launch.engine.ui.clone()
    }

    /// The launch context itself.
    pub fn launch(&self) -> &Arc<LaunchCtx> {
        &self.launch
    }

    /// The shutdown handle: an op holds a registrant of it and races its token.
    pub fn shutdown(&self) -> &Shutdown {
        &self.launch.engine.shutdown
    }
}
