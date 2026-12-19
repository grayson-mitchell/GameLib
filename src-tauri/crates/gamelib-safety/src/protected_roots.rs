//! The roots no removal, move or reset may take out (the TS `protectedRootsFor`, 98.2-03).

use std::path::{Path, PathBuf};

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

/// The list, in the TS order: the home folder, GameLib's app folder, its game folder and Wine prefixes, the two settings, then
/// the folders under home that people keep their own files in. Empty entries are dropped and a repeat keeps its first position.
///
/// The game folder and the prefixes are derived from the home folder as `appPaths.ts` derives them. With no home folder they
/// stay relative (as in the TS) and there are no user-folder entries. Filesystem, drive and UNC roots are not listed: the
/// guard refuses them itself.
pub fn protected_roots_for(inputs: &RootInputs) -> Vec<String> {
    let home = &inputs.user_home;
    let games = home.join("Games").join("GameLib");
    let prefixes = games.join("Prefixes");
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut candidates = vec![
        text(home),
        text(&inputs.app_folder),
        text(&games),
        text(&prefixes),
        text(&prefixes.join("default")),
        text(&prefixes.join("shared")),
    ];
    candidates.extend(inputs.default_install_path.clone());
    candidates.extend(inputs.shared_wine_prefix.clone());
    if !home.as_os_str().is_empty() {
        for name in ["Desktop", "Documents", "Downloads", "Applications"] {
            candidates.push(text(&home.join(name)));
        }
    }
    let mut roots: Vec<String> = Vec::new();
    for root in candidates {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}
