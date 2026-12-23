//! The `installed_games` file of a wine prefix or CrossOver bottle (`prepareWineLaunch`, `launcher.ts`): a JSON
//! array of the app names that have run in the folder, written as `JSON.stringify` writes it (no spaces, no
//! trailing newline) so the TypeScript and this crate read each other's file.
//!
//! The folder is the settings' prefix, or the bottle folder the CrossOver probe named, exactly as the TS used it;
//! the file name is fixed and the content is a serialised array, never an interpolated string (T-88.1-28).

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use gamelib_log::{Level, Prefix};
use serde_json::Value;

use crate::runner::stream::LaunchLogSink;

/// The file's name inside the folder.
pub const FILE_NAME: &str = "installed_games";

/// Makes sure `app_name` is listed in `<folder>/installed_games`. `Ok(true)` when the file was created or the
/// game was added (the TS `hasUpdated`), `Ok(false)` when the game was already listed and the file is left
/// untouched.
///
/// - No file: the folder is created (with its parents) and the file written as `["<app>"]`.
/// - A file holding an array that has no entry equal to `app_name`: the name is appended and the whole array
///   written back; the other entries are written as read.
/// - A file that is not valid JSON, or holds JSON that is not an array (the TS threw from `JSON.parse` or
///   `.includes`): an `InvalidData` error, and the file is not touched.
pub fn update(folder: &Path, app_name: &str) -> io::Result<bool> {
    let path = folder.join(FILE_NAME);
    if !path.exists() {
        std::fs::create_dir_all(folder)?;
        std::fs::write(&path, serialise(&[Value::String(app_name.to_string())]))?;
        return Ok(true);
    }
    let mut installed = entries(&path)?;
    if installed
        .iter()
        .any(|entry| entry.as_str() == Some(app_name))
    {
        return Ok(false);
    }
    installed.push(Value::String(app_name.to_string()));
    std::fs::write(&path, serialise(&installed))?;
    Ok(true)
}

/// The inverse of [`update`]: takes every entry equal to `app_name` out of `<folder>/installed_games`. A store takes its
/// mark back through [`PendingMark`], so the next launch runs the setup again (G-92.2-2). `Ok(true)` when the file was
/// rewritten, `Ok(false)` when there is no file or the game is not listed, and nothing is written.
///
/// A file that is not valid JSON, or holds JSON that is not an array, is an `InvalidData` error and is not touched.
pub fn remove(folder: &Path, app_name: &str) -> io::Result<bool> {
    let path = folder.join(FILE_NAME);
    if !path.exists() {
        return Ok(false);
    }
    let mut installed = entries(&path)?;
    let listed = installed.len();
    installed.retain(|entry| entry.as_str() != Some(app_name));
    if installed.len() == listed {
        return Ok(false);
    }
    std::fs::write(&path, serialise(&installed))?;
    Ok(true)
}

/// A mark held while the store's setup runs. `prepare_wine_begin` wrote it before the setup ran, and a mark that outlives a
/// setup that failed or was cut short makes every later Play skip that setup (G-92.2-2, CR-02, WR-27). The store settles it
/// with [`keep`](Self::keep) or [`take_back`](Self::take_back). Dropped unsettled (the launch future is dropped when GameLib
/// quits), it takes the game back out.
#[must_use]
pub struct PendingMark<'a> {
    folder: Option<&'a Path>,
    app_name: &'a str,
    armed: bool,
}

impl<'a> PendingMark<'a> {
    /// `folder` is the prefix or bottle whose file just gained `app_name`; `None` when nothing was marked.
    pub fn new(folder: Option<&'a Path>, app_name: &'a str) -> PendingMark<'a> {
        PendingMark {
            folder,
            app_name,
            armed: true,
        }
    }

    /// Leaves the game listed. Writes nothing.
    pub fn keep(mut self) {
        self.armed = false;
    }

    /// Takes the game back out of the folder's file; [`remove`]'s answer, `Ok(false)` without a folder.
    pub fn take_back(mut self) -> io::Result<bool> {
        self.armed = false;
        self.undo()
    }

    /// [`take_back`](Self::take_back) after a setup that failed. A file that cannot be rewritten is one line with no path.
    pub fn take_back_or_warn(self, log_sink: &dyn LaunchLogSink, prefix: Prefix) {
        let app_name = self.app_name;
        if self.take_back().is_err() {
            log_sink.general(
                prefix,
                Level::Warning,
                &format!("Could not take {app_name} back out of the bottle after its setup failed"),
            );
        }
    }

    fn undo(&self) -> io::Result<bool> {
        self.folder
            .map_or(Ok(false), |folder| remove(folder, self.app_name))
    }
}

impl Drop for PendingMark<'_> {
    fn drop(&mut self) {
        if self.armed {
            // Best effort: nothing is left to hear an error. One small synchronous rewrite, which fits the exit budget.
            let _ = self.undo();
        }
    }
}

/// The setups that failed this session with an error a retry can cure, by folder and app. It bounds such a failure inside a
/// launch to one retry: the first takes the mark back and fails the launch, the next keeps it and the game launches without
/// the setup (CR-02). It is in memory on purpose, so nothing new is written into the user's bottle.
#[derive(Default)]
pub struct FailedSetups {
    failed: Mutex<HashSet<(PathBuf, String)>>,
}

impl FailedSetups {
    /// Records this failure and answers whether one was already recorded for `app_name` in `folder`.
    pub fn record_failure(&self, folder: &Path, app_name: &str) -> bool {
        !self
            .lock()
            .insert((folder.to_path_buf(), app_name.to_string()))
    }

    /// Forgets the failure of `app_name` in `folder`, so the next one is a first failure again.
    pub fn forget(&self, folder: &Path, app_name: &str) {
        self.lock()
            .remove(&(folder.to_path_buf(), app_name.to_string()));
    }

    fn lock(&self) -> MutexGuard<'_, HashSet<(PathBuf, String)>> {
        self.failed.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The file's array; anything else is `InvalidData`.
fn entries(path: &Path) -> io::Result<Vec<Value>> {
    let text = std::fs::read_to_string(path)?;
    let invalid = |_| io::Error::new(io::ErrorKind::InvalidData, "installed_games is not JSON");
    let Value::Array(installed) = serde_json::from_str::<Value>(&text).map_err(invalid)? else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "installed_games is not an array",
        ));
    };
    Ok(installed)
}

/// `JSON.stringify(array)`: compact, no trailing newline.
fn serialise(entries: &[Value]) -> String {
    Value::Array(entries.to_vec()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(folder: &Path) -> Vec<u8> {
        std::fs::read(folder.join(FILE_NAME)).unwrap()
    }

    #[test]
    fn the_file_is_created_with_its_folder_then_appended_with_no_spaces_and_no_trailing_newline() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("a").join("prefix");

        assert!(update(&folder, "a").unwrap());
        assert_eq!(read(&folder), b"[\"a\"]");

        assert!(update(&folder, "b").unwrap());
        assert_eq!(read(&folder), b"[\"a\",\"b\"]");
    }

    #[test]
    fn a_game_that_is_listed_leaves_the_file_untouched() {
        let root = tempfile::tempdir().unwrap();
        // Spaces and a newline the TS would have kept: nothing is rewritten when nothing is added.
        let original = b"[ \"a\", \"b\" ]\n";
        std::fs::write(root.path().join(FILE_NAME), original).unwrap();

        assert!(!update(root.path(), "b").unwrap());
        assert_eq!(read(root.path()), original);
    }

    #[test]
    fn other_entries_are_written_back_as_read() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(FILE_NAME), "[\"x\",1,null]").unwrap();

        assert!(update(root.path(), "y").unwrap());
        assert_eq!(read(root.path()), b"[\"x\",1,null,\"y\"]");
    }

    #[test]
    fn a_name_is_serialised_not_interpolated() {
        let root = tempfile::tempdir().unwrap();
        assert!(update(root.path(), "a\"b\\c").unwrap());
        assert_eq!(read(root.path()), b"[\"a\\\"b\\\\c\"]");
    }

    #[test]
    fn remove_drops_every_entry_of_the_game_and_writes_the_rest_compact() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(FILE_NAME), "[ \"a\", \"b\", 1, \"a\" ]\n").unwrap();

        assert!(remove(root.path(), "a").unwrap());
        assert_eq!(read(root.path()), b"[\"b\",1]");
    }

    #[test]
    fn remove_writes_nothing_without_a_file_or_an_entry() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("prefix");
        assert!(!remove(&folder, "a").unwrap());
        assert!(!folder.exists());

        let original = b"[ \"b\" ]\n";
        std::fs::write(root.path().join(FILE_NAME), original).unwrap();
        assert!(!remove(root.path(), "a").unwrap());
        assert_eq!(read(root.path()), original);
    }

    #[test]
    fn a_removed_game_is_new_to_the_folder_again() {
        let root = tempfile::tempdir().unwrap();
        assert!(update(root.path(), "a").unwrap());
        assert!(remove(root.path(), "a").unwrap());
        assert_eq!(read(root.path()), b"[]");
        assert!(update(root.path(), "a").unwrap());
        assert_eq!(read(root.path()), b"[\"a\"]");
    }

    /// A folder whose file lists `a` and `b`, written as the TS would have kept it (a rewrite would compact it).
    fn marked() -> (tempfile::TempDir, &'static [u8]) {
        let root = tempfile::tempdir().unwrap();
        let original: &[u8] = b"[ \"a\", \"b\" ]\n";
        std::fs::write(root.path().join(FILE_NAME), original).unwrap();
        (root, original)
    }

    #[test]
    fn a_kept_mark_leaves_the_file_byte_for_byte() {
        let (root, original) = marked();
        PendingMark::new(Some(root.path()), "a").keep();
        assert_eq!(read(root.path()), original);
    }

    #[test]
    fn a_taken_back_mark_leaves_only_the_other_games() {
        let (root, _) = marked();
        assert!(PendingMark::new(Some(root.path()), "a")
            .take_back()
            .unwrap());
        assert_eq!(read(root.path()), b"[\"b\"]");
    }

    #[test]
    fn a_mark_dropped_unsettled_is_taken_back() {
        let (root, _) = marked();
        drop(PendingMark::new(Some(root.path()), "a"));
        assert_eq!(read(root.path()), b"[\"b\"]");
    }

    #[test]
    fn a_mark_with_no_folder_writes_nothing() {
        let (root, original) = marked();
        PendingMark::new(None, "a").keep();
        assert!(!PendingMark::new(None, "a").take_back().unwrap());
        drop(PendingMark::new(None, "a"));
        assert_eq!(read(root.path()), original);
    }

    #[test]
    fn a_take_back_over_a_file_that_is_not_an_array_answers_the_error_and_leaves_it() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(FILE_NAME), "not json").unwrap();
        let error = PendingMark::new(Some(root.path()), "a")
            .take_back()
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(read(root.path()), b"not json");
    }

    #[test]
    fn the_second_failure_of_a_game_in_a_folder_is_already_recorded_until_it_is_forgotten() {
        let table = FailedSetups::default();
        let folder = Path::new("/bottle");
        assert!(!table.record_failure(folder, "a"));
        assert!(table.record_failure(folder, "a"));

        table.forget(folder, "a");
        assert!(!table.record_failure(folder, "a"));
    }

    #[test]
    fn another_game_or_another_folder_has_its_own_failures() {
        let table = FailedSetups::default();
        assert!(!table.record_failure(Path::new("/bottle"), "a"));
        assert!(!table.record_failure(Path::new("/bottle"), "b"));
        assert!(!table.record_failure(Path::new("/other"), "a"));

        table.forget(Path::new("/other"), "a");
        assert!(table.record_failure(Path::new("/bottle"), "a"));
    }

    #[test]
    fn remove_refuses_a_file_that_is_not_an_array_and_does_not_touch_it() {
        let root = tempfile::tempdir().unwrap();
        for original in ["", "not json", "{\"a\":1}", "\"a\"", "null"] {
            std::fs::write(root.path().join(FILE_NAME), original).unwrap();
            let error = remove(root.path(), "a").unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{original:?}");
            assert_eq!(read(root.path()), original.as_bytes());
        }
    }

    #[test]
    fn a_file_that_is_not_an_array_is_an_error_and_is_not_touched() {
        let root = tempfile::tempdir().unwrap();
        for original in ["", "not json", "{\"a\":1}", "\"a\"", "null"] {
            std::fs::write(root.path().join(FILE_NAME), original).unwrap();
            let error = update(root.path(), "a").unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{original:?}");
            assert_eq!(read(root.path()), original.as_bytes());
        }
    }
}
