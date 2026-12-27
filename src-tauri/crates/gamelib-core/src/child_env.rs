//! The environment a child process of GameLib is given, cleaned of what an AppImage put there.
//!
//! The rule: a program GameLib starts (a helper, a game, a system tool, the opener) must not see the
//! variables the AppImage's own launch scripts set for GameLib, and must see the user's own entries of
//! the list variables (`PATH`, `LD_LIBRARY_PATH`, `XDG_DATA_DIRS`, ...) unchanged. Epic and GOG sign-in
//! (a bundled `PYTHONHOME` breaks the system Python), `.tar.xz` unpacking, Windows games and a Steam
//! client started by GameLib all failed in the 0.15.6 AppImage because of it.
//!
//! What sets what, read from the extracted 0.15.6 AppImage (`AppRun` sources
//! `apprun-hooks/linuxdeploy-plugin-gtk.sh`, then runs `AppRun.wrapped`):
//!
//! | Set by | Variables | Form |
//! | --- | --- | --- |
//! | hook | `GTK_DATA_PREFIX`, `GTK_EXE_PREFIX`, `GTK_PATH`, `GTK_IM_MODULE_FILE`, `GDK_PIXBUF_MODULE_FILE`, `GIO_EXTRA_MODULES`, `GI_TYPELIB_PATH`, `GSETTINGS_SCHEMA_DIR`, `APPDIR` | a value under `$APPDIR` (sometimes `$APPDIR//usr`) |
//! | hook | `XDG_DATA_DIRS` | `$APPDIR/usr/share:/usr/share:<user>` |
//! | hook | `GTK_THEME`, `GDK_BACKEND=x11` | plain values, always overwritten |
//! | `AppRun.wrapped` | `PYTHONHOME` | `$APPDIR/usr/` |
//! | `AppRun.wrapped` | `PYTHONDONTWRITEBYTECODE=1` | plain value |
//! | `AppRun.wrapped` | `PATH`, `LD_LIBRARY_PATH`, `PYTHONPATH`, `XDG_DATA_DIRS`, `PERLLIB`, `GSETTINGS_SCHEMA_DIR`, `QT_PLUGIN_PATH`, `GST_PLUGIN_SYSTEM_PATH`, `GST_PLUGIN_SYSTEM_PATH_1_0` | `$APPDIR/...:` entries, then `<user>`; a trailing `:` when the user had none |
//! | AppImage runtime | `APPIMAGE`, `ARGV0`, `OWD` | plain values |
//!
//! Clean at the child, not in the process. Removing the variables at the top of `main` is rejected:
//! `WebKitWebProcess` in the image has the runpath `$ORIGIN` (its own folder), so it finds the bundled
//! libraries in `usr/lib` through `LD_LIBRARY_PATH`, and WebKit starts such processes at any time with
//! GameLib's environment. GTK and GIO read their module paths from it too, and the updater and the
//! shortcuts read `APPIMAGE`. So the process environment itself stays as it is, and every spawn calls
//! [`scrub`] (the `gamelib-proc` spawn functions do it themselves), and every copy of the process
//! environment that ends up in a child goes through [`vars_os`] or [`vars`].
//!
//! A relaunch (GameLib's own update, or a restart from the app) starts the new AppImage with the old
//! one's environment: its launch scripts put the new mount's entries in front of the old mount's. The
//! old version does the relaunch, so the new one must cope: entries of an older mount of the same
//! AppImage (`<folder>/.mount_<name><random>` beside `APPDIR`) are removed like its own.
//!
//! The working folder is cleaned with the environment: `AppRun` starts GameLib in `$APPDIR/usr`, and a child
//! that stays there (a Steam client's launch script) is left in a folder that is gone once GameLib closes. A
//! command with no working folder of its own starts in the user's home folder instead.
//!
//! GameLib adds two variables of its own here: the certificate paths the updater needs
//! ([`preset_certificate_env`]), set at the top of `main` in an AppImage run and kept from children. A relaunch inherits
//! them with their marker, so the new process keeps them from its children too.
//!
//! The module is std only and compiled on every OS; [`ChildEnv::current`] is inactive anywhere but
//! Linux, and on Linux outside an AppImage (`APPDIR` unset, empty, relative, `/`, or the running
//! executable not under it, as when GameLib is started from another AppImage's terminal).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Whether a command starts from GameLib's own environment or was cleared. std has no way to ask a
/// `Command` whether `env_clear` was called, so the caller says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvBase {
    /// The child inherits GameLib's environment (plus what was set on the command).
    Inherited,
    /// The command was cleared: it holds exactly what the caller set, and nothing is added.
    Cleared,
}

/// Variables the AppImage always overwrites with a plain value. They can never carry a user's value
/// into GameLib (the hook and the runtime assign them unconditionally), so while the AppImage is
/// active they are removed whole.
const PLAIN_VALUES: &[&str] = &[
    "GTK_THEME",
    "GDK_BACKEND",
    "PYTHONDONTWRITEBYTECODE",
    "APPIMAGE",
    "ARGV0",
    "OWD",
];

/// Names the certificate variables GameLib set itself, comma-separated, so that no child is given them.
const SET_CERT_ENV: &str = "GAMELIB_SET_CERT_ENV";

/// The certificate variables and, for each, where the distributions keep what it names.
const CERT_ENV: [(&str, &[&str]); 2] = [
    (
        "SSL_CERT_FILE",
        &[
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/etc/ssl/ca-bundle.pem",
            "/etc/ssl/cert.pem",
        ],
    ),
    ("SSL_CERT_DIR", &["/etc/ssl/certs", "/etc/pki/tls/certs"]),
];

/// What [`preset_certificate_env`] sets: each certificate variable that is not `set` and has a path that `exists`, then
/// the marker naming them. Empty when there is nothing to set, so an inherited marker is left as it is.
fn certificate_env(
    set: impl Fn(&str) -> bool,
    exists: impl Fn(&Path) -> bool,
) -> Vec<(&'static str, String)> {
    let mut found: Vec<(&'static str, String)> = CERT_ENV
        .iter()
        .filter(|(name, _)| !set(name))
        .filter_map(|(name, paths)| {
            let path = paths.iter().find(|path| exists(Path::new(path)))?;
            Some((*name, path.to_string()))
        })
        .collect();
    if !found.is_empty() {
        let names: Vec<&str> = found.iter().map(|(name, _)| *name).collect();
        found.push((SET_CERT_ENV, names.join(",")));
    }
    found
}

/// Sets the certificate variables of an AppImage run before the updater can. Its plugin sets whichever of them is unset at
/// its check, when many threads run, which `set_var` is not safe for, and to the Debian paths whether or not they exist.
/// What GameLib sets here is kept from every child. Call it first in `main`, before any thread. It does nothing outside an
/// AppImage, where GameLib never asks the update feed on Linux.
pub fn preset_certificate_env() {
    if !ChildEnv::current().is_active() {
        return;
    }
    for (name, value) in certificate_env(
        |name| std::env::var_os(name).is_some(),
        |path| path.exists(),
    ) {
        std::env::set_var(name, value);
    }
}

/// The cleaning of one process environment: which AppImage is active, the process's own variables and
/// the changes that make them clean (key to the new value, or to `None` for a removal).
#[derive(Clone, Debug, Default)]
pub struct ChildEnv {
    /// The components of `APPDIR`; `None` when no AppImage is active.
    appdir: Option<Vec<Vec<u8>>>,
    own: Vec<(OsString, OsString)>,
    changes: BTreeMap<OsString, Option<OsString>>,
    /// Where a command with no working folder of its own starts; `None` leaves it GameLib's.
    start_in: Option<PathBuf>,
}

impl ChildEnv {
    /// Built from the process's variables and its executable. Pure: reads nothing from the process.
    /// Active only when `APPDIR` is absolute, is not `/`, and `exe` lies under it (compared as given
    /// and canonicalized).
    pub fn from_parts<I>(vars: I, exe: Option<&Path>) -> ChildEnv
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        let own: Vec<(OsString, OsString)> = vars.into_iter().collect();
        let appdir = own
            .iter()
            .find(|(k, _)| k == "APPDIR")
            .map(|(_, v)| v.clone())
            .and_then(|v| active_appdir(&v, exe));
        let mut env = ChildEnv {
            appdir,
            own,
            changes: BTreeMap::new(),
            start_in: None,
        };
        env.compute_changes();
        env
    }

    /// Moves children out of the AppImage when `cwd`, the process's working folder, is inside it or cannot be
    /// read (its mount is gone): to `HOME` when that is a folder, else to `/`.
    fn with_cwd(mut self, cwd: Option<&Path>) -> ChildEnv {
        let Some(appdir) = &self.appdir else {
            return self;
        };
        if cwd.is_some_and(|dir| !is_appimage_entry(&os_bytes(dir.as_os_str()), appdir)) {
            return self;
        }
        let home = self
            .own
            .iter()
            .find(|(k, _)| k == "HOME")
            .map(|(_, v)| PathBuf::from(v))
            .filter(|dir| dir.is_absolute() && dir.is_dir());
        self.start_in = Some(home.unwrap_or_else(|| PathBuf::from("/")));
        self
    }

    /// The cleaning of this process: its variables and executable. Linux only; elsewhere inactive.
    /// Built per call and never cached, because GameLib sets variables of its own at start.
    pub fn current() -> ChildEnv {
        if cfg!(target_os = "linux") {
            ChildEnv::from_parts(std::env::vars_os(), std::env::current_exe().ok().as_deref())
                .with_cwd(std::env::current_dir().ok().as_deref())
        } else {
            ChildEnv {
                appdir: None,
                own: std::env::vars_os().collect(),
                changes: BTreeMap::new(),
                start_in: None,
            }
        }
    }

    /// Whether an AppImage is active, so something is cleaned.
    pub fn is_active(&self) -> bool {
        self.appdir.is_some()
    }

    fn compute_changes(&mut self) {
        let Some(appdir) = self.appdir.clone() else {
            return;
        };
        for (key, value) in &self.own {
            let key_bytes = os_bytes(key);
            if PLAIN_VALUES.iter().any(|n| n.as_bytes() == &*key_bytes) {
                self.changes.insert(key.clone(), None);
                continue;
            }
            let xdg = &*key_bytes == b"XDG_DATA_DIRS";
            match clean_list(&os_bytes(value), &appdir, xdg) {
                Cleaned::Unchanged => {}
                Cleaned::Removed => {
                    self.changes.insert(key.clone(), None);
                }
                Cleaned::Value(v) => {
                    self.changes.insert(key.clone(), Some(from_bytes(v)));
                }
            }
        }
        self.remove_own_certificate_env();
    }

    /// A child is given no certificate variable that GameLib set itself ([`preset_certificate_env`]).
    fn remove_own_certificate_env(&mut self) {
        let Some((marker, names)) = self.own.iter().find(|(k, _)| k == SET_CERT_ENV) else {
            return;
        };
        for name in names.to_string_lossy().split(',') {
            if CERT_ENV.iter().any(|(known, _)| *known == name) {
                self.changes.insert(name.into(), None);
            }
        }
        self.changes.insert(marker.clone(), None);
    }

    /// The process's variables with the changes applied (removals dropped, cleaned values in place).
    pub fn vars(&self) -> Vec<(OsString, OsString)> {
        self.own
            .iter()
            .filter_map(|(k, v)| match self.changes.get(k) {
                None => Some((k.clone(), v.clone())),
                Some(None) => None,
                Some(Some(new)) => Some((k.clone(), new.clone())),
            })
            .collect()
    }

    /// Cleans `cmd`. A value the caller set keeps everything but the AppImage's entries that also
    /// occur in the process's own value of the same variable (those are the AppImage's, copied in); a
    /// variable left with nothing is removed. A removal the caller asked for stays one. For
    /// [`EnvBase::Inherited`] every change whose key the caller did not touch is applied too; for
    /// [`EnvBase::Cleared`] nothing the caller did not set is added. For both, a command with no working
    /// folder of its own gets one outside the AppImage; one the caller set stays.
    pub fn apply(&self, cmd: &mut Command, base: EnvBase) {
        let Some(appdir) = &self.appdir else {
            return;
        };
        if let (Some(dir), None) = (&self.start_in, cmd.get_current_dir()) {
            cmd.current_dir(dir);
        }
        let set: Vec<(OsString, Option<OsString>)> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(OsStr::to_owned)))
            .collect();
        for (key, value) in &set {
            let Some(value) = value else { continue };
            let Some((_, own_value)) = self.own.iter().find(|(k, _)| k == key) else {
                continue;
            };
            let own_bytes = os_bytes(own_value);
            let own_entries: Vec<&[u8]> = own_bytes.split(|c| *c == b':').collect();
            let bytes = os_bytes(value);
            let entries: Vec<&[u8]> = bytes.split(|c| *c == b':').collect();
            let is_copied = |e: &&[u8]| is_appimage_entry(e, appdir) && own_entries.contains(e);
            if !entries.iter().any(is_copied) {
                continue;
            }
            let kept: Vec<&[u8]> = entries
                .into_iter()
                .filter(|e| !is_copied(e) && !e.is_empty())
                .collect();
            if kept.is_empty() {
                cmd.env_remove(key);
            } else {
                cmd.env(key, from_bytes(kept.join(&b':')));
            }
        }
        if base == EnvBase::Inherited {
            for (key, change) in &self.changes {
                if set.iter().any(|(k, _)| k == key) {
                    continue;
                }
                match change {
                    None => {
                        cmd.env_remove(key);
                    }
                    Some(value) => {
                        cmd.env(key, value);
                    }
                }
            }
        }
    }
}

/// Cleans `cmd` for this process. Call it directly before every spawn that does not go through
/// `gamelib-proc` (whose spawn functions do it themselves).
pub fn scrub(cmd: &mut Command, base: EnvBase) {
    ChildEnv::current().apply(cmd, base);
}

/// The process environment as a child should see it: [`std::env::vars_os`], cleaned.
pub fn vars_os() -> Vec<(OsString, OsString)> {
    ChildEnv::current().vars()
}

/// As [`vars_os`], as strings. A pair that is not valid UTF-8 is skipped (`std::env::vars` panics).
pub fn vars() -> Vec<(String, String)> {
    vars_os()
        .into_iter()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect()
}

enum Cleaned {
    Unchanged,
    Removed,
    Value(Vec<u8>),
}

/// The components of a path, tolerant of `//` and trailing slashes.
fn components(bytes: &[u8]) -> Vec<&[u8]> {
    bytes
        .split(|c| *c == b'/')
        .filter(|c| !c.is_empty())
        .collect()
}

/// What the AppImage runtime names a mount: this, up to six characters of the file's name, then
/// [`MOUNT_RANDOM`] random characters.
const MOUNT_PREFIX: &[u8] = b".mount_";
const MOUNT_RANDOM: usize = 6;

/// Whether `name` is another mount of the same AppImage: equal to `current` but for the random end.
fn is_sibling_mount(name: &[u8], current: &[u8]) -> bool {
    let Some(fixed) = current.len().checked_sub(MOUNT_RANDOM) else {
        return false;
    };
    fixed >= MOUNT_PREFIX.len()
        && current.starts_with(MOUNT_PREFIX)
        && name.len() == current.len()
        && name[..fixed] == current[..fixed]
}

/// Whether the list entry is an AppImage's: under `APPDIR`, or under an older mount of the same
/// AppImage beside it (inherited through a relaunch, see the module text).
fn is_appimage_entry(entry: &[u8], appdir: &[Vec<u8>]) -> bool {
    if is_under(entry, appdir) {
        return true;
    }
    let Some((current, folder)) = appdir.split_last() else {
        return false;
    };
    is_under(entry, folder)
        && components(entry)
            .get(folder.len())
            .is_some_and(|name| is_sibling_mount(name, current))
}

/// Whether the list entry is `APPDIR` or lies below it (whole components: `.mount_GameLiXY` is not
/// under `.mount_GameLiX`).
fn is_under(entry: &[u8], appdir: &[Vec<u8>]) -> bool {
    if entry.first() != Some(&b'/') {
        return false;
    }
    let parts = components(entry);
    parts.len() >= appdir.len() && parts.iter().zip(appdir).all(|(a, b)| *a == b.as_slice())
}

fn clean_list(value: &[u8], appdir: &[Vec<u8>], xdg_data_dirs: bool) -> Cleaned {
    let entries: Vec<&[u8]> = value.split(|c| *c == b':').collect();
    let ours: Vec<bool> = entries
        .iter()
        .map(|e| is_appimage_entry(e, appdir))
        .collect();
    if !ours.contains(&true) {
        return Cleaned::Unchanged;
    }
    let kept: Vec<&[u8]> = entries
        .iter()
        .enumerate()
        .filter(|(i, e)| {
            !ours[*i]
                && !e.is_empty()
                // Each hook run puts one `/usr/share` directly behind its own entries.
                && !(xdg_data_dirs
                    && *i > 0
                    && ours[*i - 1]
                    && components(e) == [&b"usr"[..], &b"share"[..]])
        })
        .map(|(_, e)| *e)
        .collect();
    if kept.is_empty() {
        Cleaned::Removed
    } else {
        Cleaned::Value(kept.join(&b':'))
    }
}

fn active_appdir(value: &OsStr, exe: Option<&Path>) -> Option<Vec<Vec<u8>>> {
    let bytes = os_bytes(value);
    if bytes.first() != Some(&b'/') {
        return None;
    }
    let parts: Vec<Vec<u8>> = components(&bytes).into_iter().map(<[u8]>::to_vec).collect();
    if parts.is_empty() {
        return None;
    }
    let exe = exe?;
    let under = |path: &Path| is_under(&os_bytes(path.as_os_str()), &parts);
    if under(exe) {
        return Some(parts);
    }
    let dir = std::fs::canonicalize(Path::new(value)).ok()?;
    let real = std::fs::canonicalize(exe).ok()?;
    let dir_parts: Vec<Vec<u8>> = components(&os_bytes(dir.as_os_str()))
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect();
    is_under(&os_bytes(real.as_os_str()), &dir_parts).then_some(parts)
}

#[cfg(unix)]
fn os_bytes(s: &OsStr) -> std::borrow::Cow<'_, [u8]> {
    use std::os::unix::ffi::OsStrExt;
    std::borrow::Cow::Borrowed(s.as_bytes())
}

#[cfg(not(unix))]
fn os_bytes(s: &OsStr) -> std::borrow::Cow<'_, [u8]> {
    std::borrow::Cow::Owned(s.to_string_lossy().into_owned().into_bytes())
}

#[cfg(unix)]
fn from_bytes(bytes: Vec<u8>) -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(bytes)
}

#[cfg(not(unix))]
fn from_bytes(bytes: Vec<u8>) -> OsString {
    OsString::from(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const APPDIR: &str = "/tmp/.mount_GameLiXY";

    fn exe() -> PathBuf {
        PathBuf::from(format!("{APPDIR}/usr/bin/gamelib-shell"))
    }

    fn env_of(pairs: &[(&str, String)]) -> ChildEnv {
        let mut vars: Vec<(OsString, OsString)> = pairs
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect();
        vars.push(("APPDIR".into(), APPDIR.into()));
        ChildEnv::from_parts(vars, Some(&exe()))
    }

    fn get(env: &ChildEnv, key: &str) -> Option<String> {
        env.vars()
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.to_string_lossy().into_owned())
    }

    fn a(rest: &str) -> String {
        format!("{APPDIR}{rest}")
    }

    #[test]
    fn certificate_variables_gamelib_set_are_kept_from_children() {
        let env = env_of(&[
            (
                "SSL_CERT_FILE",
                "/etc/ssl/certs/ca-certificates.crt".to_string(),
            ),
            ("SSL_CERT_DIR", "/home/u/certs".to_string()),
            ("GAMELIB_SET_CERT_ENV", "SSL_CERT_FILE".to_string()),
        ]);
        assert_eq!(get(&env, "SSL_CERT_FILE"), None);
        assert_eq!(get(&env, "SSL_CERT_DIR").as_deref(), Some("/home/u/certs"));
        assert_eq!(get(&env, "GAMELIB_SET_CERT_ENV"), None);
        let mut inherited = Command::new("x");
        env.apply(&mut inherited, EnvBase::Inherited);
        assert!(inherited
            .get_envs()
            .any(|pair| pair == (OsStr::new("SSL_CERT_FILE"), None)));
        // The marker names certificate variables and nothing else.
        let forged = env_of(&[
            ("HOME", "/home/u".to_string()),
            ("GAMELIB_SET_CERT_ENV", "HOME".to_string()),
        ]);
        assert_eq!(get(&forged, "HOME").as_deref(), Some("/home/u"));
    }

    #[test]
    fn only_unset_certificate_variables_are_set_and_only_to_paths_that_exist() {
        // The Fedora layout: no Debian bundle.
        let there = |path: &Path| {
            ["/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/certs"]
                .iter()
                .any(|known| path == Path::new(known))
        };
        let pairs = |list: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
            list.iter().map(|(k, v)| (*k, v.to_string())).collect()
        };
        assert_eq!(
            certificate_env(|_| false, there),
            pairs(&[
                ("SSL_CERT_FILE", "/etc/pki/tls/certs/ca-bundle.crt"),
                ("SSL_CERT_DIR", "/etc/ssl/certs"),
                ("GAMELIB_SET_CERT_ENV", "SSL_CERT_FILE,SSL_CERT_DIR"),
            ])
        );
        assert_eq!(
            certificate_env(|name| name == "SSL_CERT_FILE", there),
            pairs(&[
                ("SSL_CERT_DIR", "/etc/ssl/certs"),
                ("GAMELIB_SET_CERT_ENV", "SSL_CERT_DIR"),
            ])
        );
        assert_eq!(certificate_env(|_| true, there), pairs(&[]));
        assert_eq!(certificate_env(|_| false, |_| false), pairs(&[]));
    }

    #[test]
    fn appdir_values_are_removed_and_a_users_own_stay() {
        let env = env_of(&[
            ("PYTHONHOME", a("/usr/")),
            ("GTK_PATH", a("//usr/lib/gtk-3.0")),
            ("GTK_DATA_PREFIX", a("")),
        ]);
        assert_eq!(get(&env, "PYTHONHOME"), None);
        assert_eq!(get(&env, "GTK_PATH"), None);
        assert_eq!(get(&env, "GTK_DATA_PREFIX"), None);
        assert_eq!(get(&env, "APPDIR"), None);
        let own = env_of(&[("PYTHONHOME", "/opt/py".to_string())]);
        assert_eq!(get(&own, "PYTHONHOME").as_deref(), Some("/opt/py"));
    }

    #[test]
    fn a_child_starts_outside_the_appimage_unless_the_caller_chose_a_folder() {
        let started_in = |home: &str, cwd: Option<&str>, own: Option<&str>| {
            let env = env_of(&[("HOME", home.to_string())]).with_cwd(cwd.map(Path::new));
            let mut cmd = Command::new("true");
            if let Some(own) = own {
                cmd.current_dir(own);
            }
            env.apply(&mut cmd, EnvBase::Cleared);
            cmd.get_current_dir().map(Path::to_path_buf)
        };
        let tmp = std::env::temp_dir();
        let home = tmp.to_str().unwrap();
        let mount = a("/usr");
        assert_eq!(started_in(home, Some(&mount), None), Some(tmp.clone()));
        // The mount is gone, or an older one of the same AppImage.
        assert_eq!(started_in(home, None, None), Some(tmp.clone()));
        let old = Some("/tmp/.mount_GameLiZZ/usr");
        assert_eq!(started_in(home, old, None), Some(tmp.clone()));
        // No usable home folder.
        let root = Some(PathBuf::from("/"));
        assert_eq!(started_in("/no/such/home", Some(&mount), None), root);
        assert_eq!(started_in("", Some(&mount), None), root);
        // The caller's folder stays, and so does a GameLib folder outside the AppImage.
        assert_eq!(
            started_in(home, Some(&mount), Some("/opt/game")),
            Some(PathBuf::from("/opt/game"))
        );
        assert_eq!(started_in(home, Some("/home/u"), None), None);
        // No AppImage: nothing is set.
        let plain = ChildEnv::from_parts(Vec::new(), Some(&exe())).with_cwd(None);
        let mut cmd = Command::new("true");
        plain.apply(&mut cmd, EnvBase::Inherited);
        assert_eq!(cmd.get_current_dir(), None);
    }

    #[test]
    fn path_keeps_the_users_entries() {
        let env = env_of(&[(
            "PATH",
            format!("{0}/usr/bin/:{0}/bin/:/home/u/bin:/usr/bin", APPDIR),
        )]);
        assert_eq!(get(&env, "PATH").as_deref(), Some("/home/u/bin:/usr/bin"));
    }

    #[test]
    fn a_list_of_only_appdir_entries_and_a_trailing_colon_is_removed_not_emptied() {
        let env = env_of(&[
            ("PYTHONPATH", format!("{}:", a("/usr/lib/python3"))),
            (
                "LD_LIBRARY_PATH",
                format!("{}:{}:", a("/usr/lib"), a("/lib")),
            ),
        ]);
        assert_eq!(get(&env, "PYTHONPATH"), None);
        assert_eq!(get(&env, "LD_LIBRARY_PATH"), None);
    }

    #[test]
    fn an_empty_entry_the_apprun_added_is_dropped_but_only_in_a_changed_list() {
        let env = env_of(&[("LD_LIBRARY_PATH", format!("{}:/home/u/lib:", a("/usr/lib")))]);
        assert_eq!(get(&env, "LD_LIBRARY_PATH").as_deref(), Some("/home/u/lib"));
        // No AppImage entry: byte-identical, empty entries included.
        let plain = env_of(&[("LD_LIBRARY_PATH", ":/home/u/lib:".to_string())]);
        assert_eq!(
            get(&plain, "LD_LIBRARY_PATH").as_deref(),
            Some(":/home/u/lib:")
        );
    }

    #[test]
    fn xdg_data_dirs_becomes_exactly_the_users_part() {
        let user = "/home/u/.local/share:/usr/local/share";
        let env = env_of(&[(
            "XDG_DATA_DIRS",
            format!("{0}/usr/share/:{0}/usr/share:/usr/share:{1}", APPDIR, user),
        )]);
        assert_eq!(get(&env, "XDG_DATA_DIRS").as_deref(), Some(user));
        let empty = env_of(&[(
            "XDG_DATA_DIRS",
            format!("{0}/usr/share:/usr/share:", APPDIR),
        )]);
        assert_eq!(get(&empty, "XDG_DATA_DIRS"), None);
    }

    #[test]
    fn a_users_own_usr_share_further_along_is_kept() {
        let env = env_of(&[(
            "XDG_DATA_DIRS",
            format!("{}/usr/share:/usr/share:/home/u/share:/usr/share", APPDIR),
        )]);
        assert_eq!(
            get(&env, "XDG_DATA_DIRS").as_deref(),
            Some("/home/u/share:/usr/share")
        );
    }

    #[test]
    fn plain_valued_variables_are_removed() {
        let env = env_of(&[
            ("GTK_THEME", "Adwaita".to_string()),
            ("GDK_BACKEND", "x11".to_string()),
            ("PYTHONDONTWRITEBYTECODE", "1".to_string()),
            ("APPIMAGE", "/home/u/GameLib.AppImage".to_string()),
            ("ARGV0", "GameLib".to_string()),
            ("OWD", "/home/u".to_string()),
            ("HOME", "/home/u".to_string()),
        ]);
        for key in PLAIN_VALUES {
            assert_eq!(get(&env, key), None, "{key}");
        }
        assert_eq!(get(&env, "HOME").as_deref(), Some("/home/u"));
    }

    #[test]
    fn a_sibling_mount_folder_is_not_under_appdir() {
        let sibling = "/tmp/.mount_GameLiX";
        let vars = vec![
            (OsString::from("APPDIR"), OsString::from(sibling)),
            (
                OsString::from("PATH"),
                OsString::from("/tmp/.mount_GameLiXY/usr/bin:/usr/bin"),
            ),
        ];
        let env = ChildEnv::from_parts(vars, Some(Path::new("/tmp/.mount_GameLiX/usr/bin/x")));
        assert!(env.is_active());
        assert_eq!(
            get(&env, "PATH").as_deref(),
            Some("/tmp/.mount_GameLiXY/usr/bin:/usr/bin")
        );
    }

    /// After GameLib's own update the new AppImage starts with the old one's environment, so each list holds
    /// the new mount's entries, then the old mount's, then the user's (measured on 0.16.0 to 0.16.1).
    #[test]
    fn entries_of_an_older_gamelib_mount_are_removed_too() {
        const OLD: &str = "/tmp/.mount_GameLiAB";
        let user = "/usr/share:/usr/share/pop:/usr/share";
        let env = env_of(&[
            (
                "LD_LIBRARY_PATH",
                format!("{0}/usr/lib/:{0}/lib64/:{1}/usr/lib/:{1}/lib64/:", APPDIR, OLD),
            ),
            (
                "PATH",
                format!("{0}/usr/bin/:{1}/usr/bin/:/home/u/bin:/usr/bin", APPDIR, OLD),
            ),
            (
                "XDG_DATA_DIRS",
                format!(
                    "{0}/usr/share/:{0}/usr/share:/usr/share:{1}/usr/share/:{1}/usr/share:/usr/share:{2}",
                    APPDIR, OLD, user
                ),
            ),
            ("PWD", format!("{OLD}/usr")),
        ]);
        assert_eq!(get(&env, "LD_LIBRARY_PATH"), None);
        assert_eq!(get(&env, "PATH").as_deref(), Some("/home/u/bin:/usr/bin"));
        assert_eq!(get(&env, "XDG_DATA_DIRS").as_deref(), Some(user));
        assert_eq!(get(&env, "PWD"), None);

        // A list copied onto a command is cleaned the same way.
        let mut cmd = Command::new("true");
        cmd.env(
            "PATH",
            format!("{APPDIR}/usr/bin/:{OLD}/usr/bin/:/opt/x:/usr/bin"),
        );
        env.apply(&mut cmd, EnvBase::Cleared);
        let path = cmd
            .get_envs()
            .find(|(k, _)| *k == "PATH")
            .and_then(|(_, v)| v);
        assert_eq!(path, Some(OsStr::new("/opt/x:/usr/bin")));
    }

    #[test]
    fn mounts_of_other_programs_are_kept() {
        for other in [
            "/tmp/.mount_OtherAXY",       // another program
            "/var/tmp/.mount_GameLiAB",   // another folder
            "/tmp/.mount_GameLiABC",      // another length
            "/tmp/GameLib-files/sub/dir", // no mount
        ] {
            let value = format!("{other}/usr/bin:/usr/bin");
            let env = env_of(&[("PATH", format!("{APPDIR}/usr/bin/:{value}"))]);
            assert_eq!(get(&env, "PATH"), Some(value), "{other}");
        }
    }

    #[test]
    fn an_extracted_appimage_has_no_older_mounts() {
        let vars = vec![
            (
                OsString::from("APPDIR"),
                OsString::from("/home/u/squashfs-root"),
            ),
            (
                OsString::from("PATH"),
                OsString::from("/home/u/squashfs-root/usr/bin:/home/u/squashfs-home/bin"),
            ),
        ];
        let env = ChildEnv::from_parts(vars, Some(Path::new("/home/u/squashfs-root/usr/bin/x")));
        assert_eq!(
            get(&env, "PATH").as_deref(),
            Some("/home/u/squashfs-home/bin")
        );
    }

    #[test]
    fn inactive_means_no_change_at_all() {
        let vars = |appdir: Option<&str>| {
            let mut v = vec![
                (OsString::from("PYTHONHOME"), OsString::from(a("/usr/"))),
                (OsString::from("GDK_BACKEND"), OsString::from("x11")),
                (
                    OsString::from("PATH"),
                    OsString::from(format!("{}/usr/bin:/bin", APPDIR)),
                ),
            ];
            if let Some(d) = appdir {
                v.push((OsString::from("APPDIR"), OsString::from(d)));
            }
            v
        };
        let inside = exe();
        for (label, appdir, exe) in [
            ("unset", None, Some(inside.as_path())),
            ("empty", Some(""), Some(inside.as_path())),
            (
                "relative",
                Some("tmp/.mount_GameLiXY"),
                Some(inside.as_path()),
            ),
            ("root", Some("/"), Some(inside.as_path())),
            (
                "exe elsewhere",
                Some(APPDIR),
                Some(Path::new("/usr/bin/gamelib")),
            ),
            ("exe unknown", Some(APPDIR), None),
        ] {
            let before = vars(appdir);
            let env = ChildEnv::from_parts(before.clone(), exe);
            assert!(!env.is_active(), "{label}");
            assert_eq!(env.vars(), before, "{label}");
            let mut cmd = Command::new("x");
            env.apply(&mut cmd, EnvBase::Inherited);
            assert_eq!(cmd.get_envs().count(), 0, "{label}");
        }
    }

    #[test]
    fn values_without_an_appdir_entry_are_byte_identical() {
        let env = env_of(&[
            ("PATH", "::/usr/bin::".to_string()),
            ("EMPTY", String::new()),
            ("LD_PRELOAD", "/opt/lib/x.so".to_string()),
        ]);
        assert_eq!(get(&env, "PATH").as_deref(), Some("::/usr/bin::"));
        assert_eq!(get(&env, "EMPTY").as_deref(), Some(""));
        assert_eq!(get(&env, "LD_PRELOAD").as_deref(), Some("/opt/lib/x.so"));
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_bytes_survive() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let odd = OsString::from_vec(b"/home/\xff\xfe/bin:/usr/bin".to_vec());
        let mixed = OsString::from_vec([a("/usr/bin").as_bytes(), b":/home/\xff/bin"].concat());
        let vars = vec![
            (OsString::from("APPDIR"), OsString::from(APPDIR)),
            (OsString::from("ODD"), odd.clone()),
            (OsString::from("MIXED"), mixed),
        ];
        let env = ChildEnv::from_parts(vars, Some(&exe()));
        let out = env.vars();
        assert_eq!(out.iter().find(|(k, _)| k == "ODD").unwrap().1, odd);
        assert_eq!(
            out.iter().find(|(k, _)| k == "MIXED").unwrap().1.as_bytes(),
            b"/home/\xff/bin"
        );
    }

    #[test]
    fn a_value_set_on_the_command_survives() {
        let env = env_of(&[
            ("PATH", format!("{}/usr/bin:/home/u/bin:/usr/bin", APPDIR)),
            ("GDK_BACKEND", "x11".to_string()),
        ]);
        let mut cmd = Command::new("x");
        cmd.env("GDK_BACKEND", "x11")
            .env("LD_PRELOAD", "/opt/lib/x.so")
            // What a launch builds from the process's own value, plus one entry of the game's own.
            .env(
                "PATH",
                format!("{0}/usr/bin:/home/u/bin:/usr/bin:{0}/extra", APPDIR),
            );
        env.apply(&mut cmd, EnvBase::Inherited);
        let envs: BTreeMap<OsString, Option<OsString>> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(OsStr::to_owned)))
            .collect();
        let val = |k: &str| envs.get(OsStr::new(k)).cloned().flatten();
        assert_eq!(val("GDK_BACKEND"), Some("x11".into()));
        assert_eq!(val("LD_PRELOAD"), Some("/opt/lib/x.so".into()));
        assert_eq!(
            val("PATH"),
            Some(format!("/home/u/bin:/usr/bin:{APPDIR}/extra").into())
        );
    }

    #[test]
    fn a_command_value_made_only_of_the_process_entries_is_removed() {
        let env = env_of(&[("PATH", format!("{}/usr/bin:/usr/bin", APPDIR))]);
        let mut cmd = Command::new("x");
        cmd.env_clear().env("PATH", format!("{}/usr/bin", APPDIR));
        env.apply(&mut cmd, EnvBase::Cleared);
        assert!(cmd.get_envs().all(|(k, v)| k != "PATH" || v.is_none()));
    }

    #[test]
    fn a_removal_the_caller_asked_for_stays_a_removal() {
        let env = env_of(&[("PATH", format!("{}/usr/bin:/home/u/bin", APPDIR))]);
        let mut cmd = Command::new("x");
        cmd.env_remove("PATH");
        env.apply(&mut cmd, EnvBase::Inherited);
        let path: Vec<_> = cmd.get_envs().filter(|(k, _)| *k == "PATH").collect();
        assert_eq!(path, vec![(OsStr::new("PATH"), None)]);
    }

    #[test]
    fn inherited_gets_the_changes_and_cleared_gets_nothing() {
        let env = env_of(&[
            ("PYTHONHOME", a("/usr/")),
            ("PATH", format!("{}/usr/bin:/usr/bin", APPDIR)),
        ]);
        let mut inherited = Command::new("x");
        env.apply(&mut inherited, EnvBase::Inherited);
        let envs: Vec<_> = inherited.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("PYTHONHOME"), None)));
        assert!(envs.contains(&(OsStr::new("PATH"), Some(OsStr::new("/usr/bin")))));
        let mut cleared = Command::new("x");
        cleared.env_clear();
        env.apply(&mut cleared, EnvBase::Cleared);
        assert_eq!(cleared.get_envs().count(), 0);
    }
}
