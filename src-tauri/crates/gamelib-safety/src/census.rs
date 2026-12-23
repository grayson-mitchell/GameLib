//! The cross-store census of installed games (92.2-21, HANDOFF [92-21] `collectKnownInstalls`, [92-23] the census that
//! replaces `removal.knownInstalls` and `knownTitles`): one `{ key, path }` per installed library entry across every
//! store, so a game folder that contains (or sits inside) ANOTHER store's install is refused by the guard, not only a
//! same-store sibling. A port of `src/backend/safety/knownInstalls.ts`, replayed against the vectors recorded from it
//! (`tests/golden_census.rs`, `tests/fixtures/golden/census`).
//!
//! The crate stays a leaf. It depends on no store crate: each store crate implements [`CensusSource`] over its own
//! list of games (the entries it already persists, read through [`CensusGame::from_entries`]), and the shell (92.3)
//! composes them and hands [`collect_known_installs`]'s answer to a guarded removal or move.
//!
//! Per-store source of the folder (the TypeScript's, pinned by the goldens):
//!
//! - an installed entry names `install.install_path`; a SIDELOADED entry with no install path names
//!   `dirname(install.executable)`, the folder `SideloadGame.uninstall` removes; any other store's executable alone names
//!   no folder;
//! - an entry that is not installed counts only when it is a Steam entry with an install in progress (IN-04): the
//!   resume breadcrumb (`steamResumeTargetSteamappsDir` and `steamResumeInstalldir` on `install`) names
//!   `<steamapps>/common/<installdir>`, and failing that a `steamResumePending` entry's `install_path`. A stale
//!   `install_path` on an entry with no in-progress marker is not enough.
//!
//! Fail closed. A source whose list cannot be read makes the whole census `None`, which the guard answers as
//! `known-installs-unreadable`, never as "no other installs" (T-92.2-47); so does a census that holds no source for one
//! of [`REQUIRED_RUNNERS`] (a store the caller forgot is a store nobody read). An empty list stays an empty list: a store
//! the user never signed in to is permanently empty, and answering `None` for it would make every removal unknown.
//!
//! The paths are built the way Node's `path` builds them (`join` normalises, `dirname` cuts at the last separator), in
//! the host's form, so the census names the same folder the TypeScript named. The golden paths are POSIX, recorded on
//! macOS; the Windows form is held by this module's own unit tests, whose expected strings come from Node's `path.win32`.
//!
//! The module logs nothing and reads no environment (the crate's rule).

use crate::wire::Known;
use serde_json::Value;

/// The runner name of the one store whose entries carry an executable and no install path (the sideloaded games).
const SIDELOAD: &str = "sideload";
/// The runner name of the store whose native installs write into `steamapps/common` before they complete.
const STEAM: &str = "steam";

/// One library entry, reduced to the fields the census reads. Every text field is `None` when the entry left it out,
/// held it as `null`, or held it empty: the TypeScript read all three as "no value" (`if (installPath)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CensusGame {
    pub runner: String,
    pub app_name: String,
    pub title: Option<String>,
    pub is_installed: bool,
    pub install_path: Option<String>,
    pub executable: Option<String>,
    pub steam_resume_target_steamapps_dir: Option<String>,
    pub steam_resume_installdir: Option<String>,
    pub steam_resume_pending: bool,
}

/// A field that is a string, or absent/`null` (`None`). Anything else is a malformed entry: an `Err`, so the census
/// answers `None` rather than skipping a game whose folder it could not read.
fn text(owner: &Value, field: &str, what: &str) -> Result<Option<String>, String> {
    match owner.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{what}: {field} is not text")),
    }
}

impl CensusGame {
    /// Reads one library entry in the TypeScript's field names: `app_name`, `title`, `is_installed` and, on `install`,
    /// `install_path`, `executable` and the Steam resume breadcrumb. An entry with no `app_name`, or a field of the
    /// wrong type, is an `Err` (the entry names a game the census cannot place, and skipping it would hide an install).
    pub fn from_entry(runner: &str, entry: &Value) -> Result<CensusGame, String> {
        let app_name = match entry.get("app_name") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => return Err(format!("{runner}: a library entry has no app_name")),
        };
        let what = format!("{runner}:{app_name}");
        let is_installed = match entry.get("is_installed") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(format!("{what}: is_installed is not a boolean")),
        };
        let empty = Value::Object(serde_json::Map::new());
        let install = match entry.get("install") {
            None | Some(Value::Null) => &empty,
            Some(v @ Value::Object(_)) => v,
            Some(_) => return Err(format!("{what}: install is not an object")),
        };
        Ok(CensusGame {
            runner: runner.to_string(),
            title: text(entry, "title", &what)?,
            install_path: text(install, "install_path", &what)?,
            executable: text(install, "executable", &what)?,
            steam_resume_target_steamapps_dir: text(
                install,
                "steamResumeTargetSteamappsDir",
                &what,
            )?,
            steam_resume_installdir: text(install, "steamResumeInstalldir", &what)?,
            steam_resume_pending: install.get("steamResumePending") == Some(&Value::Bool(true)),
            app_name,
            is_installed,
        })
    }

    /// Every entry of one store's list, or the first entry's `Err`.
    pub fn from_entries<'a>(
        runner: &str,
        entries: impl IntoIterator<Item = &'a Value>,
    ) -> Result<Vec<CensusGame>, String> {
        entries
            .into_iter()
            .map(|entry| CensusGame::from_entry(runner, entry))
            .collect()
    }
}

/// `games` (a store's in-memory library view) plus every one of `records` (that store's installed-records file, read at
/// check time) the view does not already name as installed in the same folder. The in-memory view is filled by an async boot
/// load, so on its own an unfinished, cut or failed load would read as "no installs" and the guard would pass. The view's
/// entries stay first, so a game both know keeps its title.
pub fn with_installed_records(
    mut games: Vec<CensusGame>,
    records: Vec<CensusGame>,
) -> Vec<CensusGame> {
    for record in records {
        let known = games.iter().any(|game| {
            game.is_installed
                && game.app_name == record.app_name
                && game.install_path == record.install_path
        });
        if !known {
            games.push(record);
        }
    }
    games
}

/// One store's list of library entries. `Err` is "this list could not be read".
pub trait CensusSource {
    /// The runner key (`legendary`, `gog`, `nile`, `sideload`, `steam`); it prefixes every key this source produces.
    fn runner(&self) -> &str;
    /// The library entries, installed or not.
    fn games(&self) -> Result<Vec<CensusGame>, String>;
}

/// The stable identity of a library entry across stores: `<runner>:<appName>`.
pub fn known_install_key(runner: &str, app_name: &str) -> String {
    format!("{runner}:{app_name}")
}

fn install_folder(runner: &str, game: &CensusGame, windows: bool) -> Option<String> {
    if let Some(path) = &game.install_path {
        return Some(path.clone());
    }
    match (&game.executable, runner == SIDELOAD) {
        (Some(executable), true) => Some(dirname_for(executable, windows)),
        _ => None,
    }
}

/// IN-04: the folder a Steam native install that is not yet `is_installed` already occupies.
fn steam_in_progress_folder(runner: &str, game: &CensusGame, windows: bool) -> Option<String> {
    if runner != STEAM {
        return None;
    }
    if let (Some(target), Some(installdir)) = (
        &game.steam_resume_target_steamapps_dir,
        &game.steam_resume_installdir,
    ) {
        return Some(join_for(&[target, "common", installdir], windows));
    }
    if game.steam_resume_pending {
        return game.install_path.clone();
    }
    None
}

fn collect_for(
    sources: &[&dyn CensusSource],
    self_key: Option<&str>,
    windows: bool,
) -> Option<Vec<Known>> {
    let mut out = Vec::new();
    for source in sources {
        let runner = source.runner();
        let games = source.games().ok()?;
        for game in &games {
            let path = if game.is_installed {
                install_folder(runner, game, windows)
            } else {
                steam_in_progress_folder(runner, game, windows)
            };
            let Some(path) = path else { continue };
            let key = known_install_key(runner, &game.app_name);
            if self_key == Some(key.as_str()) {
                continue;
            }
            out.push(Known { key, path });
        }
    }
    Some(out)
}

/// The runners a census must hold a source for: every store GameLib installs games for. The TypeScript iterated
/// `libraryManagers`, so its set of stores was structural; here the caller composes the sources by hand, so a census
/// missing one of these is refused rather than read as "that store has no installs" (92.2 review WR-20).
pub const REQUIRED_RUNNERS: [&str; 5] = ["legendary", "gog", "nile", SIDELOAD, STEAM];

/// The required runners `sources` holds no source for, in [`REQUIRED_RUNNERS`] order.
pub fn missing_runners(sources: &[&dyn CensusSource]) -> Vec<&'static str> {
    REQUIRED_RUNNERS
        .into_iter()
        .filter(|runner| !sources.iter().any(|source| source.runner() == *runner))
        .collect()
}

/// Every installed library entry except the caller's own (`self_key`, `<runner>:<appName>`), plus Steam's in-progress
/// native installs, in the order the sources are given and each source lists its games. `None` when any source's list
/// could not be read, or when a [`REQUIRED_RUNNERS`] store has no source at all: a store the census did not read is
/// `unknown` to the guard, never "no other installs" (fail closed). A store the user never signed in to is a source
/// with an empty list, which stays an empty list.
pub fn collect_known_installs(
    sources: &[&dyn CensusSource],
    self_key: Option<&str>,
) -> Option<Vec<Known>> {
    if !missing_runners(sources).is_empty() {
        return None;
    }
    collect_for(sources, self_key, cfg!(windows))
}

/// One store's part of the census, for a store crate's own tests of its [`CensusSource`]. Not a census: a guard is
/// handed [`collect_known_installs`] over every required store.
pub fn source_known_installs(
    source: &dyn CensusSource,
    self_key: Option<&str>,
) -> Option<Vec<Known>> {
    collect_for(&[source], self_key, cfg!(windows))
}

/// Maps a known-install key back to the other game's title, for the refusal notice: the entry's `title`, else its app
/// name. `None` for a key that does not parse (`<runner>:<appName>` with a non-empty runner and app name) or names a
/// runner that is not one of the sources. An entry the source does not hold, or a source whose list cannot be read, still
/// gives the app name: the notice must name something, and the key already refused.
pub fn title_for_known_key(sources: &[&dyn CensusSource], key: &str) -> Option<String> {
    let at = key.find(':').filter(|at| *at > 0)?;
    let (runner, app_name) = (&key[..at], &key[at + 1..]);
    if app_name.is_empty() {
        return None;
    }
    let source = sources.iter().find(|source| source.runner() == runner)?;
    let title = source.games().ok().and_then(|games| {
        games
            .into_iter()
            .find(|game| game.app_name == app_name)
            .and_then(|game| game.title)
    });
    Some(title.unwrap_or_else(|| app_name.to_string()))
}

// ---- Node's `path`, the part the census uses ----------------------------------------------------------------------

fn is_sep(b: u8, windows: bool) -> bool {
    b == b'/' || (windows && b == b'\\')
}

/// `path.dirname`, POSIX or `win32`. Ported from Node (including `dirname("/a//b") == "/a/"`), so the folder is the
/// one the TypeScript named. All separators are ASCII, so every cut falls on a character boundary.
pub fn dirname_for(path: &str, windows: bool) -> String {
    let b = path.as_bytes();
    let len = b.len();
    if len == 0 {
        return ".".to_string();
    }
    if len == 1 {
        return if is_sep(b[0], windows) {
            path.to_string()
        } else {
            ".".to_string()
        };
    }
    let mut root_end: Option<usize> = None;
    let mut offset = 0usize;
    if !windows {
        if b[0] == b'/' {
            root_end = Some(1);
            offset = 1;
        }
    } else if is_sep(b[0], true) {
        root_end = Some(1);
        offset = 1;
        if is_sep(b[1], true) {
            // `\\server\share\...`: the root is the server, the share and the separator after it.
            let mut j = 2;
            let mut last = j;
            while j < len && !is_sep(b[j], true) {
                j += 1;
            }
            if j < len && j != last {
                last = j;
                while j < len && is_sep(b[j], true) {
                    j += 1;
                }
                if j < len && j != last {
                    last = j;
                    while j < len && !is_sep(b[j], true) {
                        j += 1;
                    }
                    if j == len {
                        return path.to_string();
                    }
                    if j != last {
                        root_end = Some(j + 1);
                        offset = j + 1;
                    }
                }
            }
        }
    } else if b[0].is_ascii_alphabetic() && b[1] == b':' {
        let end = if len > 2 && is_sep(b[2], true) { 3 } else { 2 };
        root_end = Some(end);
        offset = end;
    }
    let mut end: Option<usize> = None;
    let mut matched_slash = true;
    for i in (offset..len).rev() {
        if is_sep(b[i], windows) {
            if !matched_slash {
                end = Some(i);
                break;
            }
        } else {
            matched_slash = false;
        }
    }
    let end = match (end, root_end) {
        // Node's POSIX quirk: a cut found right after a one-slash root reads as `//`.
        (Some(1), Some(1)) if !windows => return "//".to_string(),
        (Some(end), _) => end,
        (None, None) => return ".".to_string(),
        (None, Some(root_end)) => root_end,
    };
    path[..end].to_string()
}

/// `path.join(...parts)`, POSIX or `win32`: the non-empty parts joined with one separator, then normalised (repeated
/// separators and `.` dropped, `..` resolved, a trailing separator kept).
fn join_for(parts: &[&str], windows: bool) -> String {
    let joined = parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(if windows { "\\" } else { "/" });
    if joined.is_empty() {
        return ".".to_string();
    }
    normalize_for(&joined, windows)
}

fn normalize_for(path: &str, windows: bool) -> String {
    let b = path.as_bytes();
    let len = b.len();
    let sep = if windows { "\\" } else { "/" };
    // The root: what `..` can never climb above, and whether the path is absolute.
    let (root, rest_at, absolute) = if !windows {
        if b[0] == b'/' {
            ("/".to_string(), 1, true)
        } else {
            (String::new(), 0, false)
        }
    } else if len >= 2 && is_sep(b[0], true) && is_sep(b[1], true) {
        // `\\server\share`; with no share this is a plain rooted path, as Node reads it.
        let mut j = 2;
        while j < len && !is_sep(b[j], true) {
            j += 1;
        }
        let server_end = j;
        while j < len && is_sep(b[j], true) {
            j += 1;
        }
        let share_start = j;
        while j < len && !is_sep(b[j], true) {
            j += 1;
        }
        if server_end > 2 && j > share_start {
            (
                format!("\\\\{}\\{}\\", &path[2..server_end], &path[share_start..j]),
                j,
                true,
            )
        } else {
            ("\\".to_string(), 1, true)
        }
    } else if is_sep(b[0], true) {
        ("\\".to_string(), 1, true)
    } else if len >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if len > 2 && is_sep(b[2], true) {
            (format!("{}\\", &path[..2]), 3, true)
        } else {
            (path[..2].to_string(), 2, false)
        }
    } else {
        (String::new(), 0, false)
    };
    let tail = &path[rest_at.min(len)..];
    // Node keeps one trailing separator when there was something past the root.
    let trailing_sep = !tail.is_empty() && is_sep(b[len - 1], windows);
    let mut stack: Vec<&str> = Vec::new();
    for segment in tail.split(|c: char| c == '/' || (windows && c == '\\')) {
        match segment {
            "" | "." => {}
            ".." => match stack.last() {
                Some(&last) if last != ".." => {
                    stack.pop();
                }
                _ if absolute => {}
                _ => stack.push(".."),
            },
            other => stack.push(other),
        }
    }
    let body = stack.join(sep);
    match (body.is_empty(), root.is_empty(), trailing_sep) {
        (true, true, false) => ".".to_string(),
        (true, true, true) => format!(".{sep}"),
        (true, false, _) => root,
        (false, _, false) => format!("{root}{body}"),
        (false, _, true) => format!("{root}{body}{sep}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fixed {
        runner: &'static str,
        games: Result<Vec<CensusGame>, String>,
    }

    impl CensusSource for Fixed {
        fn runner(&self) -> &str {
            self.runner
        }
        fn games(&self) -> Result<Vec<CensusGame>, String> {
            self.games.clone()
        }
    }

    fn game(runner: &str, entry: Value) -> CensusGame {
        CensusGame::from_entry(runner, &entry).unwrap()
    }

    #[test]
    fn dirname_matches_node_posix() {
        // Expected strings printed by `path.posix.dirname` in Node.
        for (path, want) in [
            ("//a", "//"),
            ("/a/", "/"),
            ("a/b/", "a"),
            ("/a//b", "/a/"),
            ("a", "."),
            ("/", "/"),
            ("", "."),
            ("///", "/"),
            ("/sideload/Game/game.exe", "/sideload/Game"),
        ] {
            assert_eq!(dirname_for(path, false), want, "dirname({path:?})");
        }
    }

    #[test]
    fn dirname_matches_node_win32() {
        // Expected strings printed by `path.win32.dirname` in Node.
        for (path, want) in [
            ("C:\\Games\\x\\game.exe", "C:\\Games\\x"),
            ("C:\\game.exe", "C:\\"),
            ("game.exe", "."),
            ("C:game.exe", "C:"),
            ("\\\\srv\\share\\g\\a.exe", "\\\\srv\\share\\g"),
            ("\\\\srv\\share\\a.exe", "\\\\srv\\share\\"),
            ("/a/b/c.exe", "/a/b"),
            ("C:\\Games\\x\\", "C:\\Games"),
            ("C:/Games/x/a.exe", "C:/Games/x"),
            ("C:\\Games//x\\a.exe", "C:\\Games//x"),
        ] {
            assert_eq!(dirname_for(path, true), want, "win32.dirname({path:?})");
        }
    }

    #[test]
    fn join_matches_node_posix() {
        for (parts, want) in [
            (
                vec!["/lib/steamapps", "common", "Half Game/"],
                "/lib/steamapps/common/Half Game/",
            ),
            (
                vec!["/lib//steamapps", "common", "./x"],
                "/lib/steamapps/common/x",
            ),
            (vec!["/lib", "common", "../../.."], "/"),
            (vec!["rel", "common", "..", "..", ".."], ".."),
            (vec!["a", ".."], "."),
            (
                vec!["/lib/steamapps/", "common", "x"],
                "/lib/steamapps/common/x",
            ),
        ] {
            assert_eq!(join_for(&parts, false), want, "join({parts:?})");
        }
    }

    #[test]
    fn join_matches_node_win32() {
        for (parts, want) in [
            (
                vec!["C:\\lib\\steamapps", "common", "Half Game"],
                "C:\\lib\\steamapps\\common\\Half Game",
            ),
            (
                vec!["C:/lib/steamapps/", "common", "..\\x"],
                "C:\\lib\\steamapps\\x",
            ),
            (
                vec!["\\\\srv\\share\\lib", "common", "x"],
                "\\\\srv\\share\\lib\\common\\x",
            ),
            (vec!["D:lib", "common", "x"], "D:lib\\common\\x"),
            (vec!["C:\\lib", "common", "x\\"], "C:\\lib\\common\\x\\"),
            (vec!["/lib", "common", "x"], "\\lib\\common\\x"),
        ] {
            assert_eq!(join_for(&parts, true), want, "win32.join({parts:?})");
        }
    }

    #[test]
    fn from_entry_reads_the_typescript_field_names() {
        let g = game(
            "steam",
            json!({
                "app_name": "730", "title": "CS", "is_installed": false,
                "install": {
                    "install_path": "", "executable": null,
                    "steamResumeTargetSteamappsDir": "/lib/steamapps",
                    "steamResumeInstalldir": "Half Game", "steamResumePending": true
                }
            }),
        );
        assert_eq!(g.app_name, "730");
        assert_eq!(g.title.as_deref(), Some("CS"));
        assert!(!g.is_installed);
        assert_eq!(g.install_path, None, "an empty path is no path");
        assert_eq!(g.executable, None);
        assert_eq!(
            g.steam_resume_target_steamapps_dir.as_deref(),
            Some("/lib/steamapps")
        );
        assert_eq!(g.steam_resume_installdir.as_deref(), Some("Half Game"));
        assert!(g.steam_resume_pending);
    }

    #[test]
    fn a_malformed_entry_is_an_error_not_a_skipped_game() {
        for entry in [
            json!({"is_installed": true}),
            json!({"app_name": "", "is_installed": true}),
            json!({"app_name": "a", "is_installed": "yes"}),
            json!({"app_name": "a", "install": []}),
            json!({"app_name": "a", "install": {"install_path": 3}}),
            json!({"app_name": "a", "title": 3}),
        ] {
            assert!(CensusGame::from_entry("gog", &entry).is_err(), "{entry}");
        }
    }

    #[test]
    fn a_source_that_cannot_be_read_makes_the_census_none() {
        let ok = Fixed {
            runner: "gog",
            games: Ok(vec![]),
        };
        let bad = Fixed {
            runner: "nile",
            games: Err("unreadable".into()),
        };
        assert!(collect_for(&[&ok, &bad], None, false).is_none());
        assert!(collect_for(&[&bad, &ok], None, false).is_none());
        assert_eq!(collect_for(&[&ok], None, false).map(|v| v.len()), Some(0));
    }

    #[test]
    fn a_census_missing_a_required_store_is_unreadable() {
        let sources: Vec<Fixed> = REQUIRED_RUNNERS
            .into_iter()
            .map(|runner| Fixed {
                runner,
                games: Ok(Vec::new()),
            })
            .collect();
        let all: Vec<&dyn CensusSource> = sources.iter().map(|s| s as &dyn CensusSource).collect();
        assert_eq!(collect_known_installs(&all, None).map(|v| v.len()), Some(0));
        assert!(missing_runners(&all).is_empty());
        for left_out in 0..all.len() {
            let mut partial = all.clone();
            let gone = partial.remove(left_out).runner().to_string();
            assert_eq!(missing_runners(&partial), vec![gone.as_str()]);
            assert!(
                collect_known_installs(&partial, None).is_none(),
                "a census without {gone} fails closed"
            );
        }
        assert!(collect_known_installs(&[], None).is_none());
    }

    #[test]
    fn title_falls_back_to_the_app_name_for_an_unreadable_list() {
        let bad = Fixed {
            runner: "nile",
            games: Err("unreadable".into()),
        };
        assert_eq!(
            title_for_known_key(&[&bad], "nile:abc").as_deref(),
            Some("abc")
        );
        assert_eq!(title_for_known_key(&[&bad], "gog:abc"), None);
    }
}
