//! What every GOG op is handed: the launch context (and through it the engine, wine, known-fix and information
//! contexts), the on-disk layout of gogdl's config directory and the platform. The crate reads no environment
//! variable and no profile path of its own: the shell or the CLI hands the roots in, and building a context spawns
//! nothing and waits on nothing (D-17).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;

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

/// The shell (or the CLI) builds one `GogCtx` and every op takes `&GogCtx`.
#[derive(Clone)]
pub struct GogCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where gogdl's files live.
    pub paths: GogPaths,
    /// The host operating system.
    pub platform: Platform,
}

impl GogCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(launch: Arc<LaunchCtx>, paths: GogPaths, platform: Platform) -> GogCtx {
        GogCtx {
            launch,
            paths,
            platform,
        }
    }
}
