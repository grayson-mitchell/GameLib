//! Finding an executable on `PATH` (98.1-17, `hasExecutable`): the port of `findExecutableOnPath`
//! (`backend/utils/os/path`). A pure scan of the environment it is handed; no child process.

use std::path::{Path, PathBuf};

/// The host's lookup rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Posix,
}

/// The first executable named `executable`, or `None`.
pub fn find_executable_on_path(
    _executable: &str,
    _env: &[(String, String)],
    _platform: Platform,
    _cwd: &Path,
) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{find_executable_on_path, Platform};

    /// A temporary directory, removed on drop.
    struct Dir(PathBuf);

    impl Dir {
        fn new(label: &str) -> Dir {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "gamelib-exe-path-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Dir(path)
        }

        /// A file in this directory, executable or not.
        fn file(&self, name: &str, executable: bool) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = if executable { 0o755 } else { 0o644 };
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            #[cfg(not(unix))]
            let _ = executable;
            path
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn text(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    /// A directory no lookup finds anything in.
    fn nowhere() -> &'static Path {
        Path::new("/gamelib-no-such-directory")
    }

    #[cfg(unix)]
    #[test]
    fn a_posix_lookup_takes_the_first_executable_in_path_order() {
        let (first, second, third) = (Dir::new("a"), Dir::new("b"), Dir::new("c"));
        first.file("tool", false);
        std::fs::create_dir(second.0.join("tool")).unwrap();
        let wanted = third.file("tool", true);
        let later = Dir::new("d");
        later.file("tool", true);
        let path = format!(
            "{}::{}:{}:{}",
            text(&first.0),
            text(&second.0),
            text(&third.0),
            text(&later.0)
        );
        // A file without an execute bit and a directory of the name are passed over; the key's case does not matter.
        let found = find_executable_on_path(
            "tool",
            &env(&[("PATH", path.as_str())]),
            Platform::Posix,
            nowhere(),
        );
        assert_eq!(found, Some(wanted));
    }

    #[cfg(unix)]
    #[test]
    fn a_posix_lookup_skips_the_working_directory_and_expands_no_extension() {
        let cwd = Dir::new("cwd");
        cwd.file("tool", true);
        let dir = Dir::new("path");
        dir.file("tool.EXE", true);
        let found = find_executable_on_path(
            "tool",
            &env(&[("PATH", text(&dir.0)), ("PATHEXT", ".EXE")]),
            Platform::Posix,
            &cwd.0,
        );
        assert_eq!(found, None);
    }

    #[test]
    fn a_lookup_with_no_path_answers_none() {
        let cwd = Dir::new("cwd");
        cwd.file("tool", true);
        for vars in [env(&[]), env(&[("PATH", "")]), env(&[("HOME", "/h")])] {
            assert_eq!(
                find_executable_on_path("tool", &vars, Platform::Posix, &cwd.0),
                None
            );
        }
    }

    #[test]
    fn a_windows_lookup_searches_the_working_directory_first() {
        let cwd = Dir::new("cwd");
        let here = cwd.file("tool.exe", true);
        let dir = Dir::new("path");
        dir.file("tool.exe", true);
        let vars = env(&[("Path", text(&dir.0)), ("PathExt", ".exe")]);
        assert_eq!(
            find_executable_on_path("tool", &vars, Platform::Windows, &cwd.0),
            Some(here)
        );
    }

    #[test]
    fn a_windows_name_with_no_extension_is_tried_with_each_of_pathext() {
        let dir = Dir::new("path");
        dir.file("tool", true);
        let wanted = dir.file("tool.cmd", true);
        let path = format!("/gamelib-no-such-directory;{}", text(&dir.0));
        let find = |name: &str, pathext: Option<&str>| {
            let mut vars = env(&[("PATH", path.as_str())]);
            if let Some(pathext) = pathext {
                vars.extend(env(&[("PATHEXT", pathext)]));
            }
            find_executable_on_path(name, &vars, Platform::Windows, nowhere())
        };
        // The bare name is not tried; the extensions are, in their order.
        assert_eq!(find("tool", Some(".exe;;.cmd")), Some(wanted.clone()));
        assert_eq!(find("tool", Some("")), None);
        // A name that has an extension is taken as it is.
        assert_eq!(find("tool.cmd", Some(".exe")), Some(wanted));
        assert_eq!(find("tool.exe", Some(".cmd")), None);
    }

    #[test]
    fn an_absolute_name_is_checked_directly_and_searches_nothing() {
        let dir = Dir::new("abs");
        let tool = dir.file("tool", true);
        assert_eq!(
            find_executable_on_path(text(&tool), &env(&[]), Platform::Posix, nowhere()),
            Some(tool.clone())
        );
        assert_eq!(
            find_executable_on_path(
                text(&dir.0.join("missing")),
                &env(&[("PATH", text(&dir.0))]),
                Platform::Posix,
                &dir.0
            ),
            None
        );
        // On Windows the absolute name is expanded the same way.
        let exe = dir.file("app.exe", true);
        assert_eq!(
            find_executable_on_path(
                text(&dir.0.join("app")),
                &env(&[("PATHEXT", ".exe")]),
                Platform::Windows,
                nowhere()
            ),
            Some(exe)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_posix_absolute_name_that_cannot_be_executed_answers_none() {
        let dir = Dir::new("abs");
        let file = dir.file("tool", false);
        assert_eq!(
            find_executable_on_path(text(&file), &env(&[]), Platform::Posix, nowhere()),
            None
        );
    }
}
