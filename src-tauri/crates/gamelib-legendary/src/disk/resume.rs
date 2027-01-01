//! Legendary's leftovers of a run, in `<config_dir>/tmp`, which GameLib removes where they would mislead the next one.
//!
//! - `<appName>.resume` records the files of an interrupted download. A cancel that deletes the install folder must
//!   delete it too, or a later install of the title starts from a resume file whose files are gone (todo
//!   2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file, quick 261220-gsq). `<appName>.resume.partial`
//!   beside it is the patched legendary's (`meta/legendary/`): what is there of the half-written files. It goes with it.
//! - `<appName>.repair` lists the files a repair (`repair`, and `update --repair-and-update`) found or made right. With
//!   it there legendary hashes nothing, so a Verify removes it first, and so does a failed run that legendary recorded
//!   (quick 261228-8i2).

use std::path::PathBuf;

use gamelib_log::Level;

use crate::ctx::{LegendaryCtx, LegendaryPaths};

/// legendary's own `get_tmp_path()` + `<app>.<kind>` layout. `None` when the app name is empty or would leave `tmp`
/// (T-91-27).
fn tmp_file(paths: &LegendaryPaths, app_name: &str, kind: &str) -> Option<PathBuf> {
    if app_name.is_empty() || !super::is_safe_app_name(app_name) {
        return None;
    }
    Some(
        paths
            .config_dir
            .join("tmp")
            .join(format!("{app_name}.{kind}")),
    )
}

/// The resume file of `app_name`.
pub fn resume_file(paths: &LegendaryPaths, app_name: &str) -> Option<PathBuf> {
    tmp_file(paths, app_name, "resume")
}

/// What is there of the half-written files of `app_name`, which GameLib's patched legendary keeps beside the resume file.
fn half_written_file(paths: &LegendaryPaths, app_name: &str) -> Option<PathBuf> {
    tmp_file(paths, app_name, "resume.partial")
}

/// The list of checked files a repair of `app_name` keeps.
pub fn repair_file(paths: &LegendaryPaths, app_name: &str) -> Option<PathBuf> {
    tmp_file(paths, app_name, "repair")
}

/// Deletes one leftover: `Ok(false)` when there is none. An error is a fixed category, never the OS message or a path,
/// and the caller logs it.
fn remove(file: Option<PathBuf>) -> Result<bool, String> {
    let Some(file) = file else {
        return Err("unsafe-app-name".to_owned());
    };
    match std::fs::remove_file(file) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.kind().to_string()),
    }
}

/// Deletes the resume file of `app_name` and the one of its half-written files: `Ok(false)` when there is neither. Both
/// are tried, and the first error is the answer. See [`remove`] for the error.
pub fn remove_resume_file(paths: &LegendaryPaths, app_name: &str) -> Result<bool, String> {
    let list = remove(resume_file(paths, app_name));
    let half_written = remove(half_written_file(paths, app_name));
    Ok(list? | half_written?)
}

/// Deletes the repair file of `app_name`: `Ok(false)` when there is none. See [`remove`] for the error. The caller holds
/// legendary's lock, as another legendary run may be using the list.
pub fn remove_repair_file(paths: &LegendaryPaths, app_name: &str) -> Result<bool, String> {
    remove(repair_file(paths, app_name))
}

/// [`remove_repair_file`] for a flow that goes on either way: a failure is one warning.
pub(crate) fn remove_repair_file_or_warn(ctx: &LegendaryCtx, app_name: &str) {
    if let Err(category) = remove_repair_file(&ctx.paths, app_name) {
        ctx.log(
            Level::Warning,
            &format!("Could not remove legendary's repair file for {app_name} ({category})"),
        );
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
    fn removing_takes_the_half_written_files_too_with_or_without_a_resume_file() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        let tmp = paths.config_dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        for names in [
            &["app.resume", "app.resume.partial"][..],
            &["app.resume.partial"],
        ] {
            for name in names {
                std::fs::write(tmp.join(name), b"x").unwrap();
            }
            std::fs::write(tmp.join("other.resume.partial"), b"x").unwrap();
            assert_eq!(remove_resume_file(&paths, "app"), Ok(true));
            for name in names {
                assert!(!tmp.join(name).exists(), "{name}");
            }
            assert!(tmp.join("other.resume.partial").exists());
            assert_eq!(remove_resume_file(&paths, "app"), Ok(false));
        }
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

    #[test]
    fn removing_the_repair_file_takes_the_apps_own_and_no_other() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        let tmp = paths.config_dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        for name in ["app.repair", "app.resume", "other.repair"] {
            std::fs::write(tmp.join(name), b"x").unwrap();
        }
        assert_eq!(remove_repair_file(&paths, "app"), Ok(true));
        assert!(!tmp.join("app.repair").exists());
        assert!(tmp.join("app.resume").exists());
        assert!(tmp.join("other.repair").exists());
        assert_eq!(remove_repair_file(&paths, "app"), Ok(false));
        for name in ["", "../x", "a/b", "a\\b", "a\0b"] {
            assert_eq!(
                remove_repair_file(&paths, name),
                Err("unsafe-app-name".to_owned()),
                "{name:?}"
            );
        }
    }
}
