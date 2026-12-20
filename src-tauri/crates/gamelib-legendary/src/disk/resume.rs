//! Legendary records the files of an interrupted download in `<config_dir>/tmp/<appName>.resume`. A cancel that
//! deletes the install folder must delete it too, or a later install of the title starts from a resume file whose
//! files are gone (todo 2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file, quick 261220-gsq).

use std::path::PathBuf;

use crate::ctx::LegendaryPaths;

/// The resume file of `app_name`.
pub fn resume_file(_paths: &LegendaryPaths, _app_name: &str) -> Option<PathBuf> {
    None
}

/// Deletes the resume file of `app_name`.
pub fn remove_resume_file(_paths: &LegendaryPaths, _app_name: &str) -> Result<bool, String> {
    Ok(false)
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
}
