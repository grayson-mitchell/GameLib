//! What every legendary op is handed: the launch context (and through it the engine, wine, known-fix and
//! information contexts), the on-disk layout of legendary's config directory and the platform. The crate reads
//! no environment variable and no profile path of its own: the shell or the CLI hands the roots and the snap
//! fact in, and building a context spawns nothing and waits on nothing (D-17).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_launch::ctx::LaunchCtx;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::{IndexMap, IndexSet};

use crate::runner::{CallRunnerSeam, EpicStatus, LaunchEpicStatus, LegendaryRunner};

/// The host operating system, handed in by the caller (no `cfg!` of this crate's own decides behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

/// The Legendary on-disk locations, derived from the boot's roots exactly as the TypeScript
/// `deriveLegendaryPaths` and the EOS overlay module do (`legendary/constants.ts`, `eos_overlay/eos_overlay.ts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendaryPaths {
    /// `<appFolder>/legendaryConfig/legendary`, or `<XDG_CONFIG_HOME>/legendary` under snap.
    pub config_dir: PathBuf,
    /// `<config>/user.json`: its existence is the signed-in test.
    pub user_json: PathBuf,
    /// `<config>/installed.json`.
    pub installed_json: PathBuf,
    /// `<config>/third-party-installed.json`.
    pub third_party_installed_json: PathBuf,
    /// `<config>/metadata`.
    pub metadata_dir: PathBuf,
    /// `<config>/assets.json`.
    pub assets_json: PathBuf,
    /// `<config>/overlay_version.json`.
    pub overlay_version_json: PathBuf,
    /// `<config>/overlay_install.json`.
    pub overlay_install_json: PathBuf,
    /// `<toolsPath>/redist/legendary`.
    pub redist_dir: PathBuf,
    /// The default EOS overlay install path, `<toolsPath>/eos_overlay`.
    pub default_eos_overlay_dir: PathBuf,
}

impl LegendaryPaths {
    /// Derives the layout. `snap_config_home` is `Some(<XDG_CONFIG_HOME>)` when the shell says it runs under
    /// snap (the config directory then lives under it), `None` otherwise.
    pub fn derive(
        app_folder: &Path,
        tools_path: &Path,
        snap_config_home: Option<PathBuf>,
    ) -> LegendaryPaths {
        let config_dir = match snap_config_home {
            Some(home) => home.join("legendary"),
            None => app_folder.join("legendaryConfig").join("legendary"),
        };
        LegendaryPaths {
            user_json: config_dir.join("user.json"),
            installed_json: config_dir.join("installed.json"),
            third_party_installed_json: config_dir.join("third-party-installed.json"),
            metadata_dir: config_dir.join("metadata"),
            assets_json: config_dir.join("assets.json"),
            overlay_version_json: config_dir.join("overlay_version.json"),
            overlay_install_json: config_dir.join("overlay_install.json"),
            redist_dir: tools_path.join("redist").join("legendary"),
            default_eos_overlay_dir: tools_path.join("eos_overlay"),
            config_dir,
        }
    }
}

/// The in-memory library, the TypeScript `legendaryRuntime.libraryState`: the account set, the loaded library
/// and the installed map, each in insertion order like the JavaScript `Set` and `Map` they copy (a re-insert
/// keeps the first position and takes the new value, a delete closes the gap).
///
/// The values are the store crate's ordered [`Json`], so a `LegendaryGameInfo` keeps the key order of the TS
/// object literal and a number keeps its JS text. An `undefined` field of the TS is an absent key here.
#[derive(Debug, Default)]
pub struct LibraryState {
    /// `allGames`: the app names of `metadata/*.json`, in the order `loadGamesInAccount` read them.
    pub all_games: IndexSet<String>,
    /// `library`: the `LegendaryGameInfo` of every game `loadFile` loaded, by app name.
    pub library: IndexMap<String, Json>,
    /// `installedGames`: `installed.json` entries in file order, then the third-party entries.
    pub installed_games: IndexMap<String, Json>,
}

/// The shell (or the CLI) builds one `LegendaryCtx` and every op takes `&LegendaryCtx`.
#[derive(Clone)]
pub struct LegendaryCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where legendary's files live.
    pub paths: LegendaryPaths,
    /// The host operating system.
    pub platform: Platform,
    /// Whether the shell runs under snap (the config directory then comes from `XDG_CONFIG_HOME`).
    pub snap: bool,
    /// The in-memory library, shared by every clone of this context (one library per boot, like the TS
    /// runtime state). Reach it through [`LegendaryCtx::library`].
    library: Arc<Mutex<LibraryState>>,
    /// The one seam every legendary run goes through (D-17): [`CallRunnerSeam`] over the shared runner unless a
    /// test replaces it. Reach it through [`LegendaryCtx::runner`].
    runner: Arc<dyn LegendaryRunner>,
    /// The Epic status check the runner-backed reads ask: the launch crate's one check unless a test replaces it.
    epic: Arc<dyn EpicStatus>,
}

impl LegendaryCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(
        launch: Arc<LaunchCtx>,
        paths: LegendaryPaths,
        platform: Platform,
        snap: bool,
    ) -> LegendaryCtx {
        let runner: Arc<dyn LegendaryRunner> = Arc::new(CallRunnerSeam::new(launch.clone()));
        let epic: Arc<dyn EpicStatus> = Arc::new(LaunchEpicStatus::new(launch.clone()));
        LegendaryCtx {
            launch,
            paths,
            platform,
            snap,
            library: Arc::new(Mutex::new(LibraryState::default())),
            runner,
            epic,
        }
    }

    /// The runner seam: every legendary command is run through it.
    pub fn runner(&self) -> &dyn LegendaryRunner {
        self.runner.as_ref()
    }

    /// The Epic status check (`isEpicServiceOffline` for the Epic Games Store).
    pub fn epic(&self) -> &dyn EpicStatus {
        self.epic.as_ref()
    }

    /// Replaces the runner seam (a scripted replay of a recorded transcript).
    #[cfg(feature = "testing")]
    pub fn with_runner(mut self, runner: Arc<dyn LegendaryRunner>) -> LegendaryCtx {
        self.runner = runner;
        self
    }

    /// Replaces the Epic status check (a scripted answer).
    #[cfg(feature = "testing")]
    pub fn with_epic_status(mut self, epic: Arc<dyn EpicStatus>) -> LegendaryCtx {
        self.epic = epic;
        self
    }

    /// The in-memory library, locked. A panic while it was held does not make it unreadable (the data is
    /// plain maps, so a half-finished update is still a coherent library).
    pub fn library(&self) -> MutexGuard<'_, LibraryState> {
        self.library.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A line for `gamelib.log` under the `Legendary` prefix. The text is fixed: an op name, an app name or a
    /// failure category, never a path, a URL or a JavaScript error text (Prohibition 1).
    pub fn log(&self, level: Level, message: &str) {
        self.log_as(Prefix::Legendary, level, message);
    }

    /// [`LegendaryCtx::log`] under another prefix, where the TypeScript logged under one (`Backend` for the Epic
    /// status warnings, none for the install info retry).
    pub fn log_as(&self, prefix: Prefix, level: Level, message: &str) {
        self.launch.log_sink.general(prefix, level, message);
    }
}
