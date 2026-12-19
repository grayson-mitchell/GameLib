//! The roots no removal, move or reset may take out (the TS `protectedRootsFor`, 98.2-03).

use std::path::PathBuf;

/// What the list is built from: app paths and global settings only. There is deliberately no target, manifest or library-entry
/// member: a root derived from the thing under test would protect nothing.
#[derive(Debug, Clone, Default)]
pub struct RootInputs {
    pub user_home: PathBuf,
    pub app_folder: PathBuf,
    /// The `defaultInstallPath` setting.
    pub default_install_path: Option<String>,
    /// The `sharedWinePrefix` setting.
    pub shared_wine_prefix: Option<String>,
}

pub fn protected_roots_for(_inputs: &RootInputs) -> Vec<String> {
    Vec::new()
}
