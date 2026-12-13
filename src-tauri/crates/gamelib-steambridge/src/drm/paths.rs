//! The DRM mode's on-disk layout (`drmPaths.ts`, Phase 97.1-03).
//!
//! Every directory sits under `<appFolder>/steam-bridge/drm/`: the Valve client cache (`valve-client/<manifest version>`),
//! the runner clones (`runners/crossover-<build>`, keyed by the CrossOver `CFBundleVersion`, so a CrossOver update makes a
//! new clone path), the lsteamclient component (`component/steamclient-layer-cx<build>`) and the per-launch traces
//! (`trace/<appId>-<launchId>.log`).
//!
//! Held to the `drm_pure` goldens recorded from the TypeScript. Each getter answers `None` rather than a path for input
//! that fails its pattern (T-56-04-01): every pattern admits digits and dots only, so a joined path can never leave its
//! root and the TypeScript's `contained` check has nothing left to refuse here.
//!
//! The paths are POSIX text, resolved lexically as `path.join` does (repeated slashes, `.` and `..` collapse), whatever
//! platform runs this: the DRM mode is macOS-only, and a Windows-style app folder is not absolute here, as it was not in
//! the TypeScript on macOS.

use std::path::{Path, PathBuf};

use super::mode::{digits, is_crossover_build};

/// A DRM layout's roots, and the getters for the directories beneath them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmPaths {
    /// `<appFolder>/steam-bridge/drm`.
    pub root: PathBuf,
    /// `<root>/valve-client`.
    pub valve_client_root: PathBuf,
    /// `<root>/runners`.
    pub runners_root: PathBuf,
    /// `<root>/component`.
    pub component_root: PathBuf,
    /// `<root>/trace`.
    pub trace_root: PathBuf,
}

/// `path.join` over an absolute POSIX base: the segments joined by `/`, then resolved lexically.
pub(crate) fn join_normalised(base: &str, segments: &[&str]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in std::iter::once(base)
        .chain(segments.iter().copied())
        .flat_map(|s| s.split('/'))
    {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

/// `buildDrmPaths`: the layout under `app_folder`. `None` for a folder that is empty, not absolute, or holds a control
/// character below U+0020 (U+007F is allowed, as the TypeScript allowed it). The folder holds `Application Support` on
/// macOS, so a space is never a reason to refuse.
pub fn build_drm_paths(app_folder: &Path) -> Option<DrmPaths> {
    let folder = app_folder.to_string_lossy();
    if folder.is_empty() || !folder.starts_with('/') || folder.chars().any(|c| c < '\u{20}') {
        return None;
    }
    let root = join_normalised(&folder, &["steam-bridge", "drm"]);
    let under = |name: &str| PathBuf::from(format!("{}/{name}", root.trim_end_matches('/')));
    Some(DrmPaths {
        valve_client_root: under("valve-client"),
        runners_root: under("runners"),
        component_root: under("component"),
        trace_root: under("trace"),
        root: PathBuf::from(root),
    })
}

/// `<dir>/<name>`, joined with `/` whatever the platform: the layout is POSIX text (see the module doc).
fn child(dir: &Path, name: &str) -> PathBuf {
    PathBuf::from(format!("{}/{name}", dir.to_string_lossy()))
}

impl DrmPaths {
    /// `valveClientDir`: `<valve-client>/<manifestVersion>` for one to twenty digits.
    pub fn valve_client_dir(&self, manifest_version: &str) -> Option<PathBuf> {
        digits(manifest_version, 20).then(|| child(&self.valve_client_root, manifest_version))
    }

    /// `runnerDir`: `<runners>/crossover-<build>` for a CrossOver build.
    pub fn runner_dir(&self, crossover_build: &str) -> Option<PathBuf> {
        is_crossover_build(crossover_build)
            .then(|| child(&self.runners_root, &format!("crossover-{crossover_build}")))
    }

    /// `runnerAppPath`: the clone's `CrossOver` folder, `<runners>/crossover-<build>/CrossOver`.
    pub fn runner_app_path(&self, crossover_build: &str) -> Option<PathBuf> {
        self.runner_dir(crossover_build)
            .map(|dir| child(&dir, "CrossOver"))
    }

    /// `componentDir`: `<component>/<componentId>` for an id `steamclient-layer-cx<build>`.
    pub fn component_dir(&self, component_id: &str) -> Option<PathBuf> {
        let build = component_id.strip_prefix("steamclient-layer-cx")?;
        is_crossover_build(build).then(|| child(&self.component_root, component_id))
    }

    /// `traceFile`: `<trace>/<appId>-<launchId>.log` for an app id of one to ten digits and a launch id of one to sixteen.
    pub fn trace_file(&self, app_id: &str, launch_id: &str) -> Option<PathBuf> {
        (digits(app_id, 10) && digits(launch_id, 16))
            .then(|| child(&self.trace_root, &format!("{app_id}-{launch_id}.log")))
    }
}

/// `steamclientLayerComponentId`: the release-asset id (`steamclient-layer-cx<build>`) of the component built for one
/// allowlisted CrossOver build, or `None` for a string that is not a build.
pub fn steamclient_layer_component_id(crossover_build: &str) -> Option<String> {
    is_crossover_build(crossover_build).then(|| format!("steamclient-layer-cx{crossover_build}"))
}

/// `newDrmLaunchId`: the `<launch>` token of a trace file's name, the launch's start in milliseconds. A negative or
/// non-finite time is `0` in the TypeScript; a `u64` has neither, and a caller that converts from a float saturates to
/// the same `0`.
pub fn new_drm_launch_id(now_ms: u64) -> String {
    now_ms.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::head::wine_log::trace_roots;

    #[test]
    fn the_trace_root_is_the_one_the_wine_log_rules_use() {
        for folder in ["/g/a b/Application Support/GameLib", "/g/x/../a//b/./c/"] {
            let paths = build_drm_paths(Path::new(folder)).expect("an absolute folder");
            let [root, _] = trace_roots(paths.root.parent().unwrap().parent().unwrap());
            assert_eq!(paths.trace_root, root, "{folder}");
        }
    }

    #[test]
    fn the_folder_is_resolved_lexically() {
        let paths = build_drm_paths(Path::new("/g/x/../a//b/./c/")).expect("absolute");
        assert_eq!(paths.root, Path::new("/g/a/b/c/steam-bridge/drm"));
        assert_eq!(
            build_drm_paths(Path::new("/")).expect("the root").root,
            Path::new("/steam-bridge/drm")
        );
    }

    #[test]
    fn a_relative_or_control_character_folder_has_no_layout() {
        for bad in ["", "g/a", "./g", "/g/\u{1}a", "/g/a\nb"] {
            assert_eq!(build_drm_paths(Path::new(bad)), None, "{bad:?}");
        }
        assert!(build_drm_paths(Path::new("/g/a\u{7f}b")).is_some());
    }

    #[test]
    fn a_pattern_that_does_not_match_gets_no_path() {
        let paths = build_drm_paths(Path::new("/g")).expect("absolute");
        assert_eq!(
            paths.valve_client_dir("1761084000"),
            Some(PathBuf::from("/g/steam-bridge/drm/valve-client/1761084000"))
        );
        assert_eq!(paths.valve_client_dir("../x"), None);
        assert_eq!(paths.valve_client_dir("1\n"), None);
        assert_eq!(paths.runner_dir("26.3"), None);
        assert_eq!(paths.component_dir("steamclient-layer-cx"), None);
        assert_eq!(paths.trace_file("1", "12345678901234567"), None);
        assert_eq!(
            steamclient_layer_component_id("26.3.0.39832").as_deref(),
            Some("steamclient-layer-cx26.3.0.39832")
        );
        assert_eq!(new_drm_launch_id(0), "0");
    }
}
