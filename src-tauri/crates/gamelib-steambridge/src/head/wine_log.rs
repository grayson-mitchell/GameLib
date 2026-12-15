//! The bridge's per-launch wine-log paths (97-05, D-11).
//!
//! Rust builds the DRM and the overlay arm's wine-log path itself, and the launch op refuses any other: a log is only ever
//! created under one of the two GameLib trace roots, in one of two name shapes. The roots and shapes are the TypeScript
//! head's (`drm/drmPaths.ts` `traceRoot`, `gameDrmLaunch.ts` `drmWineLogPathFor`, `overlay/overlayPaths.ts` `traceRoot`,
//! `overlay/overlayWineLog.ts` `openOverlayWineLog`):
//!
//! | arm     | root                                   | name                                  |
//! |---------|----------------------------------------|---------------------------------------|
//! | DRM     | `<appFolder>/steam-bridge/drm/trace`     | `<appId>-<digits>.wine.log`           |
//! | overlay | `<appFolder>/steam-bridge/overlay/trace` | `<appId>-<digits>.overlay.wine.log`   |
//!
//! `<appId>` is one to ten digits and `<digits>` one to sixteen (a launch stamp in milliseconds). The TCP-plain arm has no
//! wine log. This module only decides paths; the open is `BoundedWineLog`'s (`O_NOFOLLOW`, an fstat regular-file check).

use std::path::{Path, PathBuf};

/// The trace root's components under the app folder, for the DRM arm.
const DRM_TRACE: [&str; 3] = ["steam-bridge", "drm", "trace"];
/// The trace root's components under the app folder, for the overlay arm.
const OVERLAY_TRACE: [&str; 3] = ["steam-bridge", "overlay", "trace"];
/// The most digits of a Steam appId.
const APP_ID_DIGITS_MAX: usize = 10;
/// The most digits of a launch stamp (`overlayWineLog.ts` accepts `[0-9]{1,16}`).
const STAMP_DIGITS_MAX: usize = 16;

/// One name shape: the suffix after `<appId>-<digits>`.
#[derive(Clone, Copy)]
enum Shape {
    Drm,
    Overlay,
}

impl Shape {
    fn suffix(self) -> &'static str {
        match self {
            Shape::Drm => ".wine.log",
            Shape::Overlay => ".overlay.wine.log",
        }
    }

    fn components(self) -> [&'static str; 3] {
        match self {
            Shape::Drm => DRM_TRACE,
            Shape::Overlay => OVERLAY_TRACE,
        }
    }
}

fn root_under(base: &Path, shape: Shape) -> PathBuf {
    shape
        .components()
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

fn all_digits(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// `true` when `name` is `<appId>-<digits><suffix of shape>`.
fn name_matches(name: &str, shape: Shape) -> bool {
    let Some(stem) = name.strip_suffix(shape.suffix()) else {
        return false;
    };
    let Some((app_id, stamp)) = stem.split_once('-') else {
        return false;
    };
    all_digits(app_id, APP_ID_DIGITS_MAX) && all_digits(stamp, STAMP_DIGITS_MAX)
}

/// The two trace roots under `app_folder`: the DRM root, then the overlay root.
pub fn trace_roots(app_folder: &Path) -> [PathBuf; 2] {
    [
        root_under(app_folder, Shape::Drm),
        root_under(app_folder, Shape::Overlay),
    ]
}

fn built_path(app_folder: &Path, app_id: &str, stamp_ms: u64, shape: Shape) -> Option<PathBuf> {
    if !all_digits(app_id, APP_ID_DIGITS_MAX) {
        return None;
    }
    Some(root_under(app_folder, shape).join(format!("{app_id}-{stamp_ms}{}", shape.suffix())))
}

/// The DRM arm's wine log for `app_id` stamped `stamp_ms`: `<appFolder>/steam-bridge/drm/trace/<appId>-<stamp>.wine.log`.
/// `None` for an appId that is not one to ten digits.
pub fn drm_wine_log_path(app_folder: &Path, app_id: &str, stamp_ms: u64) -> Option<PathBuf> {
    built_path(app_folder, app_id, stamp_ms, Shape::Drm)
}

/// The overlay arm's wine log for `app_id` stamped `now_ms`:
/// `<appFolder>/steam-bridge/overlay/trace/<appId>-<stamp>.overlay.wine.log`. `None` for an appId that is not one to
/// ten digits.
pub fn overlay_wine_log_path(app_folder: &Path, app_id: &str, now_ms: u64) -> Option<PathBuf> {
    built_path(app_folder, app_id, now_ms, Shape::Overlay)
}

/// `true` when `path` is a wine log the launch op may open: absolute, directly inside one of the two trace roots (the
/// path's parent, canonicalised, equals the root the canonical app folder gives, so a link anywhere along the root's own
/// path, or a parent that is not the root, fails) and named in that root's shape. A root or app folder that does not exist
/// answers `false`: the head creates the root before it hands the path over. The final component is not resolved here:
/// whatever sits at the name is the open's to refuse (`O_NOFOLLOW`).
pub fn is_confined_wine_log(app_folder: &Path, path: &Path) -> bool {
    if !app_folder.is_absolute() || !path.is_absolute() {
        return false;
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return false;
    };
    let (Ok(app), Ok(parent)) = (app_folder.canonicalize(), parent.canonicalize()) else {
        return false;
    };
    [Shape::Drm, Shape::Overlay]
        .into_iter()
        .any(|shape| name_matches(name, shape) && parent == root_under(&app, shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app folder with both trace roots made.
    fn app_folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a temp dir");
        for root in trace_roots(dir.path()) {
            std::fs::create_dir_all(root).expect("a trace root");
        }
        dir
    }

    #[test]
    fn the_builders_answer_the_two_trace_shapes_and_refuse_a_non_numeric_app_id() {
        let app = Path::new("/app");
        assert_eq!(
            overlay_wine_log_path(app, "206060", 1_700_000_000_000),
            Some(PathBuf::from(
                "/app/steam-bridge/overlay/trace/206060-1700000000000.overlay.wine.log"
            ))
        );
        assert_eq!(
            drm_wine_log_path(app, "206060", 1_700_000_000_000),
            Some(PathBuf::from(
                "/app/steam-bridge/drm/trace/206060-1700000000000.wine.log"
            ))
        );
        for bad in ["", "abc", "12a", "../1", "12345678901", "1-2"] {
            assert_eq!(drm_wine_log_path(app, bad, 1), None, "{bad:?}");
            assert_eq!(overlay_wine_log_path(app, bad, 1), None, "{bad:?}");
        }
    }

    #[test]
    fn a_built_path_is_confined_once_its_root_exists_and_is_opened_and_appended_to() {
        let dir = app_folder();
        for path in [
            drm_wine_log_path(dir.path(), "206060", 1_700_000_000_000).unwrap(),
            overlay_wine_log_path(dir.path(), "206060", 1_700_000_000_000).unwrap(),
        ] {
            assert!(is_confined_wine_log(dir.path(), &path), "{path:?}");
            let mut log =
                crate::prod::BoundedWineLog::open(&path).expect("the confined path opens");
            log.append("line one\n");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "line one\n");
        }
    }

    #[test]
    fn a_root_that_does_not_exist_is_not_confined() {
        let dir = tempfile::tempdir().unwrap();
        let path = drm_wine_log_path(dir.path(), "1", 2).unwrap();
        assert!(!is_confined_wine_log(dir.path(), &path));
    }

    #[test]
    fn a_path_outside_both_roots_a_wrong_name_and_the_other_arms_shape_are_refused() {
        let dir = app_folder();
        let [drm, overlay] = trace_roots(dir.path());
        let outside = dir.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        let refused = [
            // Outside both roots, in a correct name.
            outside.join("1-2.wine.log"),
            dir.path().join("1-2.wine.log"),
            // Wrong shapes under a root.
            drm.join("1-2.log"),
            drm.join("1-2.wine.log.bak"),
            drm.join("x-2.wine.log"),
            drm.join("1-x.wine.log"),
            drm.join("12345678901-2.wine.log"),
            drm.join("1-12345678901234567.wine.log"),
            drm.join("-2.wine.log"),
            drm.join("1-.wine.log"),
            overlay.join("1-2.wine.log"),
            // The DRM shape under the overlay root and the overlay shape under the DRM root.
            drm.join("1-2.overlay.wine.log"),
            // A deeper or relative path.
            drm.join("sub").join("1-2.wine.log"),
            PathBuf::from("1-2.wine.log"),
            PathBuf::from("steam-bridge/drm/trace/1-2.wine.log"),
        ];
        for path in refused {
            assert!(!is_confined_wine_log(dir.path(), &path), "{path:?}");
        }
        // And a good name under its own root is accepted.
        assert!(is_confined_wine_log(dir.path(), &drm.join("1-2.wine.log")));
        assert!(is_confined_wine_log(
            dir.path(),
            &overlay.join("1-2.overlay.wine.log")
        ));
        // A relative or empty app folder confines nothing.
        assert!(!is_confined_wine_log(
            Path::new(""),
            &drm.join("1-2.wine.log")
        ));
        assert!(!is_confined_wine_log(
            Path::new("rel"),
            &drm.join("1-2.wine.log")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_root_reached_through_a_link_that_leaves_the_app_folder_is_not_confined() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let away = dir.path().join("away");
        std::fs::create_dir_all(away.join("drm").join("trace")).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        // `steam-bridge` is a link to a folder outside the app folder: the root's name is right, its place is not.
        std::os::unix::fs::symlink(&away, app.join("steam-bridge")).unwrap();
        let path = app
            .join("steam-bridge")
            .join("drm")
            .join("trace")
            .join("1-2.wine.log");
        assert!(!is_confined_wine_log(&app, &path));
    }
}
