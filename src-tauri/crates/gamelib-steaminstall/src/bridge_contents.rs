//! What a bridge bottle holds beyond the game GameLib installed (quick 261231-cdj): the one read-only scan that
//! every path asks before it deletes a `GameLibSteamBridge-<appId>` bottle, its report, and the rule that
//! compares the report the user saw with what is there right before the deletion.
//!
//! **What a normal bridge bottle holds**, and so what is never reported. Names are compared with
//! [`fold_key`] (case and Unicode form ignored). Links are never followed and never reported: deleting the
//! bottle does not delete what they point to.
//!
//! | Folder | Normal, not reported | Looked into | Everything else |
//! | --- | --- | --- | --- |
//! | the bottle | all of it but `drive_c` | `drive_c` | never reported |
//! | `drive_c` | `windows`, `ProgramData`, loose files | `Program Files`, `Program Files (x86)`, `users` | a folder that is not empty |
//! | `Program Files`, `Program Files (x86)` | [`PROGRAM_FILES_NORMAL`], loose files | `Steam` | a folder that is not empty |
//! | `Steam`, in both | [`STEAM_NORMAL`], loose files | `steamapps` | a folder that is not empty |
//! | `steamapps` | [`STEAMAPPS_NORMAL`], loose files | `common` | a folder that is not empty |
//! | `common` | the game's own folder (from its manifest), `Steamworks Shared`, `.DS_Store` | nothing | folders that are not empty, and files |
//! | `users/<name>` | loose files, `AppData` apart from `AppData/Local/Programs`, `Application Data`, `Local Settings`, `Temp` | every other folder, and `AppData/Local/Programs` | one of those that holds an `.exe` itself, and each child folder of it that holds one within 3 levels |
//!
//! Not looked into: `windows`, `ProgramData`, the rest of `AppData`, and the game's own folder (so mods inside
//! it are not named). Saves are not detected.
//!
//! The scan starts no process, writes nothing, ends within its limits ([`MAX_ENTRIES`], [`MAX_RESULTS`],
//! [`MAX_TIME`]) and logs nothing: the found names are the user's (T-28-04).

use std::ffi::{OsStr, OsString};
use std::fs::{self, FileType};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gamelib_safety::safe_path::fold_key;
use gamelib_steamfiles::acf::read_acf;
use gamelib_steampoll::acf_copies::top_level_segment;
use serde::{Deserialize, Serialize};

use crate::bridge_facts::{bottle_dir, bottle_steam_root, bridge_bottle_name_for};

/// The most directory entries one scan reads.
pub const MAX_ENTRIES: usize = 20_000;
/// The most paths one report holds.
pub const MAX_RESULTS: usize = 50;
/// The longest one scan runs.
pub const MAX_TIME: Duration = Duration::from_secs(2);
/// The longest path a report holds, in UTF-16 code units.
pub const MAX_PATH_UNITS: usize = 1024;
/// How many folder levels of a user's program folder are searched for an `.exe`.
const EXE_DEPTH: usize = 3;

/// The folders of `Program Files` and `Program Files (x86)` that a bridge bottle holds anyway.
pub const PROGRAM_FILES_NORMAL: [&str; 12] = [
    "Common Files",
    "Internet Explorer",
    "Windows Media Player",
    "Windows NT",
    "Microsoft XNA",
    "OpenAL",
    "AGEIA Technologies",
    "NVIDIA Corporation",
    "Microsoft.NET",
    "dotnet",
    "Reference Assemblies",
    "MSBuild",
];

/// The folders of a `Steam` folder that a bridge bottle holds anyway.
pub const STEAM_NORMAL: [&str; 21] = [
    "appcache",
    "bin",
    "clientui",
    "config",
    "controller_base",
    "depotcache",
    "dumps",
    "friends",
    "graphics",
    "legacycompat",
    "logs",
    "music",
    "package",
    "public",
    "resource",
    "servers",
    "skins",
    "steam",
    "steamui",
    "tenfoot",
    "userdata",
];

/// The folders of `steamapps` that hold no game: `gamelib-delta` is GameLib's own update journal.
pub const STEAMAPPS_NORMAL: [&str; 4] = ["downloading", "temp", "shadercache", "gamelib-delta"];

/// What a scan found. `found` holds paths relative to the bottle, `/`-separated and sorted, as
/// `drive_c/Games/Foo`. `complete: false` means that not everything could be checked.
///
/// The `Debug` impl is hand-written (T-28-04): the paths are the user's.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleContents {
    pub found: Vec<String>,
    pub complete: bool,
}

impl std::fmt::Debug for BottleContents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BottleContents")
            .field("found", &self.found.len())
            .field("complete", &self.complete)
            .finish()
    }
}

impl BottleContents {
    /// Nothing beyond the game, and everything was checked. Also the report of a caller that shows none: it may
    /// delete only a bottle that scans like this.
    pub fn nothing() -> BottleContents {
        BottleContents {
            found: Vec::new(),
            complete: true,
        }
    }

    /// Nothing could be checked.
    pub fn unchecked() -> BottleContents {
        BottleContents {
            found: Vec::new(),
            complete: false,
        }
    }

    /// Whether everything was checked and nothing was found.
    pub fn is_clean(&self) -> bool {
        self.complete && self.found.is_empty()
    }

    /// Whether this report could have come from a scan: at most [`MAX_RESULTS`] paths of at most
    /// [`MAX_PATH_UNITS`] each.
    pub fn within_bounds(&self) -> bool {
        self.found.len() <= MAX_RESULTS
            && self
                .found
                .iter()
                .all(|path| path.encode_utf16().count() <= MAX_PATH_UNITS)
    }

    /// The rule for deleting a bottle, where `self` is the report the user saw and `now` is the scan made right
    /// before the deletion: everything found now was in the report, and the scan is complete now or the user was
    /// told that it was not. So content that went away since is fine, and content that is new refuses.
    pub fn allows_deleting(&self, now: &BottleContents) -> bool {
        // Counted, not only looked up: two names that are shown alike are two finds.
        let times = |list: &[String], path: &String| list.iter().filter(|p| *p == path).count();
        (now.complete || !self.complete)
            && now
                .found
                .iter()
                .all(|path| times(&now.found, path) <= times(&self.found, path))
    }
}

/// The limits of one scan.
#[derive(Clone, Copy)]
struct Limits {
    entries: usize,
    results: usize,
    time: Duration,
}

const LIMITS: Limits = Limits {
    entries: MAX_ENTRIES,
    results: MAX_RESULTS,
    time: MAX_TIME,
};

/// Scans the bridge bottle of `app_id` under `home`. An app id that is not numeric has no bridge bottle, and a
/// bottle that does not exist holds nothing.
pub fn scan_bridge_bottle(home: &Path, app_id: &str) -> BottleContents {
    scan_within(home, app_id, LIMITS)
}

/// `path` within [`MAX_PATH_UNITS`], and whether it had to be cut.
fn cut(mut path: String) -> (String, bool) {
    let mut units = 0;
    let end = path.char_indices().find_map(|(at, c)| {
        units += c.len_utf16();
        (units > MAX_PATH_UNITS).then_some(at)
    });
    if let Some(end) = end {
        path.truncate(end);
    }
    (path, end.is_some())
}

/// [`scan_bridge_bottle`] with its limits as arguments (a test's own).
fn scan_within(home: &Path, app_id: &str, limits: Limits) -> BottleContents {
    let Some(name) = bridge_bottle_name_for(app_id) else {
        return BottleContents::nothing();
    };
    let bottle = bottle_dir(home, &name);
    let drive_c = bottle.join("drive_c");
    for folder in [&bottle, &drive_c] {
        match fs::symlink_metadata(folder) {
            Ok(meta) if meta.is_dir() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return BottleContents::nothing(),
            // A link, something else than a folder, or a folder that cannot be looked at.
            _ => return BottleContents::unchecked(),
        }
    }
    let mut scan = Scan {
        entries_left: limits.entries,
        max_results: limits.results,
        deadline: Instant::now() + limits.time,
        found: Vec::new(),
        complete: true,
        halted: false,
    };
    let own = match own_folder(home, &name, app_id) {
        Manifest::Names(own) => Some(own),
        Manifest::Missing => None,
        // Not knowing which folder is the game's, every folder of `common` is named.
        Manifest::Unreadable => {
            scan.complete = false;
            None
        }
    };
    scan.drive_c(&drive_c, own.as_ref());
    scan.found.sort();
    BottleContents {
        found: scan.found,
        complete: scan.complete,
    }
}

/// The folder GameLib installed the game in: `drive_c/<program_files>/Steam/steamapps/common/<installdir>`.
struct OwnFolder {
    program_files: String,
    installdir: String,
}

/// What the game's manifest in the bottle says about its folder.
enum Manifest {
    Missing,
    Unreadable,
    Names(OwnFolder),
}

/// The game's own folder, read from the manifest the install path reads (`bottle_steam_root`). A manifest behind
/// a link is not read. The `installdir` is only ever compared with listed names, never joined to a path.
fn own_folder(home: &Path, bottle_name: &str, app_id: &str) -> Manifest {
    let drive_c = bottle_dir(home, bottle_name).join("drive_c");
    let steam_root = bottle_steam_root(home, bottle_name);
    let manifest = steam_root
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    let Ok(below) = manifest.strip_prefix(&drive_c) else {
        return Manifest::Unreadable;
    };
    let mut path: PathBuf = drive_c.clone();
    for part in below.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_symlink() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Manifest::Missing,
            _ => return Manifest::Unreadable,
        }
    }
    let read = read_acf(&manifest);
    if !read.exists {
        return Manifest::Missing;
    }
    let installdir = read
        .record
        .filter(|_| read.read_error.is_none())
        .and_then(|record| record.installdir);
    let program_files = steam_root
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned());
    match (installdir, program_files) {
        // One plain folder, and nothing that reduces to one.
        (Some(installdir), Some(program_files))
            if top_level_segment(&installdir).as_deref() == Some(installdir.as_str()) =>
        {
            Manifest::Names(OwnFolder {
                program_files,
                installdir,
            })
        }
        _ => Manifest::Unreadable,
    }
}

/// Whether two folder names are one by name: case and Unicode form ignored.
fn same(name: &OsStr, expected: &str) -> bool {
    fold_key(Path::new(name), true) == fold_key(Path::new(expected), true)
}

fn one_of(name: &OsStr, list: &[&str]) -> bool {
    list.iter().any(|expected| same(name, expected))
}

/// Whether a character would not be shown as itself: a control, a line or paragraph separator, or a mark that
/// changes the direction of the text around it.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061c}'
                | '\u{200e}'
                | '\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// One scan in progress. `halted` means a limit was hit and nothing more is read.
struct Scan {
    entries_left: usize,
    max_results: usize,
    deadline: Instant,
    found: Vec<String>,
    complete: bool,
    halted: bool,
}

/// One listed entry: its name and its own type, never that of what a link points to.
type Entry = (OsString, FileType);

impl Scan {
    fn halt(&mut self) {
        self.halted = true;
        self.complete = false;
    }

    /// Whether another read may be made.
    fn may_read(&mut self) -> bool {
        if !self.halted && Instant::now() >= self.deadline {
            self.halt();
        }
        !self.halted
    }

    /// Takes one entry off the budget. `false`, and halted, when none is left.
    fn count(&mut self) -> bool {
        match self.entries_left.checked_sub(1) {
            Some(left) => {
                self.entries_left = left;
                true
            }
            None => {
                self.halt();
                false
            }
        }
    }

    /// A read that failed. A folder that vanished during the scan is no error.
    fn failed(&mut self, error: &io::Error) {
        if error.kind() != io::ErrorKind::NotFound {
            self.complete = false;
        }
    }

    /// The entries of `dir`, sorted by name.
    fn list(&mut self, dir: &Path) -> Vec<Entry> {
        let mut entries = Vec::new();
        if !self.may_read() {
            return entries;
        }
        let read = match fs::read_dir(dir) {
            Ok(read) => read,
            Err(e) => {
                self.failed(&e);
                return entries;
            }
        };
        for item in read {
            if !self.may_read() || !self.count() {
                break;
            }
            match item.and_then(|item| Ok((item.file_name(), item.file_type()?))) {
                Ok(entry) => entries.push(entry),
                Err(e) => self.failed(&e),
            }
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    /// The folders of `dir`: a link to a folder is not one.
    fn folders(&mut self, dir: &Path) -> Vec<OsString> {
        self.list(dir)
            .into_iter()
            .filter(|(_, kind)| kind.is_dir())
            .map(|(name, _)| name)
            .collect()
    }

    /// Whether `dir` has at least one entry.
    fn holds_something(&mut self, dir: &Path) -> bool {
        if !self.may_read() {
            return false;
        }
        let first = fs::read_dir(dir).and_then(|mut read| read.next().transpose());
        match first {
            Ok(None) => false,
            Ok(Some(_)) => {
                self.count();
                true
            }
            Err(e) => {
                self.failed(&e);
                false
            }
        }
    }

    /// Whether `dir` holds an `.exe` within `levels` folder levels.
    fn holds_exe(&mut self, dir: &Path, levels: usize) -> bool {
        let entries = self.list(dir);
        entries.iter().any(is_program)
            || (levels > 1
                && entries
                    .iter()
                    .filter(|(_, kind)| kind.is_dir())
                    .any(|(name, _)| self.holds_exe(&dir.join(name), levels - 1)))
    }

    /// Adds the entry at `parts` below the bottle to the report.
    fn report(&mut self, parts: &[&OsStr]) {
        if self.found.len() >= self.max_results {
            self.halt();
            return;
        }
        let shown: Vec<String> = parts
            .iter()
            .map(|part| {
                part.to_string_lossy()
                    .chars()
                    .map(|c| if hidden(c) { '\u{fffd}' } else { c })
                    .collect()
            })
            .collect();
        let (path, was_cut) = cut(shown.join("/"));
        self.complete &= !was_cut;
        self.found.push(path);
    }

    /// Reports the folder `dir`, at `parts`, when it is not empty.
    fn report_if_holds(&mut self, dir: &Path, parts: &[&OsStr]) {
        if self.holds_something(dir) {
            self.report(parts);
        }
    }

    fn drive_c(&mut self, drive_c: &Path, own: Option<&OwnFolder>) {
        let top = OsStr::new("drive_c");
        for name in self.folders(drive_c) {
            let dir = drive_c.join(&name);
            if one_of(&name, &["windows", "ProgramData"]) {
                continue;
            }
            if one_of(&name, &["Program Files", "Program Files (x86)"]) {
                let own = own.filter(|own| same(&name, &own.program_files));
                self.program_files(&dir, &[top, &name], own);
            } else if same(&name, "users") {
                self.users(&dir, &[top, &name]);
            } else {
                self.report_if_holds(&dir, &[top, &name]);
            }
        }
    }

    fn program_files(&mut self, dir: &Path, at: &[&OsStr], own: Option<&OwnFolder>) {
        for name in self.folders(dir) {
            if one_of(&name, &PROGRAM_FILES_NORMAL) {
                continue;
            }
            let parts = [at, &[&name]].concat();
            if same(&name, "Steam") {
                self.steam(&dir.join(&name), &parts, own);
            } else {
                self.report_if_holds(&dir.join(&name), &parts);
            }
        }
    }

    fn steam(&mut self, dir: &Path, at: &[&OsStr], own: Option<&OwnFolder>) {
        for name in self.folders(dir) {
            if one_of(&name, &STEAM_NORMAL) {
                continue;
            }
            let parts = [at, &[&name]].concat();
            if same(&name, "steamapps") {
                self.steamapps(&dir.join(&name), &parts, own);
            } else {
                self.report_if_holds(&dir.join(&name), &parts);
            }
        }
    }

    fn steamapps(&mut self, dir: &Path, at: &[&OsStr], own: Option<&OwnFolder>) {
        for name in self.folders(dir) {
            if one_of(&name, &STEAMAPPS_NORMAL) {
                continue;
            }
            let parts = [at, &[&name]].concat();
            if same(&name, "common") {
                self.common(&dir.join(&name), &parts, own);
            } else {
                self.report_if_holds(&dir.join(&name), &parts);
            }
        }
    }

    fn common(&mut self, dir: &Path, at: &[&OsStr], own: Option<&OwnFolder>) {
        for (name, kind) in self.list(dir) {
            let parts = [at, &[&name]].concat();
            if kind.is_dir() {
                let is_own = own.is_some_and(|own| same(&name, &own.installdir));
                if !is_own && !same(&name, "Steamworks Shared") {
                    self.report_if_holds(&dir.join(&name), &parts);
                }
            } else if !kind.is_symlink() && !same(&name, ".DS_Store") {
                self.report(&parts);
            }
        }
    }

    fn users(&mut self, dir: &Path, at: &[&OsStr]) {
        for user in self.folders(dir) {
            let home = dir.join(&user);
            for name in self.folders(&home) {
                let parts = [at, &[&user, &name]].concat();
                if same(&name, "AppData") {
                    self.local_programs(&home.join(&name), &parts);
                } else if !one_of(&name, &["Application Data", "Local Settings", "Temp"]) {
                    self.program_folders(&home.join(&name), &parts);
                }
            }
        }
    }

    /// `AppData/Local/Programs`, the one place in `AppData` that holds installed programs.
    fn local_programs(&mut self, app_data: &Path, at: &[&OsStr]) {
        for local in self.folders(app_data) {
            if !same(&local, "Local") {
                continue;
            }
            let dir = app_data.join(&local);
            for programs in self.folders(&dir) {
                if same(&programs, "Programs") {
                    let parts = [at, &[&local, &programs]].concat();
                    self.program_folders(&dir.join(&programs), &parts);
                }
            }
        }
    }

    /// Reports `dir` itself when a program lies directly in it, and every child folder that holds one. A listed
    /// parent does not stand for its children: a folder that appears in it later must be a new entry.
    fn program_folders(&mut self, dir: &Path, at: &[&OsStr]) {
        let entries = self.list(dir);
        if entries.iter().any(is_program) {
            self.report(at);
        }
        for (name, _) in entries.iter().filter(|(_, kind)| kind.is_dir()) {
            if self.holds_exe(&dir.join(name), EXE_DEPTH) {
                self.report(&[at, &[name.as_os_str()]].concat());
            }
        }
    }
}

/// Whether an entry is a Windows program: a file ending in `.exe`, in any case.
fn is_program((name, kind): &Entry) -> bool {
    kind.is_file()
        && Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "440";

    struct Bottle {
        home: tempfile::TempDir,
    }

    impl Bottle {
        /// A ready bottle of [`APP`] with an empty `drive_c`.
        fn new() -> Bottle {
            let bottle = Bottle {
                home: tempfile::tempdir().unwrap(),
            };
            bottle.file("cxbottle.conf");
            bottle.dir("drive_c");
            bottle
        }

        fn root(&self) -> PathBuf {
            bottle_dir(self.home.path(), "GameLibSteamBridge-440")
        }

        fn path(&self, rel: &str) -> PathBuf {
            rel.split('/').fold(self.root(), |p, part| p.join(part))
        }

        fn dir(&self, rel: &str) {
            fs::create_dir_all(self.path(rel)).unwrap();
        }

        fn file(&self, rel: &str) {
            let path = self.path(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }

        /// The game's manifest, naming `installdir`, and its folder with one file.
        fn game(&self, installdir: &str) {
            self.manifest(&format!(
                "\"AppState\"\n{{\n\t\"appid\"\t\t\"440\"\n\t\"installdir\"\t\t\"{installdir}\"\n}}\n"
            ));
            self.file("drive_c/Program Files (x86)/Steam/steamapps/common/Hoard/hoard.exe");
        }

        fn manifest(&self, text: &str) {
            self.dir("drive_c/Program Files (x86)/Steam/steamapps");
            fs::write(
                self.path("drive_c/Program Files (x86)/Steam/steamapps/appmanifest_440.acf"),
                text,
            )
            .unwrap();
        }

        fn scan(&self) -> BottleContents {
            scan_bridge_bottle(self.home.path(), APP)
        }

        fn scan_limited(&self, limits: Limits) -> BottleContents {
            scan_within(self.home.path(), APP, limits)
        }
    }

    fn found(paths: &[&str]) -> BottleContents {
        BottleContents {
            found: paths.iter().map(|p| p.to_string()).collect(),
            complete: true,
        }
    }

    const STEAM: &str = "drive_c/Program Files (x86)/Steam";
    const COMMON: &str = "drive_c/Program Files (x86)/Steam/steamapps/common";

    /// Every normal entry of the module's table.
    fn seed_normal(b: &Bottle) {
        for file in [
            "system.reg",
            "user.reg",
            ".gamelib-restore/x",
            "gamelib-shared-redists.json",
            "dosdevices/x",
            "drive_c/vcredist.log",
            "drive_c/windows/system32/a.dll",
            "drive_c/ProgramData/Foo/a",
            "drive_c/users/crossover/loose.txt",
            "drive_c/users/crossover/AppData/Local/Game/save.exe",
            "drive_c/users/crossover/AppData/Roaming/Game/a.exe",
            "drive_c/users/crossover/Application Data/Foo/a.exe",
            "drive_c/users/crossover/Local Settings/Foo/a.exe",
            "drive_c/users/crossover/Temp/Foo/a.exe",
            "drive_c/users/Public/Documents/notes/a.txt",
            // What Windows itself leaves directly in these: shortcuts and settings, no program.
            "drive_c/users/crossover/Desktop/Steam.lnk",
            "drive_c/users/crossover/Start Menu/desktop.ini",
            "drive_c/users/Public/Desktop/Steam.lnk",
        ] {
            b.file(file);
        }
        for pf in ["drive_c/Program Files", "drive_c/Program Files (x86)"] {
            b.file(&format!("{pf}/desktop.ini"));
            for name in PROGRAM_FILES_NORMAL {
                b.file(&format!("{pf}/{name}/a.dll"));
            }
            b.file(&format!("{pf}/Steam/steam.dll"));
            for name in STEAM_NORMAL {
                b.file(&format!("{pf}/Steam/{name}/a"));
            }
            b.file(&format!("{pf}/Steam/steamapps/libraryfolders.vdf"));
            for name in STEAMAPPS_NORMAL {
                b.file(&format!("{pf}/Steam/steamapps/{name}/a"));
            }
        }
        b.file(&format!("{COMMON}/Steamworks Shared/_CommonRedist/a.exe"));
        b.file(&format!("{COMMON}/.DS_Store"));
    }

    #[test]
    fn a_normal_bottle_reports_nothing_and_is_complete() {
        let b = Bottle::new();
        seed_normal(&b);
        b.game("Hoard");
        // CrossOver's links to the Mac's own folders.
        #[cfg(unix)]
        {
            let mac = tempfile::tempdir().unwrap();
            fs::create_dir_all(mac.path().join("Game")).unwrap();
            fs::write(mac.path().join("Game/a.exe"), "x").unwrap();
            for name in ["Documents", "Downloads", "Music", "Pictures", "Videos"] {
                std::os::unix::fs::symlink(
                    mac.path(),
                    b.path(&format!("drive_c/users/crossover/{name}")),
                )
                .unwrap();
            }
            assert_eq!(b.scan(), found(&[]));
        }
        assert_eq!(b.scan(), found(&[]));
    }

    #[test]
    fn what_was_put_into_common_is_named_in_either_program_files_root() {
        let b = Bottle::new();
        b.game("Hoard");
        b.file(&format!("{COMMON}/Hoard Modded/hoard.exe"));
        b.file(&format!("{COMMON}/mods.zip"));
        // The same folder name in the other root is not the install.
        b.file("drive_c/Program Files/Steam/steamapps/common/Hoard/hoard.exe");
        assert_eq!(
            b.scan(),
            found(&[
                "drive_c/Program Files (x86)/Steam/steamapps/common/Hoard Modded",
                "drive_c/Program Files (x86)/Steam/steamapps/common/mods.zip",
                "drive_c/Program Files/Steam/steamapps/common/Hoard",
            ])
        );
    }

    #[test]
    fn folders_outside_the_normal_ones_are_named_and_empty_ones_are_not() {
        let b = Bottle::new();
        b.game("Hoard");
        b.file("drive_c/Games/Foo/foo.exe");
        b.file("drive_c/Portable/a.txt");
        b.file("drive_c/Program Files/Ubisoft/Ubisoft Game Launcher/upc.exe");
        b.file(&format!("{STEAM}/mods/a"));
        b.file(&format!("{STEAM}/steamapps/workshop/a"));
        for empty in [
            "drive_c/Empty",
            "drive_c/Program Files/Empty",
            "drive_c/Program Files (x86)/Steam/Empty",
            "drive_c/Program Files (x86)/Steam/steamapps/Empty",
            "drive_c/Program Files (x86)/Steam/steamapps/common/Empty",
        ] {
            b.dir(empty);
        }
        assert_eq!(
            b.scan(),
            found(&[
                "drive_c/Games",
                "drive_c/Portable",
                "drive_c/Program Files (x86)/Steam/mods",
                "drive_c/Program Files (x86)/Steam/steamapps/workshop",
                "drive_c/Program Files/Ubisoft",
            ])
        );
    }

    #[test]
    fn a_users_program_folder_is_named_when_it_holds_an_exe_within_three_levels() {
        let b = Bottle::new();
        b.file("drive_c/users/x/Documents/Foo/bin/foo.exe");
        b.file("drive_c/users/x/Documents/My Games/Bar/save.dat");
        b.file("drive_c/users/x/Desktop/Third/a/b/THIRD.EXE");
        b.file("drive_c/users/x/Desktop/Deep/a/b/c/deep.exe");
        b.file("drive_c/users/x/AppData/Local/Programs/Tool/tool.exe");
        assert_eq!(
            b.scan(),
            found(&[
                "drive_c/users/x/AppData/Local/Programs/Tool",
                "drive_c/users/x/Desktop/Third",
                "drive_c/users/x/Documents/Foo",
            ])
        );
    }

    /// CR-01: a game that lies directly in a user's folder is named by that folder, and a listed folder never
    /// hides the program folders inside it.
    #[test]
    fn a_users_folder_that_directly_holds_an_exe_is_named_and_so_are_its_program_folders() {
        let b = Bottle::new();
        b.file("drive_c/users/crossover/MyGame/MyGame.exe");
        b.file("drive_c/users/crossover/MyGame/MyGame_Data/level0");
        b.file("drive_c/users/crossover/MyGame/Mods/Other/other.exe");
        b.file("drive_c/users/x/Desktop/game.exe");
        b.file("drive_c/users/x/Desktop/Third/third.exe");
        b.file("drive_c/users/x/AppData/Local/Programs/LOOSE.EXE");
        assert_eq!(
            b.scan(),
            found(&[
                "drive_c/users/crossover/MyGame",
                "drive_c/users/crossover/MyGame/Mods",
                "drive_c/users/x/AppData/Local/Programs",
                "drive_c/users/x/Desktop",
                "drive_c/users/x/Desktop/Third",
            ])
        );
    }

    #[test]
    fn no_bottle_and_no_drive_c_hold_nothing() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(scan_bridge_bottle(home.path(), APP), found(&[]));
        let b = Bottle::new();
        // Moved out of the bottle: this crate deletes no tree, its tests included.
        let away = tempfile::tempdir().unwrap();
        fs::rename(b.path("drive_c"), away.path().join("drive_c")).unwrap();
        assert_eq!(b.scan(), found(&[]));
        // An app id that names no bridge bottle.
        assert_eq!(scan_bridge_bottle(home.path(), "../440"), found(&[]));
    }

    #[cfg(unix)]
    #[test]
    fn a_bottle_or_a_drive_c_that_is_a_link_is_not_checked() {
        let elsewhere = tempfile::tempdir().unwrap();
        fs::create_dir_all(elsewhere.path().join("drive_c/Games/Foo")).unwrap();
        let b = Bottle::new();
        let away = tempfile::tempdir().unwrap();
        fs::rename(b.path("drive_c"), away.path().join("drive_c")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path().join("drive_c"), b.path("drive_c")).unwrap();
        assert_eq!(b.scan(), BottleContents::unchecked());
        fs::rename(b.root(), away.path().join("bottle")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), b.root()).unwrap();
        assert_eq!(b.scan(), BottleContents::unchecked());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_makes_the_report_incomplete_and_the_rest_is_still_named() {
        use std::os::unix::fs::PermissionsExt;
        let b = Bottle::new();
        b.game("Hoard");
        b.file("drive_c/Closed/a");
        b.file("drive_c/Games/Foo/foo.exe");
        let closed = b.path("drive_c/Closed");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it anyway: there is nothing to test then.
        if fs::read_dir(&closed).is_ok() {
            return;
        }
        let report = b.scan();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!report.complete);
        assert_eq!(report.found, ["drive_c/Games"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_bottle_is_neither_followed_nor_named() {
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(outside.path().join("MARKER/bin")).unwrap();
        fs::write(outside.path().join("MARKER/bin/a.exe"), "x").unwrap();
        let b = Bottle::new();
        b.game("Hoard");
        std::os::unix::fs::symlink(outside.path(), b.path(&format!("{COMMON}/Linked"))).unwrap();
        std::os::unix::fs::symlink(outside.path(), b.path("drive_c/Linked")).unwrap();
        b.dir("drive_c/users/x/Documents");
        std::os::unix::fs::symlink(outside.path(), b.path("drive_c/users/x/Documents/Linked"))
            .unwrap();
        assert_eq!(b.scan(), found(&[]));
    }

    #[cfg(unix)]
    #[test]
    fn a_manifest_reached_through_a_link_is_not_trusted() {
        let outside = tempfile::tempdir().unwrap();
        let b = Bottle::new();
        b.game("Hoard");
        let manifest = b.path(&format!("{STEAM}/steamapps/appmanifest_440.acf"));
        let moved = outside.path().join("appmanifest_440.acf");
        fs::rename(&manifest, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &manifest).unwrap();
        let report = b.scan();
        assert!(!report.complete);
        assert_eq!(report.found, [format!("{COMMON}/Hoard")]);
    }

    #[test]
    fn every_limit_hit_makes_the_report_incomplete() {
        let b = Bottle::new();
        b.game("Hoard");
        b.file("drive_c/Games/a");
        b.file("drive_c/More/a");
        let entries = b.scan_limited(Limits {
            entries: 2,
            ..LIMITS
        });
        assert!(!entries.complete);
        let results = b.scan_limited(Limits {
            results: 1,
            ..LIMITS
        });
        assert!(!results.complete);
        assert_eq!(results.found, ["drive_c/Games"]);
        let time = b.scan_limited(Limits {
            time: Duration::ZERO,
            ..LIMITS
        });
        assert_eq!(time, BottleContents::unchecked());
        assert_eq!(b.scan(), found(&["drive_c/Games", "drive_c/More"]));
    }

    #[test]
    fn a_missing_manifest_names_everything_in_common_and_stays_complete() {
        let b = Bottle::new();
        b.file(&format!("{COMMON}/Hoard/hoard.exe"));
        assert_eq!(
            b.scan(),
            found(&["drive_c/Program Files (x86)/Steam/steamapps/common/Hoard"])
        );
    }

    #[test]
    fn a_manifest_that_does_not_name_one_folder_names_everything_and_is_incomplete() {
        let manifests = [
            "not a manifest {{{".to_string(),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"440\"\n}\n".to_string(),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"..\"\n}\n".to_string(),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"Hoard/Deeper\"\n}\n".to_string(),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"Hoard/\"\n}\n".to_string(),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"\"\n}\n".to_string(),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\".\"\n}\n".to_string(),
        ];
        for manifest in manifests {
            let b = Bottle::new();
            b.file(&format!("{COMMON}/Hoard/hoard.exe"));
            b.manifest(&manifest);
            let report = b.scan();
            assert!(!report.complete, "{manifest:?}");
            assert_eq!(report.found, [format!("{COMMON}/Hoard")], "{manifest:?}");
        }
    }

    #[test]
    fn case_and_unicode_form_of_a_normal_name_or_the_own_folder_do_not_matter() {
        let b = Bottle::new();
        // The manifest names the composed form, the folder on disk is decomposed and upper case.
        b.manifest("\"AppState\"\n{\n\t\"installdir\"\t\t\"Caf\u{e9}\"\n}\n");
        b.file(&format!("{COMMON}/CAFE\u{301}/a.exe"));
        b.file(&format!("{COMMON}/steamworks shared/a.exe"));
        b.file("drive_c/WINDOWS/a");
        b.file("drive_c/program files/COMMON FILES/a");
        b.file("drive_c/users/x/APPDATA/roaming/Game/a.exe");
        assert_eq!(b.scan(), found(&[]));
    }

    #[cfg(unix)]
    #[test]
    fn control_and_bidi_characters_in_a_name_are_replaced() {
        let b = Bottle::new();
        b.file("drive_c/a\u{202e}b\nc/x");
        assert_eq!(b.scan(), found(&["drive_c/a\u{fffd}b\u{fffd}c"]));
    }

    /// No real folder name makes a reported path this long, so the cut is tested by itself.
    #[test]
    fn a_path_over_the_bound_is_cut_at_a_whole_character() {
        assert_eq!(
            cut("drive_c/A".to_string()),
            ("drive_c/A".to_string(), false)
        );
        let at = "x".repeat(MAX_PATH_UNITS);
        assert_eq!(cut(at.clone()), (at.clone(), false));
        assert_eq!(cut(format!("{at}y")), (at, true));
        // A character of two units does not end up half in.
        let odd = "x".repeat(MAX_PATH_UNITS - 1);
        assert_eq!(cut(format!("{odd}\u{1f600}")), (odd, true));
    }

    #[test]
    fn a_report_allows_deleting_only_what_it_showed() {
        let shown = found(&["drive_c/A", "drive_c/B"]);
        let partial = BottleContents {
            complete: false,
            ..shown.clone()
        };
        // Equal, and less than shown.
        assert!(shown.allows_deleting(&shown));
        assert!(shown.allows_deleting(&found(&["drive_c/B"])));
        assert!(shown.allows_deleting(&found(&[])));
        // More than shown.
        assert!(!shown.allows_deleting(&found(&["drive_c/A", "drive_c/C"])));
        assert!(!shown.allows_deleting(&found(&["drive_c/A", "drive_c/A"])));
        assert!(!BottleContents::nothing().allows_deleting(&found(&["drive_c/A"])));
        // Incomplete now, and the user was not told.
        assert!(!shown.allows_deleting(&partial));
        assert!(!BottleContents::nothing().allows_deleting(&BottleContents::unchecked()));
        // The user was told.
        assert!(partial.allows_deleting(&partial));
        assert!(partial.allows_deleting(&shown));
        assert!(!partial.allows_deleting(&found(&["drive_c/C"])));
        assert!(BottleContents::unchecked().allows_deleting(&BottleContents::unchecked()));
    }

    #[test]
    fn the_bounds_and_the_debug_form() {
        assert!(found(&["x"; MAX_RESULTS]).within_bounds());
        assert!(!found(&["x"; MAX_RESULTS + 1]).within_bounds());
        let long = "x".repeat(MAX_PATH_UNITS + 1);
        assert!(!found(&[long.as_str()]).within_bounds());
        assert_eq!(
            format!("{:?}", found(&["drive_c/SECRET"])),
            "BottleContents { found: 1, complete: true }"
        );
        assert!(serde_json::from_str::<BottleContents>(
            r#"{"found":[],"complete":true,"extra":1}"#
        )
        .is_err());
        assert!(serde_json::from_str::<BottleContents>(r#"{"found":[]}"#).is_err());
    }
}
