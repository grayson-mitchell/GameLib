//! What an interrupted move left at the destination its record names (quick 261230-l01): the Install tab's line about it
//! and its removal, on the user's word or when the game is uninstalled.
//!
//! The record ([`crate::move_record`]) is plain JSON in the app data folder: it can be stale or edited, so what it names
//! is looked at before anything is said about it, and every question about which folders overlap goes to
//! `gamelib-safety`. No path is compared here as text.

use std::path::{Path, PathBuf};

use gamelib_safety::remove::{check_removal, remove_tree};
use gamelib_safety::safe_path::{is_link_metadata, lexical_check, CaseMode};
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Known, Outcome, Reason, Request, Target, TargetKind};

use crate::move_install::{on_current_drive, put_back_missing, TREE_SIZE_ENTRY_CAP};
use crate::move_record::{unfinished_moves, HeldMove};

/// What stands at a record's destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftoverState {
    /// A real folder apart from the install folder: a leftover.
    There,
    /// Nothing, and the folder it would lie in is there: the record has nothing left to vouch for.
    Gone,
    /// Nothing is to be said or done: the disk may be unplugged, or what is there is not a folder of its own.
    Hidden,
}

/// What stands at the destination of `held`, for a game installed at `install_path` (`None` once it is uninstalled).
pub fn leftover_state(held: &HeldMove, install_path: Option<&str>) -> LeftoverState {
    match look(&held.to) {
        Ok(None) => LeftoverState::Gone,
        Ok(Some(folder)) => match install_path {
            Some(install) if !apart_from(&folder, &held.to, install) => LeftoverState::Hidden,
            _ => LeftoverState::There,
        },
        Err(_) => LeftoverState::Hidden,
    }
}

/// What [`remove_leftover`] judges a leftover against. The caller reads it at the moment of the delete.
pub struct LeftoverGuard {
    /// Where the game is installed now, `None` once it is uninstalled.
    pub install_path: Option<String>,
    /// Every installed game, this one included; `None` when the stores could not be read.
    pub known_installs: Option<Vec<Known>>,
    /// The folders from settings and app paths.
    pub protected_roots: Vec<String>,
    /// What to delete inside the leftover, leaving the rest of it: an uninstall keeps the save folders there. `None`
    /// deletes the whole folder.
    pub entries: Option<Vec<String>>,
}

/// What a delete of a leftover ended as. A reason is one of a fixed set of words and names no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverRemoval {
    Removed,
    /// Nothing stood there any more.
    Gone,
    /// Nothing was deleted.
    Refused(String),
    /// The delete started and could not finish.
    Failed(String),
}

fn refused(reason: &str) -> LeftoverRemoval {
    LeftoverRemoval::Refused(reason.to_string())
}

/// The guard's word for the first item that did not get a `Yes`.
fn reason_of(reply: &[gamelib_safety::wire::Item]) -> String {
    reply
        .iter()
        .find(|item| item.verdict != Tri::Yes)
        .and_then(|item| serde_json::to_value(item.reason).ok())
        .and_then(|word| word.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".to_string())
}

/// The one delete of what an interrupted move left behind (D-02, D-04). It touches no record: the caller does.
///
/// 1. The destination is looked at without following it. Nothing there with its folder present is `Gone`; a link, or
///    anything but a real folder, is refused.
/// 2. `gamelib-safety` is asked about it, with the game itself among the known installs: it is refused when it is, holds
///    or lies in a known install, this game's own install folder or the destination of another game's unfinished move,
///    and when it is or holds a protected folder (while the game is installed, the folder the move took the files from
///    too). It is also refused when it holds the destination of another unfinished move of this game.
/// 3. While the game is installed, every file that only this folder holds goes back into the install folder
///    ([`put_back_missing`]), except what rsync had not finished, whose real file is in one of the two folders: that is
///    told by the date of this leftover's record, so with no record that vouches for it every file goes back. When the
///    put-back cannot finish, nothing is deleted.
/// 4. `remove_tree`, which checks everything again itself: of the whole folder, or of [`LeftoverGuard::entries`], each
///    held strictly inside it. No entries is `Removed` with nothing deleted.
pub fn remove_leftover(
    app_folder: &Path,
    held: &HeldMove,
    guard: &LeftoverGuard,
    stopped: &dyn Fn() -> bool,
) -> LeftoverRemoval {
    let folder = match look(&held.to) {
        Ok(Some(folder)) => folder,
        Ok(None) => return LeftoverRemoval::Gone,
        Err(reason) => return refused(reason),
    };
    let install = guard
        .install_path
        .clone()
        .filter(|path| !path.is_empty())
        .map(on_current_drive);
    let this_game =
        |other: &HeldMove| other.runner == held.runner && other.app_name == held.app_name;
    // Every record but this one: another game's into the very same folder counts too.
    let others: Vec<HeldMove> = unfinished_moves(app_folder)
        .into_iter()
        .filter(|other| !(this_game(other) && other.to == held.to))
        .collect();
    let request = request_for(held, guard, install.as_deref(), &others, &this_game);
    let verdict = check_removal(&request, CaseMode::Auto);
    if !verdict.overall.allows() {
        return LeftoverRemoval::Refused(reason_of(&verdict.items));
    }
    // Deleting a folder that holds another leftover would take files no put-back has looked for in their own places.
    if others
        .iter()
        .filter(|other| this_game(other) && !matches!(look(&other.to), Ok(None)))
        .any(|other| strictly_inside(&other.to, &held.to))
    {
        return refused("holds-another-leftover");
    }
    if let Some(install) = &install {
        if !std::fs::metadata(install).is_ok_and(|there| there.is_dir()) {
            return refused("install-missing");
        }
        let started = held.record(app_folder).started();
        if !put_back_missing(
            &folder,
            Path::new(install),
            TREE_SIZE_ENTRY_CAP,
            stopped,
            started,
        ) {
            return refused("put-back-incomplete");
        }
    }
    if stopped() {
        return refused("stopped");
    }
    let request = match &guard.entries {
        None => request,
        Some(entries) if entries.is_empty() => return LeftoverRemoval::Removed,
        Some(entries) => Request {
            targets: entries
                .iter()
                .enumerate()
                .map(|(index, path)| Target {
                    id: format!("leftover-{index}"),
                    path: path.clone(),
                    kind: TargetKind::GameInstall,
                    trust_root: Some(held.to.clone()),
                    executable: None,
                })
                .collect(),
            ..request
        },
    };
    let removed = remove_tree(&request, CaseMode::Auto);
    match removed.outcome {
        Outcome::Removed => LeftoverRemoval::Removed,
        Outcome::Refused => LeftoverRemoval::Refused(reason_of(&removed.items)),
        Outcome::Failed => LeftoverRemoval::Failed(reason_of(&removed.items)),
    }
}

/// What the guard is asked about the leftover. It has no `self_key`, so the game's own install is a known install too.
fn request_for(
    held: &HeldMove,
    guard: &LeftoverGuard,
    install: Option<&str>,
    others: &[HeldMove],
    this_game: &dyn Fn(&HeldMove) -> bool,
) -> Request {
    let known_installs = guard.known_installs.as_ref().map(|listed| {
        let listed = listed.iter().map(|known| Known {
            key: known.key.clone(),
            path: on_current_drive(known.path.clone()),
        });
        let own = install.map(|path| Known {
            key: format!("{}:{}", held.runner, held.app_name),
            path: path.to_string(),
        });
        let other_games = others
            .iter()
            .filter(|other| !this_game(other))
            .map(|other| Known {
                key: format!("{}:{}", other.runner, other.app_name),
                path: on_current_drive(other.to.clone()),
            });
        listed.chain(own).chain(other_games).collect()
    });
    let mut protected_roots: Vec<String> = guard
        .protected_roots
        .iter()
        .cloned()
        .map(on_current_drive)
        .collect();
    if let Some(install) = install {
        protected_roots.push(install.to_string());
        protected_roots.push(on_current_drive(held.from.clone()));
    }
    Request {
        targets: vec![Target {
            id: "leftover".to_string(),
            path: held.to.clone(),
            kind: TargetKind::GameInstall,
            trust_root: None,
            executable: None,
        }],
        known_installs,
        self_key: None,
        protected_roots,
    }
}

/// Whether the guard places `child` strictly inside the folder `parent`: asked with `parent` as the trust root.
fn strictly_inside(child: &str, parent: &str) -> bool {
    let request = Request {
        targets: vec![Target {
            id: "other-leftover".to_string(),
            path: child.to_string(),
            kind: TargetKind::GameInstall,
            trust_root: Some(parent.to_string()),
            executable: None,
        }],
        known_installs: Some(Vec::new()),
        self_key: None,
        protected_roots: Vec::new(),
    };
    check_removal(&request, CaseMode::Auto).overall.allows()
}

/// The destination `to` looked at without following it: `Some` for a real folder, `None` where nothing stands and the
/// folder it would lie in is there, and the reason for anything else.
fn look(to: &str) -> Result<Option<PathBuf>, &'static str> {
    // The checked path has no trailing separator, which would follow a link.
    let path = lexical_check(to).map_err(|reason| match reason {
        Reason::DotSegment => "dot-segment",
        _ => "not-absolute",
    })?;
    match std::fs::symlink_metadata(&path) {
        Ok(there) if is_link_metadata(&there) => Err("is-link"),
        Ok(there) if there.is_dir() => Ok(Some(path)),
        Ok(_) => Err("not-a-folder"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // With the folder it lies in absent too, the disk may only be unplugged.
            let parent_there = path
                .parent()
                .is_some_and(|parent| std::fs::metadata(parent).is_ok_and(|it| it.is_dir()));
            parent_there.then_some(None).ok_or("unreachable")
        }
        Err(_) => Err("unreadable"),
    }
}

/// Whether the guard finds the folder `to` apart from the install folder: neither is, holds or lies in the other. An
/// answer it cannot give counts as not apart.
fn apart_from(folder: &Path, to: &str, install: &str) -> bool {
    let Some(parent) = folder.parent() else {
        return false;
    };
    let request = Request {
        targets: vec![Target {
            id: "leftover".to_string(),
            path: to.to_string(),
            kind: TargetKind::GameInstall,
            // The guard wants a root to judge against, and one the target cannot hold: the folder it lies in.
            trust_root: Some(parent.to_string_lossy().into_owned()),
            executable: None,
        }],
        known_installs: Some(vec![Known {
            key: "install".to_string(),
            path: on_current_drive(install.to_string()),
        }]),
        self_key: None,
        protected_roots: Vec::new(),
    };
    check_removal(&request, CaseMode::Auto).overall.allows()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::move_record::MoveRecord;
    use std::collections::BTreeMap;
    use std::fs;

    fn held(to: &Path) -> HeldMove {
        HeldMove {
            id: "000000000000".to_string(),
            runner: "legendary".to_string(),
            app_name: "app".to_string(),
            from: "/x/old/app".to_string(),
            to: to.to_string_lossy().into_owned(),
        }
    }

    fn state(to: &Path, install: &Path) -> LeftoverState {
        leftover_state(&held(to), Some(&install.to_string_lossy()))
    }

    #[test]
    fn leftover_state_tells_a_folder_from_nothing_and_from_an_unplugged_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let install = root.join("Games/app");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(root.join("other/app")).unwrap();
        fs::write(root.join("other/file"), "x").unwrap();

        assert_eq!(
            state(&root.join("other/app"), &install),
            LeftoverState::There
        );
        assert_eq!(
            state(&root.join("other/gone"), &install),
            LeftoverState::Gone
        );
        assert_eq!(
            state(&root.join("unplugged/Games/app"), &install),
            LeftoverState::Hidden
        );
        assert_eq!(
            state(&root.join("other/file"), &install),
            LeftoverState::Hidden
        );
        assert_eq!(
            state(Path::new("other/app"), &install),
            LeftoverState::Hidden
        );
        assert_eq!(
            leftover_state(&held(&root.join("other/app")), None),
            LeftoverState::There
        );
    }

    #[cfg(unix)]
    #[test]
    fn leftover_state_hides_a_link_even_to_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("real")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();

        assert_eq!(
            state(&root.join("link"), &root.join("install")),
            LeftoverState::Hidden
        );
        let mut slashed = held(&root.join("link"));
        slashed.to.push('/');
        assert_eq!(leftover_state(&slashed, None), LeftoverState::Hidden);
    }

    #[test]
    fn leftover_state_hides_the_install_folder_what_is_in_it_and_what_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let install = root.join("Games/app");
        fs::create_dir_all(install.join("data")).unwrap();

        for overlapping in [install.clone(), install.join("data"), root.join("Games")] {
            assert_eq!(
                state(&overlapping, &install),
                LeftoverState::Hidden,
                "{overlapping:?}"
            );
        }
    }

    /// Every entry under `dir`: a file's bytes, a link's target, a folder's name.
    fn snapshot(dir: &Path) -> BTreeMap<PathBuf, String> {
        let mut out = BTreeMap::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let entry = entry.unwrap();
                let kind = entry.file_type().unwrap();
                let held = if kind.is_symlink() {
                    format!("link:{:?}", fs::read_link(entry.path()).unwrap())
                } else if kind.is_dir() {
                    pending.push(entry.path());
                    "folder".to_string()
                } else {
                    format!("file:{}", fs::read_to_string(entry.path()).unwrap())
                };
                out.insert(entry.path(), held);
            }
        }
        out
    }

    fn put(file: &Path, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// An installed game and what a move of it left in another folder, all under one temporary folder.
    struct Scene {
        _dir: tempfile::TempDir,
        root: PathBuf,
        install: PathBuf,
        left: PathBuf,
    }

    impl Scene {
        fn new() -> Scene {
            let dir = tempfile::tempdir().unwrap();
            // The real path, as the guard resolves it.
            let root = if cfg!(unix) {
                fs::canonicalize(dir.path()).unwrap()
            } else {
                dir.path().to_path_buf()
            };
            let install = root.join("Games/app");
            let left = root.join("other/app");
            put(&install.join("game.bin"), "the installed game");
            put(&install.join("data/level"), "level one");
            put(&left.join("game.bin"), "the installed game");
            fs::create_dir_all(root.join("appdata")).unwrap();
            Scene {
                _dir: dir,
                root,
                install,
                left,
            }
        }

        fn app_folder(&self) -> PathBuf {
            self.root.join("appdata")
        }

        fn held(&self, to: &Path) -> HeldMove {
            HeldMove {
                from: self.install.to_string_lossy().into_owned(),
                ..held(to)
            }
        }

        fn guard(&self) -> LeftoverGuard {
            LeftoverGuard {
                install_path: Some(self.install.to_string_lossy().into_owned()),
                known_installs: Some(Vec::new()),
                protected_roots: vec![self.app_folder().to_string_lossy().into_owned()],
                entries: None,
            }
        }

        fn remove(&self, to: &Path, guard: &LeftoverGuard) -> LeftoverRemoval {
            remove_leftover(&self.app_folder(), &self.held(to), guard, &|| false)
        }

        /// The delete of `to` under `guard` is refused and nothing under the temporary folder changed.
        fn assert_refused(&self, to: &Path, guard: &LeftoverGuard, reason: &str) {
            let before = snapshot(&self.root);
            assert_eq!(self.remove(to, guard), refused(reason), "{to:?}");
            assert_eq!(snapshot(&self.root), before, "{to:?}");
        }

        /// A record of another game's unfinished move into `to`.
        fn unfinished(&self, runner: &str, app_name: &str, to: &Path) {
            MoveRecord {
                app_folder: &self.app_folder(),
                runner,
                app_name,
                from: "/x/elsewhere/game",
                to: &to.to_string_lossy(),
            }
            .write()
            .unwrap();
        }
    }

    fn known(path: &Path) -> Vec<Known> {
        vec![Known {
            key: "gog:other".to_string(),
            path: path.to_string_lossy().into_owned(),
        }]
    }

    #[test]
    fn remove_leftover_refuses_the_install_folder_what_is_in_it_and_what_holds_it() {
        let scene = Scene::new();
        let guard = scene.guard();
        scene.assert_refused(&scene.install, &guard, "is-protected-root");
        scene.assert_refused(&scene.install.join("data"), &guard, "inside-known-install");
        scene.assert_refused(&scene.root.join("Games"), &guard, "is-protected-root");
    }

    #[test]
    fn remove_leftover_refuses_what_is_holds_or_lies_in_another_install() {
        let scene = Scene::new();
        put(&scene.left.join("sub/other.bin"), "another game");
        for (other, reason) in [
            (scene.left.clone(), "nested-known-install"),
            (scene.left.join("sub"), "nested-known-install"),
            (scene.root.join("other"), "inside-known-install"),
        ] {
            let guard = LeftoverGuard {
                known_installs: Some(known(&other)),
                ..scene.guard()
            };
            scene.assert_refused(&scene.left, &guard, reason);
        }
    }

    #[test]
    fn remove_leftover_refuses_what_overlaps_another_games_unfinished_move() {
        for (other, reason) in [
            ("other/app", "nested-known-install"),
            ("other/app/sub", "nested-known-install"),
            ("other", "inside-known-install"),
        ] {
            let scene = Scene::new();
            put(&scene.left.join("sub/other.bin"), "another game");
            scene.unfinished("gog", "other", &scene.root.join(other));
            scene.assert_refused(&scene.left, &scene.guard(), reason);
        }
    }

    #[test]
    fn remove_leftover_refuses_a_folder_that_holds_another_leftover_of_the_same_game() {
        let scene = Scene::new();
        put(&scene.left.join("app/only.bin"), "only here");
        scene.unfinished("legendary", "app", &scene.left.join("app"));
        scene.assert_refused(&scene.left, &scene.guard(), "holds-another-leftover");

        // The inner one can go, and then the outer one: the two do not hold each other up.
        for to in [scene.left.join("app"), scene.left.clone()] {
            assert_eq!(
                scene.remove(&to, &scene.guard()),
                LeftoverRemoval::Removed,
                "{to:?}"
            );
        }
    }

    #[test]
    fn remove_leftover_refuses_a_protected_folder_and_one_that_holds_one() {
        let scene = Scene::new();
        put(&scene.left.join("Prefixes/marker"), "settings");
        for protected in [scene.left.clone(), scene.left.join("Prefixes")] {
            let mut guard = scene.guard();
            guard
                .protected_roots
                .push(protected.to_string_lossy().into_owned());
            scene.assert_refused(&scene.left, &guard, "is-protected-root");
        }
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_refuses_a_link_and_a_file() {
        let scene = Scene::new();
        let link = scene.root.join("link");
        std::os::unix::fs::symlink(&scene.left, &link).unwrap();
        scene.assert_refused(&link, &scene.guard(), "is-link");
        scene.assert_refused(&scene.left.join("game.bin"), &scene.guard(), "not-a-folder");
    }

    #[test]
    fn remove_leftover_refuses_what_it_cannot_judge() {
        let scene = Scene::new();
        let unreadable = LeftoverGuard {
            known_installs: None,
            ..scene.guard()
        };
        scene.assert_refused(&scene.left, &unreadable, "known-installs-unreadable");
        scene.assert_refused(Path::new("other/app"), &scene.guard(), "not-absolute");
        scene.assert_refused(
            &scene.root.join("Games/../other/app"),
            &scene.guard(),
            "dot-segment",
        );
        let missing = LeftoverGuard {
            install_path: Some(
                scene
                    .root
                    .join("Games/moved")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ..scene.guard()
        };
        scene.assert_refused(&scene.left, &missing, "install-missing");
        scene.assert_refused(
            &scene.root.join("unplugged/Games/app"),
            &scene.guard(),
            "unreachable",
        );
        assert_eq!(
            scene.remove(&scene.root.join("other/gone"), &scene.guard()),
            LeftoverRemoval::Gone
        );
    }

    #[test]
    fn remove_leftover_takes_the_folder_and_changes_no_file_of_a_whole_install() {
        for copy in ["the", "the installed game, and more"] {
            let scene = Scene::new();
            put(&scene.left.join("game.bin"), copy);
            let before = snapshot(&scene.install);

            assert_eq!(
                scene.remove(&scene.left, &scene.guard()),
                LeftoverRemoval::Removed
            );

            assert!(!scene.left.exists(), "{copy}");
            assert_eq!(snapshot(&scene.install), before, "{copy}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_first_puts_a_split_install_back_together() {
        use std::os::unix::fs::PermissionsExt;
        let scene = Scene::new();
        let (left, install) = (&scene.left, &scene.install);
        put(&left.join("moved.bin"), "already moved");
        put(&left.join("data/deep/more"), "nested");
        put(&left.join("run"), "#!/bin/sh");
        fs::set_permissions(left.join("run"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("moved.bin", left.join("alias")).unwrap();

        assert_eq!(scene.remove(left, &scene.guard()), LeftoverRemoval::Removed);

        assert!(!left.exists());
        let text = |file: &str| fs::read_to_string(install.join(file)).unwrap();
        assert_eq!(text("moved.bin"), "already moved");
        assert_eq!(text("data/deep/more"), "nested");
        assert_eq!(text("data/level"), "level one");
        assert_eq!(text("game.bin"), "the installed game");
        assert_eq!(
            fs::read_link(install.join("alias")).unwrap(),
            Path::new("moved.bin")
        );
        let mode = fs::metadata(install.join("run")).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o755);
    }

    #[cfg(unix)]
    const RECORDED_AT: u64 = 1_700_000_000;

    /// Sets the date of the file at `path` to `seconds` after the epoch.
    #[cfg(unix)]
    fn dated(path: &Path, seconds: u64) {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
            .unwrap();
    }

    /// Writes this leftover's own record, dated [`RECORDED_AT`], and answers its file.
    #[cfg(unix)]
    fn recorded(scene: &Scene) -> PathBuf {
        let held = scene.held(&scene.left);
        let app_folder = scene.app_folder();
        let record = held.record(&app_folder);
        record.write().unwrap();
        dated(&record.file(), RECORDED_AT);
        record.file()
    }

    /// `file` in the leftover, holding `text`, written `seconds` after the epoch.
    #[cfg(unix)]
    fn left_over(scene: &Scene, file: &str, text: &str, seconds: u64) {
        let path = scene.left.join(file);
        put(&path, text);
        dated(&path, seconds);
    }

    /// What a killed rsync left of `game.bin` (6 characters) and of `data/level` (10).
    #[cfg(unix)]
    const PARTIALS: [&str; 2] = [".game.bin.Ab3dE9", "data/.level.Tm0MBfH9zq"];

    #[cfg(unix)]
    #[test]
    fn remove_leftover_puts_no_partial_file_into_the_install() {
        let scene = Scene::new();
        recorded(&scene);
        for partial in PARTIALS {
            left_over(&scene, partial, "the", RECORDED_AT + 60);
        }
        left_over(&scene, "only.txt", "only here", RECORDED_AT + 60);

        assert_eq!(
            scene.remove(&scene.left, &scene.guard()),
            LeftoverRemoval::Removed
        );

        assert!(!scene.left.exists());
        for partial in PARTIALS {
            assert!(!scene.install.join(partial).exists(), "{partial}");
        }
        assert_eq!(
            fs::read_to_string(scene.install.join("only.txt")).unwrap(),
            "only here"
        );
    }

    /// Each differs from a temp file in one thing.
    #[cfg(unix)]
    #[test]
    fn remove_leftover_puts_back_what_only_looks_like_a_partial_file() {
        let after = RECORDED_AT + 60;
        for (what, file, text, written) in [
            (
                "older than the record",
                ".game.bin.Ab3dE9",
                "the",
                RECORDED_AT - 1,
            ),
            ("no real file", ".nothing.bin.Ab3dE9", "the", after),
            ("7 characters", ".game.bin.Ab3dE9x", "the", after),
            ("a hyphen", ".game.bin.Tm0MB-H9zq", "the", after),
            (
                "larger than the real file",
                "data/.level.Ab3dE9",
                "level one and more",
                after,
            ),
        ] {
            let scene = Scene::new();
            recorded(&scene);
            left_over(&scene, file, text, written);

            assert_eq!(
                scene.remove(&scene.left, &scene.guard()),
                LeftoverRemoval::Removed,
                "{what}"
            );

            assert_eq!(
                fs::read_to_string(scene.install.join(file)).unwrap(),
                text,
                "{what}"
            );
        }

        let scene = Scene::new();
        recorded(&scene);
        let link = scene.left.join(".game.bin.Ab3dE9");
        std::os::unix::fs::symlink("game.bin", &link).unwrap();
        assert_eq!(
            scene.remove(&scene.left, &scene.guard()),
            LeftoverRemoval::Removed,
            "a link"
        );
        assert_eq!(
            fs::read_link(scene.install.join(".game.bin.Ab3dE9")).unwrap(),
            Path::new("game.bin")
        );
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_leaves_the_installs_own_copy_of_a_look_alike() {
        let scene = Scene::new();
        recorded(&scene);
        let file = ".game.bin.Ab3dE9";
        left_over(&scene, file, "the", RECORDED_AT + 60);
        put(&scene.install.join(file), "the install's own");

        assert_eq!(
            scene.remove(&scene.left, &scene.guard()),
            LeftoverRemoval::Removed
        );

        assert_eq!(
            fs::read_to_string(scene.install.join(file)).unwrap(),
            "the install's own"
        );
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_without_a_readable_record_puts_every_file_back() {
        for unreadable in [false, true] {
            let scene = Scene::new();
            if unreadable {
                let file = recorded(&scene);
                fs::write(&file, "not json").unwrap();
                dated(&file, RECORDED_AT);
            }
            left_over(&scene, PARTIALS[0], "the", RECORDED_AT + 60);

            assert_eq!(
                scene.remove(&scene.left, &scene.guard()),
                LeftoverRemoval::Removed,
                "{unreadable}"
            );

            assert_eq!(
                fs::read_to_string(scene.install.join(PARTIALS[0])).unwrap(),
                "the",
                "{unreadable}"
            );
        }
    }

    /// The game moved on to a third folder, which re-bases this leftover's record: it keeps its date, so the temp file
    /// written after it is still told apart.
    #[cfg(unix)]
    #[test]
    fn remove_leftover_tells_a_partial_file_apart_after_the_game_moved_elsewhere() {
        let scene = Scene::new();
        recorded(&scene);
        left_over(&scene, PARTIALS[0], "the", RECORDED_AT + 60);
        let third = scene.root.join("third/app");
        fs::create_dir_all(third.parent().unwrap()).unwrap();
        fs::rename(&scene.install, &third).unwrap();
        MoveRecord {
            app_folder: &scene.app_folder(),
            runner: "legendary",
            app_name: "app",
            from: &scene.install.to_string_lossy(),
            to: &third.to_string_lossy(),
        }
        .complete();
        let held = HeldMove {
            from: third.to_string_lossy().into_owned(),
            ..scene.held(&scene.left)
        };
        let guard = LeftoverGuard {
            install_path: Some(third.to_string_lossy().into_owned()),
            ..scene.guard()
        };
        assert!(held.record(&scene.app_folder()).matches(), "not re-based");

        assert_eq!(
            remove_leftover(&scene.app_folder(), &held, &guard, &|| false),
            LeftoverRemoval::Removed
        );

        assert!(!third.join(PARTIALS[0]).exists());
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_puts_files_back_through_an_install_folder_that_is_a_link() {
        let scene = Scene::new();
        put(&scene.left.join("moved.bin"), "already moved");
        let link = scene.root.join("linked");
        std::os::unix::fs::symlink(&scene.install, &link).unwrap();
        let guard = LeftoverGuard {
            install_path: Some(link.to_string_lossy().into_owned()),
            ..scene.guard()
        };

        assert_eq!(scene.remove(&scene.left, &guard), LeftoverRemoval::Removed);

        assert!(scene.install.join("moved.bin").is_file());
    }

    /// The put-back may have copied some files before it stopped: those stay, and nothing is taken or changed.
    fn assert_nothing_taken(scene: &Scene, outcome: impl FnOnce() -> LeftoverRemoval) {
        let left = snapshot(&scene.left);
        let installed = snapshot(&scene.install);
        assert_eq!(outcome(), refused("put-back-incomplete"));
        assert_eq!(snapshot(&scene.left), left);
        let after = snapshot(&scene.install);
        for (path, held) in installed {
            assert_eq!(after.get(&path), Some(&held), "{path:?}");
        }
    }

    #[test]
    fn remove_leftover_deletes_nothing_when_a_file_cannot_be_put_back() {
        // A folder where the install has a file, and a file where it has a folder.
        for clash in ["game.bin/inside", "data"] {
            let scene = Scene::new();
            if clash == "data" {
                put(&scene.left.join(clash), "a file");
            } else {
                fs::remove_file(scene.left.join("game.bin")).unwrap();
                put(&scene.left.join(clash), "in a folder");
            }
            assert_nothing_taken(&scene, || scene.remove(&scene.left, &scene.guard()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn remove_leftover_deletes_nothing_when_the_install_has_a_link_where_the_leftover_has_a_file() {
        let scene = Scene::new();
        fs::remove_file(scene.install.join("game.bin")).unwrap();
        std::os::unix::fs::symlink(scene.left.join("game.bin"), scene.install.join("game.bin"))
            .unwrap();
        let before = snapshot(&scene.root);

        assert_eq!(
            scene.remove(&scene.left, &scene.guard()),
            refused("put-back-incomplete")
        );

        assert_eq!(snapshot(&scene.root), before);
    }

    #[test]
    fn remove_leftover_deletes_nothing_once_it_is_stopped() {
        let scene = Scene::new();
        put(&scene.left.join("moved.bin"), "already moved");
        assert_nothing_taken(&scene, || {
            remove_leftover(
                &scene.app_folder(),
                &scene.held(&scene.left),
                &scene.guard(),
                &|| true,
            )
        });
    }

    /// The guard of an uninstall: no install folder, and the entries it deletes around the saves.
    fn uninstalled(scene: &Scene, entries: &[&Path]) -> LeftoverGuard {
        LeftoverGuard {
            install_path: None,
            entries: Some(
                entries
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect(),
            ),
            ..scene.guard()
        }
    }

    #[test]
    fn remove_leftover_given_entries_deletes_those_and_leaves_the_rest() {
        let scene = Scene::new();
        put(&scene.left.join("saves/slot"), "a save");
        put(&scene.left.join("data/a.bin"), "data");
        let guard = uninstalled(
            &scene,
            &[&scene.left.join("data"), &scene.left.join("game.bin")],
        );

        assert_eq!(scene.remove(&scene.left, &guard), LeftoverRemoval::Removed);
        assert!(!scene.left.join("data").exists());
        assert!(!scene.left.join("game.bin").exists());
        assert_eq!(
            fs::read_to_string(scene.left.join("saves/slot")).unwrap(),
            "a save"
        );

        let nothing = uninstalled(&scene, &[]);
        let before = snapshot(&scene.root);
        assert_eq!(
            scene.remove(&scene.left, &nothing),
            LeftoverRemoval::Removed
        );
        assert_eq!(snapshot(&scene.root), before);
    }

    #[test]
    fn remove_leftover_refuses_an_entry_that_is_not_inside_the_folder() {
        let scene = Scene::new();
        put(&scene.left.join("data/a.bin"), "data");
        put(&scene.root.join("elsewhere/b.bin"), "not the leftover's");
        let inside = scene.left.join("data");
        for (entry, reason) in [
            (scene.root.join("elsewhere"), "outside-trust-root"),
            (scene.left.clone(), "is-trust-root"),
            (scene.root.clone(), "outside-trust-root"),
        ] {
            let guard = uninstalled(&scene, &[&inside, &entry]);
            let before = snapshot(&scene.root);
            let outcome = scene.remove(&scene.left, &guard);
            assert!(
                matches!(outcome, LeftoverRemoval::Refused(_)),
                "{entry:?}: {outcome:?}, expected {reason}"
            );
            assert_eq!(snapshot(&scene.root), before, "{entry:?}");
        }
    }

    #[test]
    fn remove_leftover_given_entries_still_refuses_the_folder_the_whole_delete_would() {
        let scene = Scene::new();
        put(&scene.left.join("data/a.bin"), "data");
        let guard = LeftoverGuard {
            known_installs: Some(known(&scene.root.join("other"))),
            ..uninstalled(&scene, &[&scene.left.join("data")])
        };
        scene.assert_refused(&scene.left, &guard, "inside-known-install");
    }
}
