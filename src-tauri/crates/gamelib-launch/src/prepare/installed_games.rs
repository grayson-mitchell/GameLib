//! The `installed_games` file of a wine prefix or CrossOver bottle (`prepareWineLaunch`, `launcher.ts`): a JSON
//! array of the app names that have run in the folder, written as `JSON.stringify` writes it (no spaces, no
//! trailing newline) so the TypeScript and this crate read each other's file.
//!
//! The folder is the settings' prefix, or the bottle folder the CrossOver probe named, exactly as the TS used it;
//! the file name is fixed and the content is a serialised array, never an interpolated string (T-88.1-28).

use std::collections::HashSet;
use std::future::Future;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use gamelib_core::shutdown::Shutdown;
use gamelib_log::{Level, Prefix};
use gamelib_store::atomic::resolve_final_symlinks;
use serde_json::Value;

use crate::runner::stream::LaunchLogSink;

/// The file's name inside the folder.
pub const FILE_NAME: &str = "installed_games";

/// Held from the read to the write of every edit. Two games started together can share one prefix, and an edit made from a
/// list read before the other's write would drop the other game.
static EDITING: Mutex<()> = Mutex::new(());

fn editing() -> MutexGuard<'static, ()> {
    EDITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Replaces the file whole. A write cut off half way would leave a file that is not JSON, and every later launch of every
/// game in the folder is refused over one of those. The file belongs to the prefix, so it keeps the ordinary file mode a
/// store file of GameLib's own does not have. Called under [`editing`], so one temp name per process is enough.
fn write(path: &Path, installed: &[Value]) -> io::Result<()> {
    let path = resolve_final_symlinks(path);
    let temp = path.with_file_name(format!("{FILE_NAME}.{}.tmp", std::process::id()));
    let written = std::fs::File::create(&temp).and_then(|mut file| {
        file.write_all(serialise(installed).as_bytes())?;
        file.sync_all()
    });
    written
        .and_then(|()| std::fs::rename(&temp, &path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
}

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
    let _editing = editing();
    let path = folder.join(FILE_NAME);
    if !path.exists() {
        std::fs::create_dir_all(folder)?;
        write(&path, &[Value::String(app_name.to_string())])?;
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
    write(&path, &installed)?;
    Ok(true)
}

/// The inverse of [`update`]: takes every entry equal to `app_name` out of `<folder>/installed_games`. A store takes its
/// mark back through [`PendingMark`], so the next launch runs the setup again (G-92.2-2). `Ok(true)` when the file was
/// rewritten, `Ok(false)` when there is no file or the game is not listed, and nothing is written.
///
/// A file that is not valid JSON, or holds JSON that is not an array, is an `InvalidData` error and is not touched.
pub fn remove(folder: &Path, app_name: &str) -> io::Result<bool> {
    let _editing = editing();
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
    write(&path, &installed)?;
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

/// What a store's setup runs under: the folder [`update`] just marked (`None` when nothing was), the game, and what the
/// session knows.
#[derive(Clone, Copy)]
pub struct MarkedLaunch<'a> {
    pub folder: Option<&'a Path>,
    pub app_name: &'a str,
    pub shutdown: &'a Shutdown,
    pub log_sink: &'a dyn LaunchLogSink,
    pub prefix: Prefix,
}

impl MarkedLaunch<'_> {
    /// Runs the store's setup and settles the mark:
    ///
    /// - It succeeded: the mark is kept, an earlier failure is forgotten and the launch continues.
    /// - It failed the first time this session for this game and folder: the mark is taken back and the launch fails.
    /// - It failed again: the mark is kept, the failure is forgotten, one warning is logged and the launch continues.
    /// - It was dropped, or shutdown began while it ran: the mark is taken back and its answer passes through.
    pub async fn run_setup<E>(
        &self,
        failed: &FailedSetups,
        setup: impl Future<Output = Result<(), E>>,
    ) -> Result<(), E> {
        let mark = PendingMark::new(self.folder, self.app_name);
        let ran = setup.await;
        if self.shutdown.token().is_cancelled() {
            mark.take_back_or_warn(self.log_sink, self.prefix);
            return ran;
        }
        let Err(error) = ran else {
            mark.keep();
            if let Some(folder) = self.folder {
                failed.forget(folder, self.app_name);
            }
            return Ok(());
        };
        match self.folder {
            Some(folder) if failed.record_failure(folder, self.app_name) => {
                failed.forget(folder, self.app_name);
                mark.keep();
                self.log_sink.general(
                    self.prefix,
                    Level::Warning,
                    &format!(
                        "Setup for {} failed again; launching without it",
                        self.app_name
                    ),
                );
                Ok(())
            }
            _ => {
                mark.take_back_or_warn(self.log_sink, self.prefix);
                Err(error)
            }
        }
    }

    /// Runs the step that installs the game's known fixes, which a launch does only for a folder it just marked. A step that
    /// was dropped, or that shutdown cut short, takes the mark back so the next launch installs them; any other ending keeps
    /// the mark.
    pub async fn run_fixes<T>(&self, step: impl Future<Output = T>) -> T {
        let mark = PendingMark::new(self.folder, self.app_name);
        let answer = step.await;
        if self.shutdown.token().is_cancelled() {
            mark.take_back_or_warn(self.log_sink, self.prefix);
        } else {
            mark.keep();
        }
        answer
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

    /// Two games started together in one prefix: neither edit may be made from a list read before the other's write.
    #[test]
    fn games_marked_at_the_same_time_are_all_listed() {
        let root = tempfile::tempdir().unwrap();
        std::thread::scope(|threads| {
            for game in 0..16 {
                let folder = root.path();
                threads.spawn(move || update(folder, &format!("game-{game}")).unwrap());
            }
        });
        assert_eq!(entries(&root.path().join(FILE_NAME)).unwrap().len(), 16);
        // Nothing is left beside the file.
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    }

    struct NoLog;

    impl LaunchLogSink for NoLog {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<gamelib_log::TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, _msg: &str) {}
    }

    /// `run_fixes` over a folder marked for `a`, with shutdown begun or not.
    async fn fixes(quitting: bool, step: impl Future<Output = ()>, wait: bool) -> Vec<u8> {
        let (root, _) = marked();
        let shutdown = Shutdown::new();
        if quitting {
            shutdown.token().cancel();
        }
        let launch = MarkedLaunch {
            folder: Some(root.path()),
            app_name: "a",
            shutdown: &shutdown,
            log_sink: &NoLog,
            prefix: Prefix::Backend,
        };
        let mut running = Box::pin(launch.run_fixes(step));
        if wait {
            running.await;
        } else {
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(running.as_mut().poll(&mut cx).is_pending());
            drop(running);
        }
        read(root.path())
    }

    #[tokio::test]
    async fn fixes_that_ran_keep_the_mark_and_fixes_cut_short_take_it_back() {
        let kept = b"[ \"a\", \"b\" ]\n";
        assert_eq!(fixes(false, async {}, true).await, kept);
        assert_eq!(fixes(true, async {}, true).await, b"[\"b\"]");
        assert_eq!(
            fixes(false, std::future::pending(), false).await,
            b"[\"b\"]"
        );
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
