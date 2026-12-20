//! Legendary records the files of an interrupted download in `<config_dir>/tmp/<appName>.resume`. A cancel that
//! deletes the install folder must delete it too, or a later install of the title starts from a resume file whose
//! files are gone (todo 2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file, quick 261220-gsq).

use std::path::PathBuf;

use crate::ctx::LegendaryPaths;

/// The resume file of `app_name`, legendary's own `get_tmp_path()` + `<app>.resume` layout. `None` when the app
/// name is empty or would leave `tmp` (T-91-27).
pub fn resume_file(paths: &LegendaryPaths, app_name: &str) -> Option<PathBuf> {
    if app_name.is_empty() || !super::is_safe_app_name(app_name) {
        return None;
    }
    Some(
        paths
            .config_dir
            .join("tmp")
            .join(format!("{app_name}.resume")),
    )
}

/// Deletes the resume file of `app_name`: `Ok(false)` when there is none. An error is a fixed category, never the
/// OS message or a path, and the caller logs it.
pub fn remove_resume_file(paths: &LegendaryPaths, app_name: &str) -> Result<bool, String> {
    let Some(file) = resume_file(paths, app_name) else {
        return Err("unsafe-app-name".to_owned());
    };
    match std::fs::remove_file(file) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.kind().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn paths(root: &Path) -> LegendaryPaths {
        LegendaryPaths::derive(root, &root.join("tools"), None)
    }

    #[test]
    fn the_resume_file_is_the_apps_name_under_tmp() {
        let root = tempfile::tempdir().unwrap();
        let expected = root
            .path()
            .join("legendaryConfig")
            .join("legendary")
            .join("tmp")
            .join("app.resume");
        assert_eq!(resume_file(&paths(root.path()), "app"), Some(expected));
    }

    #[test]
    fn removing_takes_the_apps_resume_file_and_no_other() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        let tmp = paths.config_dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("app.resume"), b"x").unwrap();
        std::fs::write(tmp.join("other.resume"), b"x").unwrap();
        assert_eq!(remove_resume_file(&paths, "app"), Ok(true));
        assert!(!tmp.join("app.resume").exists());
        assert!(tmp.join("other.resume").exists());
    }

    #[test]
    fn an_absent_resume_file_is_not_an_error() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(remove_resume_file(&paths(root.path()), "app"), Ok(false));
    }

    #[test]
    fn an_unsafe_app_name_names_no_file_and_removes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        std::fs::create_dir_all(paths.config_dir.join("tmp")).unwrap();
        // Where `tmp/../x.resume` would land.
        let sentinel = paths.config_dir.join("x.resume");
        std::fs::write(&sentinel, b"x").unwrap();
        for name in ["", "../x", "a/b", "a\\b", "a\0b"] {
            assert_eq!(resume_file(&paths, name), None, "{name:?}");
            assert_eq!(
                remove_resume_file(&paths, name),
                Err("unsafe-app-name".to_owned()),
                "{name:?}"
            );
        }
        assert!(sentinel.exists());
    }

    #[test]
    fn a_removal_that_fails_answers_a_fixed_category_without_a_path() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        let directory = paths.config_dir.join("tmp").join("app.resume");
        std::fs::create_dir_all(&directory).unwrap();
        let category = remove_resume_file(&paths, "app").unwrap_err();
        assert!(!category.is_empty());
        assert!(!category.contains(&*root.path().to_string_lossy()));
        assert!(directory.is_dir());
    }
}
