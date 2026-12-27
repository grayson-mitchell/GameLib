//! Whether a folder is a GOG game's own, asked before `gog_change_install_path` records a path the user picked
//! (quick 261227-hqf).
//!
//! `gog_uninstall` deletes the recorded folder as a whole, and its guard does not know an ordinary parent such as
//! `D:\Games`. So a picked folder is recorded only on evidence, and everything that cannot be read counts against it.
//! A move does not ask: it records the folder it just filled.
//!
//! The evidence is the folder's GOG file, in one of the places the pinned gogdl (v1.3.0, `gogdl/imports.py`) looks when
//! it imports: `goggame-<id>.info` in the folder (a Windows build), in `Contents/Resources` (a Mac build) or in `game` (a
//! Linux build, and looked for there for a Linux build only), or the Linux installer's `gameinfo`, whose fifth line is the game's id. A folder with no GOG file at all
//! (an old Linux build has a short `gameinfo`) is the game's when it bears GOG's folder name for it and is not a parent
//! of a game folder.
//!
//! The recorded install path is deliberately no evidence: its last part can be that of a shared folder (`D:\Games`).

use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

use gamelib_safety::safe_path::{fold_key, is_fs_root};

/// The folders under an install that hold `goggame-<id>.info`: the install itself, a Mac bundle's resources, a Linux
/// install's game folder. The Linux one is last.
const MARKER_PLACES: [&[&str]; 3] = [&[], &["Contents", "Resources"], &["game"]];
/// The most of a `gameinfo` that is read: its first five lines are a title, two versions, a language and the id.
const GAMEINFO_READ_BOUND: u64 = 4096;

/// What the GOG files of a folder say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Markers {
    /// This game's own.
    Own,
    /// Only another GOG game's.
    Other,
    /// No GOG file that names a game.
    Absent,
    /// A place could not be read, so another game's file may be there.
    Unknown,
}

/// The fifth line of the folder's `gameinfo`, when it has a `gameinfo` with one that is not empty. `Err` is a `gameinfo`
/// that could not be read.
fn gameinfo_id(dir: &Path) -> std::io::Result<Option<String>> {
    let path = dir.join("gameinfo");
    match fs::metadata(&path) {
        // Only a plain file is opened: opening a pipe would wait for a writer.
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)?
        .take(GAMEINFO_READ_BOUND)
        .read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .nth(4)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string))
}

/// Whether `place` holds any `goggame-<id>.info`. A place that is not there holds none.
fn holds_a_game_file(place: &Path) -> std::io::Result<bool> {
    match fs::metadata(place) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    for entry in fs::read_dir(place)? {
        let name = entry?.file_name().to_string_lossy().to_ascii_lowercase();
        if name.starts_with("goggame-") && name.ends_with(".info") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What the GOG files of `dir` say about the game `app`, looking for `goggame-<id>.info` under each of `places`.
fn markers_of(dir: &Path, app: &str, places: &[&[&str]]) -> Markers {
    let places: Vec<_> = places
        .iter()
        .map(|parts| {
            parts
                .iter()
                .fold(dir.to_path_buf(), |path, part| path.join(part))
        })
        .collect();
    let gameinfo = gameinfo_id(dir);
    let own_file = format!("goggame-{app}.info");
    if places.iter().any(|place| place.join(&own_file).is_file())
        || matches!(&gameinfo, Ok(Some(id)) if id == app)
    {
        return Markers::Own;
    }
    let mut unknown = false;
    match gameinfo {
        Ok(Some(_)) => return Markers::Other,
        Ok(None) => {}
        Err(_) => unknown = true,
    }
    for place in &places {
        match holds_a_game_file(place) {
            Ok(true) => return Markers::Other,
            Ok(false) => {}
            Err(_) => unknown = true,
        }
    }
    if unknown {
        Markers::Unknown
    } else {
        Markers::Absent
    }
}

/// Whether a direct subfolder of `dir` bears the game's folder name or holds a GOG file of its own, or `dir` cannot be
/// listed: the game would then be inside `dir`, not be `dir`.
fn may_be_a_parent(dir: &Path, app: &str, name: &[String], insensitive: bool) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if fold_key(Path::new(&entry.file_name()), insensitive) == name
            || markers_of(&path, app, &MARKER_PLACES) != Markers::Absent
        {
            return true;
        }
    }
    false
}

/// Whether `path` is shown to be the folder of the game `app`, whose library folder name is `folder_name` (empty or
/// `None` when the library has none). It is an existing folder, not a filesystem root, that either holds this game's GOG
/// file, or holds no GOG file that names a game, bears the folder name and is not a parent of a game folder.
/// `insensitive` is whether the target platform folds case in a path, `linux_build` whether the installed build is the
/// Linux one. Touches only the disk.
pub fn is_own_folder(
    path: &Path,
    app: &str,
    folder_name: Option<&str>,
    insensitive: bool,
    linux_build: bool,
) -> bool {
    if is_fs_root(path) || !path.is_dir() {
        return false;
    }
    let name = folder_name
        .filter(|name| !name.is_empty())
        .map(|name| fold_key(Path::new(name), insensitive));
    // A file under `game` is the folder's own only where a Linux build keeps it. A game whose folder is itself called
    // `game` (by the library, or renamed to that) would otherwise name the folder above it the game's.
    let places: &[&[&str]] =
        if linux_build && name != Some(fold_key(Path::new("game"), insensitive)) {
            &MARKER_PLACES
        } else {
            &MARKER_PLACES[..2]
        };
    match markers_of(path, app, places) {
        Markers::Own => true,
        Markers::Other | Markers::Unknown => false,
        Markers::Absent => name.is_some_and(|name| {
            path.file_name()
                .is_some_and(|last| fold_key(Path::new(last), insensitive) == name)
                && !may_be_a_parent(path, app, &name, insensitive)
        }),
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

        // A short one names no game, so the folder name decides.
        write(&named.join("gameinfo"), "Oracle Quest\n1.0\n");
        assert!(own(&named));
        write(&renamed.join("gameinfo"), "Oracle Quest\n1.0\n");
        assert!(!own(&renamed));
    }

    /// The game's own file wins over a second game file beside it (a DLC has its own).
    #[test]
    fn a_folder_with_the_games_file_and_a_dlcs_is_the_games() {
        let tree = Tree::new();
        let folder = tree.folder("My copy");
        mark(&folder, APP);
        mark(&folder, OTHER);
        assert!(own(&folder));
    }

    #[test]
    fn the_folder_name_folds_case_only_where_the_platform_does() {
        let tree = Tree::new();
        let folder = tree.folder("oracle quest");
        let named = |name, insensitive| is_own_folder(&folder, APP, name, insensitive, true);
        assert!(named(Some(NAME), true));
        assert!(!named(Some(NAME), false));
        assert!(named(Some("oracle quest"), false));
        assert!(!named(Some(""), true));
        assert!(!named(None, true));
    }

    /// A parent is refused: one that holds the game's folder by its name, and one that holds it under another name with
    /// its GOG file, although the parent bears the game's folder name.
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
