//! What an interrupted move left at the destination its record names (quick 261230-l01): the Install tab's line about it
//! and, on the user's word, its removal.
//!
//! The record ([`crate::move_record`]) is plain JSON in the app data folder: it can be stale or edited, so what it names
//! is looked at before anything is said about it, and every question about which folders overlap goes to
//! `gamelib-safety`. No path is compared here as text.

use std::path::{Path, PathBuf};

use gamelib_safety::remove::check_removal;
use gamelib_safety::safe_path::{is_link_metadata, lexical_check, CaseMode};
use gamelib_safety::wire::{Known, Reason, Request, Target, TargetKind};

use crate::move_install::on_current_drive;
use crate::move_record::HeldMove;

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
}
