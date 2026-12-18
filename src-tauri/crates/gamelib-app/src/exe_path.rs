//! Finding an executable on `PATH` (98.1-17, `hasExecutable`): the port of `findExecutableOnPath`
//! (`backend/utils/os/path`). A pure scan of the environment it is handed; no child process.

use std::path::{Path, PathBuf};

/// The host's lookup rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Posix,
}

/// The first executable named `executable`, or `None`. An absolute name is checked directly; any other is tried in each
/// `PATH` directory in order. The Windows rules search `cwd` first and, for a name with no extension, try each `PATHEXT`
/// extension instead of the bare name.
pub fn find_executable_on_path(
    executable: &str,
    env: &[(String, String)],
    platform: Platform,
    cwd: &Path,
) -> Option<PathBuf> {
    let windows = platform == Platform::Windows;
    let names: Vec<String> = if windows && !has_extension(executable) {
        env_value(env, "pathext")
            .unwrap_or(".COM;.EXE;.BAT;.CMD")
            .split(';')
            .filter(|extension| !extension.is_empty())
            .map(|extension| format!("{executable}{extension}"))
            .collect()
    } else {
        vec![executable.to_string()]
    };

    if Path::new(executable).is_absolute() {
        return names
            .iter()
            .map(PathBuf::from)
            .find(|path| is_executable_file(path, platform));
    }

    let separator = if windows { ';' } else { ':' };
    let listed = env_value(env, "path")
        .unwrap_or_default()
        .split(separator)
        .filter(|dir| !dir.is_empty())
        .map(Path::new);
    windows
        .then_some(cwd)
        .into_iter()
        .chain(listed)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| is_executable_file(path, platform))
}

/// The value of the variable `key` (lower case): that spelling first, else any other case of it (`PATH`, `Path`).
fn env_value<'e>(env: &'e [(String, String)], key: &str) -> Option<&'e str> {
    env.iter()
        .find(|(name, _)| name == key)
        .or_else(|| env.iter().find(|(name, _)| name.to_lowercase() == key))
        .map(|(_, value)| value.as_str())
}

/// Whether the name ends in a `.` followed by at least one character, none of them a separator.
fn has_extension(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| !extension.is_empty() && !extension.contains(['\\', '/']))
}

/// A regular file (a link is followed) that, under the Posix rules, the kernel says this user may execute.
fn is_executable_file(path: &Path, platform: Platform) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
        && (platform == Platform::Windows || may_execute(path))
}

#[cfg(unix)]
fn may_execute(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;

    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a NUL-terminated string that lives across the call, which only reads it.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}

/// A host with no execute permission to ask about.
#[cfg(not(unix))]
fn may_execute(_path: &Path) -> bool {
    true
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
