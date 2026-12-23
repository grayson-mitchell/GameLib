//! Apple's own apps (quick 261224-eqy): which program is one, and how it is started.
//!
//! macOS puts a launch constraint on the apps it ships: one whose program another app execs directly is killed with
//! SIGKILL at launch. Asked to open the app instead, macOS starts it itself. So a sideloaded Mac game whose program is
//! inside an `.app` under `/System` runs as `/usr/bin/open -W -n -a <bundle> --args ...`: `-W` keeps `open` running for
//! as long as the app does, so the run stays tracked, and `-n` starts a copy of its own beside one already open. Every
//! other game runs its program as before.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

/// `open`, by its absolute path: it is never searched for on the `PATH`.
pub(crate) const OPEN: &str = "/usr/bin/open";

/// The launch of a system app, in the general log and the game's own. This line and the two below are fixed: they name no
/// path and no argument.
pub(crate) const OPENED_LINE: &str =
    "This is an Apple system app: macOS starts it itself, and GameLib follows it until it closes";

/// Wrapper commands are set: they run around `open`, and the app is not `open`'s child.
pub(crate) const WRAPPERS_LINE: &str =
    "The wrapper commands run around open, not inside the app: they do not act on it";

/// The run was ended by a signal, which is about `open` and not about the app.
pub(crate) const LOST_TRACK_LINE: &str =
    "GameLib stopped following the app: open was ended by a signal";

/// The app bundle to open for `resolved`, the real path of the program that would run (or of the bundle itself): the
/// innermost `.app` folder at or above it, when it lies under `/System`. `/System/Volumes/Data` is the writable volume,
/// where the player's own apps live, so nothing under it counts. `None` for every other path. By name only: nothing is
/// read.
pub(crate) fn system_app_bundle(resolved: &Path) -> Option<PathBuf> {
    if !resolved.has_root() {
        return None;
    }
    let mut names = Vec::new();
    for component in resolved.components() {
        match component {
            Component::Normal(name) => names.push(name),
            // A resolved path has none: this is not one.
            Component::ParentDir => return None,
            _ => {}
        }
    }
    if names.first().copied() != Some(OsStr::new("System")) {
        return None;
    }
    if names.len() > 2 && names[1] == "Volumes" && names[2] == "Data" {
        return None;
    }
    resolved
        .ancestors()
        .find(|folder| {
            folder
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .map(Path::to_path_buf)
}

/// The arguments `open` is given for `bundle`, with the game's own after `--args`, which `open` does not interpret. The
/// environment is not named here: the app inherits `open`'s.
pub(crate) fn open_arguments(bundle: &Path, game_arguments: Vec<String>) -> Vec<String> {
    let mut arguments: Vec<String> = ["-W", "-n", "-a"].map(String::from).to_vec();
    arguments.push(bundle.to_string_lossy().into_owned());
    if !game_arguments.is_empty() {
        arguments.push("--args".to_string());
        arguments.extend(game_arguments);
    }
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle_of(path: &str) -> Option<PathBuf> {
        system_app_bundle(Path::new(path))
    }

    #[test]
    fn a_program_in_an_app_under_system_is_that_app() {
        let chess = Some(PathBuf::from("/System/Applications/Chess.app"));
        assert_eq!(
            bundle_of("/System/Applications/Chess.app/Contents/MacOS/Chess"),
            chess
        );
        assert_eq!(bundle_of("/System/Applications/Chess.app"), chess);
        assert_eq!(
            bundle_of("/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari"),
            Some(PathBuf::from(
                "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app"
            ))
        );
        // A helper app nested in another one is the inner app.
        assert_eq!(
            bundle_of(
                "/System/Applications/Outer.app/Contents/Helpers/Inner.app/Contents/MacOS/Inner"
            ),
            Some(PathBuf::from(
                "/System/Applications/Outer.app/Contents/Helpers/Inner.app"
            ))
        );
    }

    #[test]
    fn every_other_path_is_no_system_app() {
        for path in [
            "/Applications/Foo.app/Contents/MacOS/Foo",
            "/Systems/Foo.app/x",
            "/Users/a/System/Foo.app/x",
            "/System/Volumes/Data/Applications/Foo.app/Contents/MacOS/Foo",
            "/System/Library/CoreServices/program",
            "/System/../Applications/Foo.app/Contents/MacOS/Foo",
            "System/Applications/Chess.app/Contents/MacOS/Chess",
            "Chess.app",
            "",
        ] {
            assert_eq!(bundle_of(path), None, "{path}");
        }
    }

    #[test]
    fn the_games_arguments_follow_args_and_only_then() {
        let chess = Path::new("/System/Applications/Chess.app");
        assert_eq!(
            open_arguments(chess, Vec::new()),
            ["-W", "-n", "-a", "/System/Applications/Chess.app"]
        );
        assert_eq!(
            open_arguments(chess, vec!["-a".to_string(), "two words".to_string()]),
            [
                "-W",
                "-n",
                "-a",
                "/System/Applications/Chess.app",
                "--args",
                "-a",
                "two words"
            ]
        );
    }
}
