//! The overlay's on-disk layout (`overlayPaths.ts`, Phase 97.2-01): sibling to the DRM root, under
//! `<appFolder>/steam-bridge/overlay/`.
//!
//! The paths are POSIX text, resolved lexically as `path.join` does (repeated slashes, `.` and `..` collapse), whatever
//! platform runs this: the overlay is macOS-only. The three places that name these directories (this module, the clone
//! core's [`Policy::runners_root`](crate::clone::Policy::runners_root) and the wine-log rules'
//! [`trace_roots`](crate::head::wine_log::trace_roots)) are tested against one another so they cannot drift.

use std::path::{Path, PathBuf};

use crate::drm::mode::is_crossover_build;
use crate::drm::paths::join_normalised;

/// An overlay layout's roots, and the getters for the directories beneath `runners`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayPaths {
    /// `<appFolder>/steam-bridge/overlay`.
    pub root: PathBuf,
    /// `<root>/runners`.
    pub runners_root: PathBuf,
    /// `<root>/trace`.
    pub trace_root: PathBuf,
}

/// `buildOverlayPaths`: the layout under `app_folder`. `None` for a folder that is empty, not absolute, or holds a control
/// character below U+0020 (U+007F is allowed, as the TypeScript allowed it): the same rule as the DRM layout's.
pub fn build_overlay_paths(app_folder: &Path) -> Option<OverlayPaths> {
    let folder = app_folder.to_string_lossy();
    if folder.is_empty() || !folder.starts_with('/') || folder.chars().any(|c| c < '\u{20}') {
        return None;
    }
    let root = join_normalised(&folder, &["steam-bridge", "overlay"]);
    let under = |name: &str| PathBuf::from(format!("{}/{name}", root.trim_end_matches('/')));
    Some(OverlayPaths {
        runners_root: under("runners"),
        trace_root: under("trace"),
        root: PathBuf::from(root),
    })
}

impl OverlayPaths {
    /// `runnerDir`: `<runners>/crossover-<build>` for a CrossOver build (`^[0-9]{1,4}(\.[0-9]{1,6}){2,4}$`), else `None`.
    /// A build is digits and dots only, so a joined path can never leave its root and the TypeScript's `contained` check has
    /// nothing left to refuse here.
    pub fn runner_dir(&self, crossover_build: &str) -> Option<PathBuf> {
        is_crossover_build(crossover_build).then(|| {
            PathBuf::from(format!(
                "{}/crossover-{crossover_build}",
                self.runners_root.to_string_lossy()
            ))
        })
    }

    /// `runnerCxRoot`: the clone's `CrossOver` folder, `<runners>/crossover-<build>/CrossOver`.
    pub fn runner_cx_root(&self, crossover_build: &str) -> Option<PathBuf> {
        self.runner_dir(crossover_build)
            .map(|dir| PathBuf::from(format!("{}/CrossOver", dir.to_string_lossy())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clone::Policy;
    use crate::head::wine_log::trace_roots;

    #[test]
    fn the_roots_agree_with_the_clone_core_and_the_wine_log_rules() {
        for folder in [
            "/g/a b/Application Support/GameLib",
            "/g/x/../a//b/./c/",
            "/h/Library/Application Support/GameLib",
        ] {
            let paths = build_overlay_paths(Path::new(folder)).expect("an absolute folder");
            let app = paths
                .root
                .parent()
                .and_then(Path::parent)
                .expect("the root sits two levels under the app folder");
            assert_eq!(
                Policy::Overlay.runners_root(app).as_deref(),
                Some(paths.runners_root.to_string_lossy().as_ref()),
                "{folder}: the clone core's runners root"
            );
            let [_, overlay_trace] = trace_roots(app);
            assert_eq!(paths.trace_root, overlay_trace, "{folder}: the trace root");
        }
    }

    #[test]
    fn a_relative_or_control_character_folder_has_no_layout() {
        for bad in ["", "g/a", "./g", "/g/a\u{1}b", "/g/a\nb", "C:\\Users\\g"] {
            assert_eq!(build_overlay_paths(Path::new(bad)), None, "{bad:?}");
        }
        assert!(build_overlay_paths(Path::new("/g/a\u{7f}b")).is_some());
    }

    #[test]
    fn a_build_that_could_escape_has_no_runner_dir() {
        let paths = build_overlay_paths(Path::new("/g")).expect("absolute");
        for bad in ["../x", "..", "a/b", "", "1.2", "26.3.0.39832\n"] {
            assert_eq!(paths.runner_dir(bad), None, "{bad:?}");
            assert_eq!(paths.runner_cx_root(bad), None, "{bad:?}");
        }
        assert_eq!(
            paths.runner_cx_root("26.3.0.39832"),
            Some(PathBuf::from(
                "/g/steam-bridge/overlay/runners/crossover-26.3.0.39832/CrossOver"
            ))
        );
    }
}
