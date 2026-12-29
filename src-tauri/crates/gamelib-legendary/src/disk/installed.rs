//! `installed.json` plus the third-party list, as the TypeScript `refreshInstalled` of `legendary/library.ts`
//! reads them into `installedGames`.
//!
//! `installed.json` belongs to the legendary binary (the `legendary-installed-json` ownership row). The file is
//! `{ "<app>": { ...entry } }`; its entries are kept as the ordered [`Json`] the store crate parses, so a later reader
//! sees the file's own key order and number text.
//!
//! GameLib writes it in two places, both under the lock legendary itself holds on it ([`lock_installed`]): the default
//! save path discards a stored `save_path` (`game/save_path.rs`), and [`InstalledBefore::put_back`] takes back what
//! legendary recorded for a run that failed (quick 261228-8i2: legendary records the game and exits 0 also when its file
//! writer gave up).
//!
//! Quirks the TS had and this port fixed (91.2-21, D-48 C; `golden/library/deltas.json`
//! `legendary-library-installed-json-is-an-object`; case ids of golden/library in brackets):
//! - `null` in the file was logged as corrupted (the TS `Object.entries(null)` threw) and a JSON array was keyed by
//!   index; now anything that is not an object reads as no installs with one warning
//!   (`library--refreshinstalled--null-json-logs-and-is-empty`, `...array-json-is-keyed-by-index`);
//! - a third-party entry replaced an installed one of the same name in place, with only `app_name` and `platform`, losing
//!   its install path and version; now the installed record wins and a third-party entry is added only for an app
//!   `installed.json` does not hold (`library--refreshinstalled--third-party-appended-last-wins`).

use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::Duration;

use gamelib_log::Level;
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::{to_settings_bytes, Json, Obj};
use indexmap::IndexMap;
use tokio::time::Instant;

use super::{read_json, resume, third_party, Failure};
use crate::ctx::{LegendaryCtx, LegendaryPaths};
use crate::library;

/// How long a put-back waits for legendary's lock before it gives up.
const LOCK_BOUND: Duration = Duration::from_secs(10);

/// How often it tries the lock again while it waits.
const LOCK_RETRY: Duration = Duration::from_millis(250);

/// Why `installed.json` could not be changed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LockError {
    /// legendary holds the lock: an install, an update or a move is running and will rewrite the file.
    Busy,
    Failed,
}

/// Takes the lock legendary takes before it changes `installed.json`: `FileLock('installed.json.lock')` of Python's
/// `filelock`, which is `flock` on Unix and a lock on the first byte on Windows. `File::try_lock` is `flock` and a lock on
/// the whole file, so each side sees the other's. Never waits: legendary holds it for a whole install. The lock ends when
/// the file is dropped; the lock file stays, as legendary leaves it.
pub(crate) fn lock_installed(path: &Path) -> Result<File, LockError> {
    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|_| LockError::Failed)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(LockError::Busy),
        Err(TryLockError::Error(_)) => Err(LockError::Failed),
    }
}

/// [`lock_installed`], tried again while another holds it, for at most `bound`. Every wait is an await of the caller's
/// op, so quitting drops it.
async fn wait_for_lock(path: &Path, bound: Duration) -> Result<File, LockError> {
    let deadline = Instant::now() + bound;
    loop {
        match lock_installed(path) {
            Err(LockError::Busy) if Instant::now() < deadline => {
                let left = deadline.saturating_duration_since(Instant::now());
                tokio::time::sleep(LOCK_RETRY.min(left)).await;
            }
            other => return other,
        }
    }
}

/// `installed.json` as it was before a run, so that what legendary records for a failed run can be taken back.
#[derive(Debug)]
pub enum InstalledBefore {
    /// The parsed document.
    Document(Obj),
    /// There was no file.
    Absent,
    /// There was a file and it could not be read as an object.
    Unreadable,
}

impl InstalledBefore {
    /// The record as it is now: taken before the first run of an op.
    pub fn read(ctx: &LegendaryCtx) -> InstalledBefore {
        InstalledBefore::of(&ctx.paths.installed_json)
    }

    fn of(path: &Path) -> InstalledBefore {
        if !path.exists() {
            return InstalledBefore::Absent;
        }
        match read_json(path) {
            Ok(Json::Obj(entries)) => InstalledBefore::Document(entries),
            _ => InstalledBefore::Unreadable,
        }
    }

    /// The entry of `app`; `None` when the document holds none, or there is no document.
    fn entry(&self, app: &str) -> Option<&Json> {
        match self {
            InstalledBefore::Document(entries) => entries.get(app),
            InstalledBefore::Absent | InstalledBefore::Unreadable => None,
        }
    }

    /// The app names of the records that are DLC.
    pub fn dlc(&self) -> impl Iterator<Item = &str> {
        let entries = match self {
            InstalledBefore::Document(entries) => Some(entries),
            InstalledBefore::Absent | InstalledBefore::Unreadable => None,
        };
        entries
            .into_iter()
            .flat_map(Obj::iter)
            .filter(|(_, entry)| entry.get("is_dlc") == Some(&Json::Bool(true)))
            .map(|(app, _)| app.as_str())
    }

    /// Whether the record of `app` asks for its files to be checked before they are updated.
    pub fn needs_verification(&self, app: &str) -> bool {
        self.entry(app)
            .and_then(|entry| entry.get("needs_verification"))
            == Some(&Json::Bool(true))
    }

    /// After a failed run: makes the record of `app` say what it said before, in one atomic write. A game that had a
    /// record gets it back with `needs_verification` set, so that the next update repairs what the failed one left; a
    /// game that had none is forgotten. No other game's record changes, no game file is touched and nothing is started.
    ///
    /// `false` when it could not be done, after the one log line that says so.
    pub async fn put_back(&self, ctx: &LegendaryCtx, app: &str) -> bool {
        match self.write_back(&ctx.paths, app, LOCK_BOUND).await {
            Ok(None) => true,
            Ok(Some(lock)) => {
                // A run legendary recorded can leave its list of checked files behind, and the list can name a file
                // whose write failed: without it the next update hashes the files again.
                resume::remove_repair_file_or_warn(ctx, app);
                drop(lock);
                library::refresh_installed(ctx);
                true
            }
            Err(error) => {
                let why = match error {
                    LockError::Busy => ": another task is changing the installed games",
                    LockError::Failed => "",
                };
                ctx.log(
                    Level::Error,
                    &format!("Could not put back the installed record of {app}{why}"),
                );
                false
            }
        }
    }

    /// The write of [`InstalledBefore::put_back`]: `None` when the file already says what it said, else legendary's lock,
    /// still held, for what else must be done under it.
    async fn write_back(
        &self,
        paths: &LegendaryPaths,
        app: &str,
        bound: Duration,
    ) -> Result<Option<File>, LockError> {
        // What the record said is not known, so nothing can be put back and nothing is written.
        if matches!(self, InstalledBefore::Unreadable) {
            return Err(LockError::Failed);
        }
        let path = &paths.installed_json;
        let unchanged = |now: &InstalledBefore| {
            !matches!(now, InstalledBefore::Unreadable) && now.entry(app) == self.entry(app)
        };
        // Looked at without the lock first: a run that recorded nothing needs no lock and no write.
        if unchanged(&InstalledBefore::of(path)) {
            return Ok(None);
        }
        let lock = wait_for_lock(path, bound).await?;
        let now = InstalledBefore::of(path);
        if unchanged(&now) {
            return Ok(None);
        }
        let mut entries = match (now, self) {
            (InstalledBefore::Document(entries), _) => entries,
            // A file that cannot be read any more gets the document from before in its place.
            (InstalledBefore::Unreadable, InstalledBefore::Document(before)) => before.clone(),
            _ => Obj::new(),
        };
        match self.entry(app) {
            Some(before) => {
                let mut entry = before.clone();
                if let Json::Obj(fields) = &mut entry {
                    fields.insert_js("needs_verification", Json::Bool(true));
                }
                entries.insert_js(app, entry);
            }
            None => {
                entries.remove(app);
            }
        }
        write_atomic(
            path,
            &to_settings_bytes(&Json::Obj(entries)),
            Durability::Synced,
        )
        .map_err(|_| LockError::Failed)?;
        Ok(Some(lock))
    }
}

/// The own entries of an object, in file order; `None` for any other JSON value (`null`, an array, a number, text, a
/// boolean), which is not an `installed.json` and so holds no installs.
fn object_entries(value: Json) -> Option<Vec<(String, Json)>> {
    match value {
        Json::Obj(fields) => Some(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
        _ => None,
    }
}

/// The entries of `installed.json`: none when the file is absent; the failure when it exists and cannot be read as
/// JSON (the caller logs it, the `Corrupted installed.json file` line). JSON that is not an object is no installs,
/// with the one warning `legendary installed.json is not an object; reading no installs`.
pub fn read_installed_file(ctx: &LegendaryCtx) -> Result<Vec<(String, Json)>, Failure> {
    if !ctx.paths.installed_json.exists() {
        return Ok(Vec::new());
    }
    match object_entries(read_json(&ctx.paths.installed_json)?) {
        Some(entries) => Ok(entries),
        None => {
            ctx.log(
                Level::Warning,
                "legendary installed.json is not an object; reading no installs",
            );
            Ok(Vec::new())
        }
    }
}

/// `refreshInstalled`'s read: the `installed.json` entries in file order, then the third-party entries of apps
/// `installed.json` does not hold (the installed record wins; a name the third-party list holds twice keeps its first
/// position and takes the last value). A failure to read either file is logged and reads as an empty list.
pub fn read_installed(ctx: &LegendaryCtx) -> IndexMap<String, Json> {
    let entries = match read_installed_file(ctx) {
        Ok(entries) => entries,
        Err(failure) => {
            // The TS comment: "disabling log here because its giving false positives on import command".
            ctx.log(
                Level::Error,
                &format!(
                    "Corrupted installed.json file, cannot load installed games {}",
                    failure.as_str()
                ),
            );
            Vec::new()
        }
    };
    with_third_party(ctx, entries)
}

/// [`read_installed`] that does not swallow the failure (91.1-17): `installed.json` that exists and cannot be read as an object is
/// the `Err`, and nothing is logged here (the caller decides what a failed read means). The third-party list is still only appended
/// to a good read.
pub fn try_read_installed(ctx: &LegendaryCtx) -> Result<IndexMap<String, Json>, Failure> {
    Ok(with_third_party(ctx, read_installed_file(ctx)?))
}

fn with_third_party(ctx: &LegendaryCtx, entries: Vec<(String, Json)>) -> IndexMap<String, Json> {
    let mut installed: IndexMap<String, Json> = entries.into_iter().collect();
    let held = installed.len();
    for (name, entry) in third_party::get_installed_games(ctx) {
        // The installed record is the whole entry; a third-party one names only the app and its platform.
        if !matches!(installed.get_index_of(&name), Some(at) if at < held) {
            installed.insert(name, entry);
        }
    }
    installed
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER: &str = r#""B": { "version": "7", "install_tags": ["x"] }"#;

    fn profile() -> (tempfile::TempDir, LegendaryPaths) {
        let root = tempfile::tempdir().unwrap();
        let paths = LegendaryPaths::derive(root.path(), &root.path().join("tools"), None);
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        (root, paths)
    }

    fn put(paths: &LegendaryPaths, text: &str) {
        std::fs::write(&paths.installed_json, text).unwrap();
    }

    fn now(paths: &LegendaryPaths) -> String {
        std::fs::read_to_string(&paths.installed_json).unwrap()
    }

    fn compact(text: &str) -> String {
        serde_json::from_str::<serde_json::Value>(text)
            .unwrap()
            .to_string()
    }

    async fn write_back(
        before: &InstalledBefore,
        paths: &LegendaryPaths,
    ) -> Result<bool, LockError> {
        before
            .write_back(paths, "A", Duration::from_millis(50))
            .await
            .map(|written| written.is_some())
    }

    #[tokio::test]
    async fn the_old_record_comes_back_marked_and_the_others_stay_as_they_are_now() {
        let (_root, paths) = profile();
        put(
            &paths,
            &format!(
                r#"{{ "A": {{ "version": "1", "needs_verification": false, "tag": "t" }}, {OTHER} }}"#
            ),
        );
        let before = InstalledBefore::of(&paths.installed_json);
        // The run records its version, and another game was updated in between.
        put(
            &paths,
            r#"{ "A": { "version": "2" }, "B": { "version": "8" } }"#,
        );

        assert_eq!(write_back(&before, &paths).await, Ok(true));

        assert_eq!(
            compact(&now(&paths)),
            compact(
                r#"{ "A": { "version": "1", "needs_verification": true, "tag": "t" }, "B": { "version": "8" } }"#
            )
        );
    }

    #[tokio::test]
    async fn a_game_with_no_record_before_is_forgotten() {
        for text in [None, Some(format!("{{ {OTHER} }}"))] {
            let (_root, paths) = profile();
            if let Some(text) = &text {
                put(&paths, text);
            }
            let before = InstalledBefore::of(&paths.installed_json);
            put(
                &paths,
                &format!(r#"{{ "A": {{ "version": "2" }}, {OTHER} }}"#),
            );

            assert_eq!(write_back(&before, &paths).await, Ok(true));

            assert_eq!(compact(&now(&paths)), compact(&format!("{{ {OTHER} }}")));
        }
    }

    #[tokio::test]
    async fn a_file_the_run_broke_gets_the_document_from_before() {
        let (_root, paths) = profile();
        put(
            &paths,
            &format!(r#"{{ "A": {{ "version": "1" }}, {OTHER} }}"#),
        );
        let before = InstalledBefore::of(&paths.installed_json);
        put(&paths, r#"{ "A": { "vers"#);

        assert_eq!(write_back(&before, &paths).await, Ok(true));

        assert_eq!(
            compact(&now(&paths)),
            compact(&format!(
                r#"{{ "A": {{ "version": "1", "needs_verification": true }}, {OTHER} }}"#
            ))
        );
    }

    #[tokio::test]
    async fn a_record_that_could_not_be_read_before_is_never_written_over() {
        for after in [r#"{ "A": { "version": "2" } }"#, "not json"] {
            let (_root, paths) = profile();
            put(&paths, "not json");
            let before = InstalledBefore::of(&paths.installed_json);
            put(&paths, after);

            assert_eq!(write_back(&before, &paths).await, Err(LockError::Failed));

            assert_eq!(now(&paths), after);
        }
    }

    #[tokio::test]
    async fn a_lock_that_stays_held_ends_the_wait_and_leaves_the_file() {
        let (_root, paths) = profile();
        let before = InstalledBefore::of(&paths.installed_json);
        let after = r#"{ "A": { "version": "2" } }"#;
        put(&paths, after);
        let holder = lock_installed(&paths.installed_json).unwrap();
        let started = Instant::now();

        assert_eq!(write_back(&before, &paths).await, Err(LockError::Busy));

        assert!(started.elapsed() >= Duration::from_millis(50));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(now(&paths), after);
        drop(holder);
        assert_eq!(write_back(&before, &paths).await, Ok(true));
        // The lock was let go with the write's result.
        assert!(lock_installed(&paths.installed_json).is_ok());
    }
}
