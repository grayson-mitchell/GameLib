//! Whether a folder is a GOG game's own, asked before `gog_change_install_path` records a path the user picked
//! (quick 261227-hqf).
//!
//! `gog_uninstall` deletes the recorded folder as a whole, and its guard does not know an ordinary parent such as
//! `D:\Games`. So a picked folder is recorded only on evidence, everything that cannot be read counts against it, and in
//! doubt it is refused: a refused right folder costs the user an error message, a recorded wrong one their files. A move
//! does not ask: it records the folder it just filled.
//!
//! **The GOG files** are the ones the pinned gogdl (v1.4.1, `gogdl/imports.py`) knows an install by: `goggame-<id>.info`
//! in the folder (a Windows build), in `Contents/Resources` (a Mac build) or in `game` (a Linux build, and looked for
//! there for a Linux build only), and the Linux installer's `gameinfo`, whose fifth line is the game's id (an old one is
//! shorter and names none). A DLC puts its own `goggame-<its id>.info` beside the game's, with the game's id as
//! `rootGameId`; gogdl tells the two apart by it, and so does this.
//!
//! **A folder is the game's** when all of these hold:
//!
//! - it is an existing folder, not a filesystem root, and not itself a symlink or junction (uninstall would only unlink
//!   it, while the kept saves are looked for in what it points at);
//! - every `goggame-*.info` in its places is this game's or one of its DLC's, and its `gameinfo` names no other game: a
//!   shared folder holds other games' files;
//! - no direct subfolder holds a GOG file of any game, this one included, or cannot be read: the game would be below the
//!   folder, not be it. Only the files of a Linux build's own `game` are left out (a Mac bundle's `Contents/Resources`
//!   is not a direct subfolder's place, so it needs no exception);
//! - this game's `goggame-<id>.info` or `gameinfo` id is in it, under whatever name; or, with no GOG file that names a
//!   game, the build is the Linux one, the folder has the short `gameinfo`, bears GOG's folder name for the game and has
//!   no subfolder of that name. A Windows or Mac folder without this game's file is never taken;
//! - for a Linux build, it is not the `game` folder of an install (a folder below one that holds `gameinfo`), and its own
//!   `game` counts only beside a `gameinfo` or a `start.sh`.
//!
//! The recorded install path is deliberately no evidence: its last part can be that of a shared folder (`D:\Games`).

use std::fs;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use gamelib_safety::safe_path::{fold_key, is_fs_root};
use serde_json::Value;

/// The folders under an install that hold `goggame-<id>.info`: the install itself, a Mac bundle's resources, a Linux
/// install's game folder. The install itself is first and the Linux one is last.
const MARKER_PLACES: [&[&str]; 3] = [&[], &["Contents", "Resources"], &["game"]];
/// What the Linux installer puts beside `game`. Without either, a `game` folder does not make the folder above it an install.
const LINUX_INSTALL_FILES: [&str; 2] = ["gameinfo", "start.sh"];
/// The most of a `gameinfo` that is read: its first five lines are a title, two versions, a language and the id.
const GAMEINFO_READ_BOUND: u64 = 4096;
/// The most of another `goggame-<id>.info` that is read for its `rootGameId`. A longer one is not read as a DLC's.
const GAME_FILE_READ_BOUND: u64 = 1024 * 1024;

/// What the GOG files of a picked folder say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Markers {
    /// This game's own, with nothing beside it but its DLC's.
    Own,
    /// No GOG file names this game or another, and there is a `gameinfo` of the short old form.
    OldLinux,
    /// Nothing that names this game.
    Absent,
    /// Another game's file, or a file or place that could not be read.
    Refused,
}

/// The first `bound` bytes of `path`. `None` when there is no plain file there.
fn read_start(path: &Path, bound: u64) -> io::Result<Option<Vec<u8>>> {
    match fs::metadata(path) {
        // Only a plain file is opened: opening a pipe would wait for a writer.
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(bound).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// The `gameinfo` of `dir`: `None` when it has no plain file of that name, `Some(None)` for one with no fifth line (the
/// old short form), `Some(Some(id))` for the game it names. `Err` is one that could not be read.
fn gameinfo(dir: &Path) -> io::Result<Option<Option<String>>> {
    let Some(bytes) = read_start(&dir.join("gameinfo"), GAMEINFO_READ_BOUND)? else {
        return Ok(None);
    };
    Ok(Some(
        String::from_utf8_lossy(&bytes)
            .lines()
            .nth(4)
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string),
    ))
}

/// The folder `place`, one of [`MARKER_PLACES`], under `dir`.
fn under(dir: &Path, place: &[&str]) -> PathBuf {
    place
        .iter()
        .fold(dir.to_path_buf(), |path, part| path.join(part))
}

/// The entries of `place` named `goggame-<id>.info`, each with its id. A place that is not there, or is no folder, holds
/// none; `Err` is one that cannot be listed.
fn game_files(place: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    match fs::metadata(place) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(Vec::new()),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new())
        }
        Err(e) => return Err(e),
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(place)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some(id) = name
            .strip_prefix("goggame-")
            .and_then(|rest| rest.strip_suffix(".info"))
        {
            files.push((id.to_string(), entry.path()));
        }
    }
    Ok(files)
}

/// Whether the game file says it belongs to the game `app`, as a DLC's does in `rootGameId`. One that cannot be read
/// counts as another game's.
fn has_root_game(file: &Path, app: &str) -> bool {
    read_start(file, GAME_FILE_READ_BOUND)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|data| data.get("rootGameId").and_then(Value::as_str) == Some(app))
}

/// What the GOG files that lie in `dir`, under each of `places`, say about the game `app`.
fn markers_of(dir: &Path, app: &str, places: &[&[&str]]) -> Markers {
    let mut own = false;
    let mut dlcs = Vec::new();
    for place in places {
        let Ok(files) = game_files(&under(dir, place)) else {
            return Markers::Refused;
        };
        for (id, file) in files {
            if id == app && file.is_file() {
                own = true;
            } else if has_root_game(&file, app) {
                dlcs.push(id);
            } else {
                return Markers::Refused;
            }
        }
    }
    let mut old_linux = false;
    match gameinfo(dir) {
        Ok(Some(Some(id))) if id == app => own = true,
        // A DLC's installer may have written it.
        Ok(Some(Some(id))) if dlcs.contains(&id) => {}
        Ok(Some(Some(_))) | Err(_) => return Markers::Refused,
        Ok(Some(None)) => old_linux = true,
        Ok(None) => {}
    }
    if own {
        Markers::Own
    } else if old_linux {
        Markers::OldLinux
    } else {
        Markers::Absent
    }
}

/// Whether the direct subfolder `dir` holds a GOG file of any game, or cannot be read. `install_place` is a Linux
/// build's own `game`: the game files lying in it are the install's.
fn holds_a_marker(dir: &Path, install_place: bool) -> bool {
    // The first place is `dir` itself, so a subfolder that cannot be listed ends here too.
    for (at, place) in MARKER_PLACES.iter().enumerate() {
        match game_files(&under(dir, place)) {
            Ok(files) if files.is_empty() || (install_place && at == 0) => {}
            _ => return true,
        }
    }
    // A `gameinfo` of any length is an install.
    !matches!(gameinfo(dir), Ok(None))
}

/// Whether the game may be below `dir` instead of being it: a direct subfolder holds a GOG file or cannot be read, or
/// bears `name` (given when the folder has no GOG file of the game's to stand on), or `dir` cannot be listed.
/// `install_place` is the folded name of the subfolder that is part of the install.
fn may_be_a_parent(
    dir: &Path,
    name: Option<&[String]>,
    install_place: Option<&[String]>,
    insensitive: bool,
) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let path = entry.path();
        match fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => continue,
            // A link to nothing.
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return true,
        }
        let key = fold_key(Path::new(&entry.file_name()), insensitive);
        if name.is_some_and(|name| key == name)
            || holds_a_marker(&path, install_place.is_some_and(|place| key == place))
        {
            return true;
        }
    }
    false
}

/// Whether `path` is shown to be the folder of the game `app`, whose library folder name is `folder_name` (empty or
/// `None` when the library has none), by the rule in the module's words. `insensitive` is whether the target platform
/// folds case in a path, `linux_build` whether the installed build is the Linux one. Touches only the disk.
pub fn is_own_folder(
    path: &Path,
    app: &str,
    folder_name: Option<&str>,
    insensitive: bool,
    linux_build: bool,
) -> bool {
    // Rebuilt without a trailing separator, with which `symlink_metadata` would follow a link.
    let path: PathBuf = path.components().collect();
    // Not following the link: a symlink or a junction is not a folder here.
    if is_fs_root(&path) || !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let key = |part: &std::ffi::OsStr| fold_key(Path::new(part), insensitive);
    let game = key("game".as_ref());
    let name = folder_name
        .filter(|name| !name.is_empty())
        .map(|name| key(name.as_ref()));
    let last = path.file_name().map(key);

    // The `game` folder of a Linux install is inside it.
    if linux_build
        && last.as_ref() == Some(&game)
        && path.parent().is_some_and(|above| {
            !matches!(fs::symlink_metadata(above.join("gameinfo")),
                Err(e) if e.kind() == ErrorKind::NotFound)
        })
    {
        return false;
    }

    // A file under `game` is the folder's own only where a Linux build keeps it. A game whose folder is itself called
    // `game` (by the library, or renamed to that) would otherwise name the folder above it the game's.
    // Nor does a `game` folder that was moved out of an install on its own: a whole one has the installer's files beside it.
    let game_is_the_installs = linux_build
        && name.as_ref() != Some(&game)
        && LINUX_INSTALL_FILES
            .iter()
            .any(|file| path.join(file).is_file());
    let places: &[&[&str]] = if game_is_the_installs {
        &MARKER_PLACES
    } else {
        &MARKER_PLACES[..2]
    };
    let install_place = game_is_the_installs.then_some(game.as_slice());

    match markers_of(&path, app, places) {
        Markers::Own => !may_be_a_parent(&path, None, install_place, insensitive),
        Markers::OldLinux => {
            linux_build
                && name.is_some_and(|name| {
                    last.as_ref() == Some(&name)
                        && !may_be_a_parent(&path, Some(&name), install_place, insensitive)
                })
        }
        Markers::Absent | Markers::Refused => false,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const APP: &str = "1313144493";
    const OTHER: &str = "9999999999";
    const NAME: &str = "Oracle Quest";

    struct Tree(tempfile::TempDir);

    impl Tree {
        fn new() -> Tree {
            Tree(tempfile::tempdir().unwrap())
        }

        /// The folder `relative`, made with one file in it.
        fn folder(&self, relative: &str) -> PathBuf {
            let path = self.0.path().join(relative);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("game.dat"), "data").unwrap();
            path
        }
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn mark(folder: &Path, app: &str) {
        write(&folder.join(format!("goggame-{app}.info")), "{}");
    }

    /// The GOG file of a DLC of the game under test.
    fn mark_dlc(folder: &Path, dlc: &str) {
        write(
            &folder.join(format!("goggame-{dlc}.info")),
            &format!(r#"{{"gameId": "{dlc}", "rootGameId": "{APP}"}}"#),
        );
    }

    fn gameinfo(folder: &Path, app: &str) {
        write(
            &folder.join("gameinfo"),
            &format!("Oracle Quest\r\n1.0\r\n2.0\r\nen-US\r\n{app}\r\n{app}\r\n"),
        );
    }

    /// A Windows or Mac build, on a platform that folds case.
    fn own(path: &Path) -> bool {
        is_own_folder(path, APP, Some(NAME), true, false)
    }

    /// Each place gogdl looks is enough under any folder name, and the same place with another game's file is a refusal
    /// even under the game's name.
    #[test]
    fn the_games_file_in_each_place_names_the_folder_and_another_games_refuses_it() {
        for (place, linux) in [("", false), ("Contents/Resources", false), ("game", true)] {
            let tree = Tree::new();
            let renamed = tree.folder("My copy");
            mark(&renamed.join(place), APP);
            if linux {
                write(&renamed.join("start.sh"), "#!/bin/sh");
            }
            assert!(
                is_own_folder(&renamed, APP, Some(NAME), true, linux),
                "{place}"
            );
            assert!(is_own_folder(&renamed, APP, None, false, linux), "{place}");

            let named = tree.folder(NAME);
            mark(&named.join(place), OTHER);
            assert!(
                !is_own_folder(&named, APP, Some(NAME), true, linux),
                "{place}"
            );
        }
    }

    #[test]
    fn the_fifth_line_of_gameinfo_names_the_game() {
        let tree = Tree::new();
        let renamed = tree.folder("My copy");
        gameinfo(&renamed, APP);
        assert!(own(&renamed));

        let named = tree.folder(NAME);
        gameinfo(&named, OTHER);
        assert!(!own(&named));

        // A short one names no game, so on a Linux build the folder name decides.
        let linux = |path: &Path| is_own_folder(path, APP, Some(NAME), true, true);
        write(&named.join("gameinfo"), "Oracle Quest\n1.0\n");
        assert!(linux(&named));
        assert!(!own(&named));
        write(&renamed.join("gameinfo"), "Oracle Quest\n1.0\n");
        assert!(!linux(&renamed));
    }

    /// A Linux DLC's installer may write `gameinfo`: its id is taken when that DLC's file is there too.
    #[test]
    fn a_gameinfo_that_names_a_dlc_of_the_game_is_not_another_games() {
        let tree = Tree::new();
        let folder = tree.folder("My copy");
        mark(&folder.join("game"), APP);
        gameinfo(&folder, OTHER);
        let linux = || is_own_folder(&folder, APP, Some(NAME), true, true);
        assert!(!linux());
        mark_dlc(&folder.join("game"), OTHER);
        assert!(linux());
    }

    /// A second game file beside the game's is a DLC's when it names the game as its root.
    #[test]
    fn a_folder_with_the_games_file_and_a_dlcs_is_the_games() {
        let tree = Tree::new();
        let folder = tree.folder("My copy");
        mark(&folder, APP);
        mark_dlc(&folder, OTHER);
        assert!(own(&folder));
    }

    #[test]
    fn the_folder_name_folds_case_only_where_the_platform_does() {
        let tree = Tree::new();
        let folder = tree.folder("oracle quest");
        write(&folder.join("gameinfo"), "Oracle Quest\n1.0\n");
        let named = |name, insensitive| is_own_folder(&folder, APP, name, insensitive, true);
        assert!(named(Some(NAME), true));
        assert!(!named(Some(NAME), false));
        assert!(named(Some("oracle quest"), false));
        assert!(!named(Some(""), true));
        assert!(!named(None, true));
    }

    /// A parent is refused: one with no GOG file of the game's, and one that holds a game folder with its GOG file,
    /// although the parent bears the game's folder name.
    #[test]
    fn a_parent_of_the_game_is_refused() {
        let tree = Tree::new();
        let shared = tree.folder("Games");
        tree.folder(&format!("Games/{NAME}"));
        assert!(!own(&shared));

        let outer = tree.folder(&format!("a/{NAME}"));
        tree.folder(&format!("a/{NAME}/{NAME}"));
        assert!(!own(&outer));

        for place in ["", "Contents/Resources", "game"] {
            let tree = Tree::new();
            let outer = tree.folder(NAME);
            let inner = tree.folder(&format!("{NAME}/renamed"));
            mark(&inner.join(place), APP);
            assert!(!own(&outer), "{place}");
        }

        let tree = Tree::new();
        let outer = tree.folder(NAME);
        gameinfo(&tree.folder(&format!("{NAME}/renamed")), OTHER);
        assert!(!own(&outer));
    }

    /// A game folder called `game` does not make the folder above it the game's: neither when the library calls it that,
    /// whatever the build, nor when a Windows or Mac game folder was renamed to it.
    #[test]
    fn a_game_folder_called_game_does_not_name_its_parent() {
        let tree = Tree::new();
        let parent = tree.folder("Games");
        let game = tree.folder("Games/game");
        mark(&game, APP);
        for linux in [false, true] {
            assert!(is_own_folder(&game, APP, Some("Game"), true, linux));
            assert!(!is_own_folder(&parent, APP, Some("Game"), true, linux));
        }
        assert!(!own(&parent));
    }

    #[test]
    fn a_missing_path_a_file_and_a_root_are_refused() {
        let tree = Tree::new();
        assert!(!own(&tree.0.path().join(NAME)));
        let file = tree.0.path().join(NAME);
        write(&file, "a file");
        assert!(!own(&file));
        let root = tree.0.path().ancestors().last().unwrap().to_path_buf();
        assert!(!own(&root), "{root:?}");
    }

    /// A folder that cannot be listed may hold anything: its name is not enough.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_listed_is_not_taken_on_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let tree = Tree::new();
        let folder = tree.folder(NAME);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o300)).unwrap();
        // A privileged user lists it all the same, and then there is nothing to test.
        let listed = fs::read_dir(&folder).is_ok();
        let taken = own(&folder);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(listed || !taken);
    }
}
