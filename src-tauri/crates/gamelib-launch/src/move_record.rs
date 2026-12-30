//! GameLib's own record of a move in progress (98.2 review CR-01). The movers refuse a destination that already holds
//! something, and this record is the one thing that lets an interrupted move go on into what it left behind. It is kept
//! in the app data folder, never in the destination, so nothing already at a destination can vouch for itself.
//!
//! One file per game and destination, `<app folder>/moves-in-progress/<runner>-<name>-<hash>.json`, holding the runner,
//! the app name, the source and the destination. It is written before the first file moves and removed when the move
//! completes. A move of the same game to another folder writes its own record beside the first, so what the first
//! attempt left in its destination stays vouched for (user decision, quick 261223-hqo).
//!
//! [`unfinished_moves`] reads the records back, for the line the Install tab shows about a move that was interrupted
//! and for the delete of what it left behind (quick 261230-l01, [`crate::move_leftover`]).
//!
//! `<hash>` is the first 6 bytes of SHA-256 over the app name, a NUL byte and the destination text as recorded, as 12
//! lowercase hex characters. The source is not in the name. The hash must stay stable (a test pins it): a change would
//! orphan every record across an upgrade. The one-per-game file of before, `<runner>-<name>.json`, is never read: its
//! name lacks the hash, so it vouches for nothing (no users yet, so no back-compat).
//!
//! A finished move from X to Y runs [`MoveRecord::complete`]: it removes its own record, re-bases every other record of
//! the game whose source was X onto Y (the game's files now live at Y, so a later move from Y into that leftover
//! resumes), removes the game's record whose destination is X (the folder just left), and removes the one-per-game file
//! of before. Records of other games and runners are left as they are. A failed move settles nothing but its own record
//! ([`MoveRecord::clear`]).
//!
//! The date of a record's file is read ([`MoveRecord::started`], quick 261230-scz): a file at the destination that was
//! last written before it is not what that move left unfinished. [`MoveRecord::write`] refreshes the date on purpose: a
//! game file that a resume brings over must be older than the record that resume leaves behind.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The folder of the records, inside the app data folder.
pub const MOVE_RECORDS_DIR: &str = "moves-in-progress";

/// How many entries of the records folder one finished move reads. A record past the cap is only left un-re-based,
/// which errs toward refusing.
pub const MOVE_RECORDS_SCAN_CAP: usize = 1_024;

/// One move, as its record holds it.
pub struct MoveRecord<'a> {
    pub app_folder: &'a Path,
    pub runner: &'a str,
    pub app_name: &'a str,
    /// The install folder the move takes the files from.
    pub from: &'a str,
    /// The folder it puts them in.
    pub to: &'a str,
}

/// One record read back from the folder: a move that started and has not completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMove {
    /// [`MoveRecord::id`], what a caller outside the backend names the record by.
    pub id: String,
    pub runner: String,
    pub app_name: String,
    pub from: String,
    pub to: String,
}

impl HeldMove {
    /// The record again, in `app_folder`.
    pub fn record<'a>(&'a self, app_folder: &'a Path) -> MoveRecord<'a> {
        MoveRecord {
            app_folder,
            runner: &self.runner,
            app_name: &self.app_name,
            from: &self.from,
            to: &self.to,
        }
    }
}

/// One file of the records folder as JSON; `None` for anything but a `.json` file that parses.
fn read_record_file(path: &Path) -> Option<Value> {
    if path.extension().and_then(|e| e.to_str()) != Some("json") {
        return None;
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
}

/// Every authentic record in `app_folder`, sorted by destination. Authentic is a `.json` file whose four fields are
/// non-empty text and whose own fields compute its file name: anything else vouches for nothing, so it is left out.
/// It reads at most [`MOVE_RECORDS_SCAN_CAP`] entries, and writes and deletes nothing.
pub fn unfinished_moves(app_folder: &Path) -> Vec<HeldMove> {
    let Ok(entries) = std::fs::read_dir(app_folder.join(MOVE_RECORDS_DIR)) else {
        return Vec::new();
    };
    let mut moves: Vec<HeldMove> = entries
        .take(MOVE_RECORDS_SCAN_CAP)
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let value = read_record_file(&path)?;
            let text = |key: &str| {
                value
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            };
            let mut held = HeldMove {
                id: String::new(),
                runner: text("runner")?,
                app_name: text("appName")?,
                from: text("from")?,
                to: text("to")?,
            };
            let record = held.record(app_folder);
            if record.file() != path {
                return None;
            }
            held.id = record.id();
            Some(held)
        })
        .collect();
    moves.sort_by(|a, b| (&a.to, &a.runner, &a.app_name).cmp(&(&b.to, &b.runner, &b.app_name)));
    moves
}

/// Removes every record of the game, and the records folder when that leaves it empty: an uninstalled game has no move
/// left to finish (quick 261230-l01, D-03). It reads a record as [`MoveRecord::complete`] does, and never fails.
pub fn forget_moves(app_folder: &Path, runner: &str, app_name: &str) {
    let dir = app_folder.join(MOVE_RECORDS_DIR);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.take(MOVE_RECORDS_SCAN_CAP).flatten() {
            let path = entry.path();
            let of_this_game = read_record_file(&path).is_some_and(|held| {
                let text = |key: &str| held.get(key).and_then(Value::as_str);
                text("runner") == Some(runner) && text("appName") == Some(app_name)
            });
            if of_this_game {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = std::fs::remove_dir(&dir);
}

impl MoveRecord<'_> {
    /// The 12 hex characters of the record's file name, over the app name and the destination.
    pub fn id(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.app_name.as_bytes());
        hasher.update([0u8]);
        hasher.update(self.to.as_bytes());
        let mut hash = String::with_capacity(12);
        for byte in &hasher.finalize()[..6] {
            let _ = write!(hash, "{byte:02x}");
        }
        hash
    }

    /// The record's file, one per game and destination. A character a file name may not hold becomes `_`; the fields
    /// inside are what is compared.
    pub fn file(&self) -> PathBuf {
        let name: String = self
            .app_name
            .chars()
            .map(|c| match c {
                c if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
                _ => '_',
            })
            .collect();
        self.app_folder.join(MOVE_RECORDS_DIR).join(format!(
            "{}-{name}-{}.json",
            self.runner,
            self.id()
        ))
    }

    fn value(&self) -> Value {
        json!({ "runner": self.runner, "appName": self.app_name, "from": self.from, "to": self.to })
    }

    /// Whether a record says this same move was started and never completed. A record that cannot be read says nothing.
    pub fn matches(&self) -> bool {
        std::fs::read(self.file())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|held| held == self.value())
    }

    /// When the move this record is of last started: the date of its file, when it [`matches`](MoveRecord::matches).
    pub fn started(&self) -> Option<SystemTime> {
        if !self.matches() {
            return None;
        }
        std::fs::metadata(self.file()).ok()?.modified().ok()
    }

    /// Writes the record, whole or not at all.
    pub fn write(&self) -> std::io::Result<()> {
        self.write_dated(None)
    }

    /// [`MoveRecord::write`], with the file dated `date` when one is given. A date that cannot be set leaves the new
    /// one, which only makes fewer files count as unfinished.
    fn write_dated(&self, date: Option<SystemTime>) -> std::io::Result<()> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let file = self.file();
        std::fs::create_dir_all(self.app_folder.join(MOVE_RECORDS_DIR))?;
        let temp = file.with_extension(format!(
            "tmp{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&temp, self.value().to_string())?;
        if let Some(date) = date {
            let _ = std::fs::File::options()
                .write(true)
                .open(&temp)
                .and_then(|temp| temp.set_modified(date));
        }
        std::fs::rename(&temp, &file).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
    }

    /// Settles the records of a game after a move of it from `from` to `to` finished (the user's per-destination
    /// decision, quick 261223-hqo). Never fails and never panics: a finished move must not fail here.
    ///
    /// 1. This move's own record is removed.
    /// 2. Of the game's other records, one whose destination is `from` is removed (the folder the game just left has no
    ///    unfinished move into it left to take up), and one whose source is `from` is rewritten with `to` as its source
    ///    (the leftover still holds this game's files, and the game now lives at `to`). A later move from `to` into that
    ///    leftover resumes, and a move from any other folder is still refused. The undo of a move goes through the same
    ///    rule, so the forward move re-bases onto `to` and the put-back re-bases back.
    /// 3. A `.json` file naming this game that is not at the name its own fields compute (the one-per-game file of
    ///    before, or a record with no destination) is removed. A file that does not parse, or names another game, is left.
    /// 4. The records folder goes when that leaves it empty.
    ///
    /// A re-based record keeps its date ([`MoveRecord::started`]): what that move left unfinished in the leftover was
    /// written after it and before now, so a new date would have Delete leftover copy it into the game.
    ///
    /// The scan reads at most [`MOVE_RECORDS_SCAN_CAP`] entries of GameLib's own folder: no spawn, task or timer.
    pub fn complete(&self) {
        let _ = std::fs::remove_file(self.file());
        let dir = self.app_folder.join(MOVE_RECORDS_DIR);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.take(MOVE_RECORDS_SCAN_CAP).flatten() {
                self.settle(&entry.path());
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }

    /// One of the records folder's files, settled by the rules of [`MoveRecord::complete`].
    fn settle(&self, path: &Path) {
        let Some(held) = read_record_file(path) else {
            return;
        };
        let text = |key: &str| held.get(key).and_then(Value::as_str);
        if text("runner") != Some(self.runner) || text("appName") != Some(self.app_name) {
            return;
        }
        let Some(to) = text("to") else {
            let _ = std::fs::remove_file(path);
            return;
        };
        let theirs = MoveRecord {
            app_folder: self.app_folder,
            runner: self.runner,
            app_name: self.app_name,
            from: text("from").unwrap_or_default(),
            to,
        };
        if theirs.file() != path || to == self.from {
            let _ = std::fs::remove_file(path);
        } else if theirs.from == self.from {
            // Read before the write renames over it.
            let date = std::fs::metadata(path)
                .and_then(|metadata| metadata.modified())
                .ok();
            let _ = MoveRecord {
                from: self.to,
                ..theirs
            }
            .write_dated(date);
        }
    }

    /// Removes the record, and the records folder when that leaves it empty. A record that stays behind only lets this
    /// same move go on.
    pub fn clear(&self) {
        let _ = std::fs::remove_file(self.file());
        let _ = std::fs::remove_dir(self.app_folder.join(MOVE_RECORDS_DIR));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn record<'a>(app_folder: &'a Path, runner: &'a str, to: &'a str) -> MoveRecord<'a> {
        MoveRecord {
            app_folder,
            runner,
            app_name: "app",
            from: "/x/old/app",
            to,
        }
    }

    /// The name must stay stable: a change would orphan every record across an upgrade.
    #[test]
    fn the_record_file_is_one_per_destination_and_its_name_is_pinned() {
        let af = Path::new("/af");
        let dir = af.join(MOVE_RECORDS_DIR);
        let first = record(af, "legendary", "/x/new/app").file();
        assert_eq!(first.parent().unwrap(), dir);
        assert_eq!(
            first.file_name().unwrap(),
            "legendary-app-1e2ca8547c4c.json"
        );
        let second = record(af, "legendary", "/x/other/app").file();
        assert_eq!(second.parent().unwrap(), dir);
        assert_eq!(
            second.file_name().unwrap(),
            "legendary-app-75bf777116ad.json"
        );
        let other_source = MoveRecord {
            from: "/y/somewhere/app",
            ..record(af, "legendary", "/x/new/app")
        };
        assert_eq!(other_source.file(), first, "the source is not in the name");
        let gog = record(af, "gog", "/x/new/app").file();
        assert!(gog
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("gog-app-"));
    }

    fn write_record(
        app_folder: &Path,
        runner: &str,
        app_name: &str,
        from: &str,
        to: &str,
    ) -> PathBuf {
        let record = MoveRecord {
            app_folder,
            runner,
            app_name,
            from,
            to,
        };
        record.write().unwrap();
        record.file()
    }

    #[test]
    fn started_is_the_date_of_a_record_that_matches() {
        let dir = tempfile::tempdir().unwrap();
        let own = record(dir.path(), "legendary", "/x/new/app");
        assert_eq!(own.started(), None, "missing");

        own.write().unwrap();
        let when = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(own.file())
            .unwrap()
            .set_modified(when)
            .unwrap();
        assert_eq!(own.started(), Some(when));

        let other_source = MoveRecord {
            from: "/y/somewhere/app",
            ..record(dir.path(), "legendary", "/x/new/app")
        };
        assert_eq!(other_source.started(), None, "another source");

        std::fs::write(own.file(), "not json").unwrap();
        assert_eq!(own.started(), None, "not JSON");
    }

    #[test]
    fn move_records_of_a_game_are_all_forgotten_and_others_are_left() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        let records = af.join(MOVE_RECORDS_DIR);
        let first = write_record(af, "legendary", "app", "/x/a", "/x/b");
        let second = write_record(af, "legendary", "app", "/x/a", "/x/c");
        let no_destination = records.join("legendary-app.json");
        std::fs::write(
            &no_destination,
            json!({"runner":"legendary","appName":"app"}).to_string(),
        )
        .unwrap();
        let wrong_name = records.join("anything.json");
        std::fs::write(
            &wrong_name,
            json!({"runner":"legendary","appName":"app","from":"/x/a","to":"/x/z"}).to_string(),
        )
        .unwrap();
        let other_game = write_record(af, "legendary", "other", "/x/a", "/x/e");
        let other_runner = write_record(af, "gog", "app", "/x/a", "/x/f");
        let junk = records.join("junk.json");
        std::fs::write(&junk, "not json").unwrap();

        forget_moves(af, "legendary", "app");

        for gone in [&first, &second, &no_destination, &wrong_name] {
            assert!(!gone.exists(), "{gone:?}");
        }
        for kept in [&other_game, &other_runner, &junk] {
            assert!(kept.exists(), "{kept:?}");
        }

        let alone = tempfile::tempdir().unwrap();
        write_record(alone.path(), "nile", "app", "/x/a", "/x/b");
        forget_moves(alone.path(), "nile", "app");
        assert!(!alone.path().join(MOVE_RECORDS_DIR).exists());
    }

    #[test]
    fn a_completed_move_moves_the_games_other_records_onto_its_new_folder() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        let own = write_record(af, "legendary", "app", "/x/a", "/x/b");
        let rebased = write_record(af, "legendary", "app", "/x/a", "/x/c");
        let elsewhere = write_record(af, "legendary", "app", "/x/w", "/x/d");
        let left = write_record(af, "legendary", "app", "/x/v", "/x/a");
        let other_game = write_record(af, "legendary", "other", "/x/a", "/x/e");
        let other_runner = write_record(af, "gog", "app", "/x/a", "/x/f");
        let kept = [&elsewhere, &other_game, &other_runner].map(|f| std::fs::read(f).unwrap());

        MoveRecord {
            app_folder: af,
            runner: "legendary",
            app_name: "app",
            from: "/x/a",
            to: "/x/b",
        }
        .complete();

        assert!(!own.exists());
        assert!(rebased.exists(), "a re-based record keeps its file");
        assert!(MoveRecord {
            app_folder: af,
            runner: "legendary",
            app_name: "app",
            from: "/x/b",
            to: "/x/c",
        }
        .matches());
        assert!(
            !MoveRecord {
                app_folder: af,
                runner: "legendary",
                app_name: "app",
                from: "/x/a",
                to: "/x/c",
            }
            .matches(),
            "the source it had no longer vouches"
        );
        assert!(
            !left.exists(),
            "the record of the folder just left was kept"
        );
        for (file, bytes) in [&elsewhere, &other_game, &other_runner].iter().zip(kept) {
            assert_eq!(std::fs::read(file).unwrap(), bytes);
        }
    }

    #[test]
    fn a_rebased_record_keeps_its_date_and_a_plain_write_gives_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        let file = write_record(af, "legendary", "app", "/x/a", "/x/c");
        let when = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(when)
            .unwrap();
        let seconds = |date: SystemTime| date.duration_since(UNIX_EPOCH).unwrap().as_secs();

        MoveRecord {
            app_folder: af,
            runner: "legendary",
            app_name: "app",
            from: "/x/a",
            to: "/x/b",
        }
        .complete();

        let rebased = MoveRecord {
            app_folder: af,
            runner: "legendary",
            app_name: "app",
            from: "/x/b",
            to: "/x/c",
        };
        assert_eq!(rebased.started().map(seconds), Some(seconds(when)));
        rebased.write().unwrap();
        assert!(rebased.started().unwrap() > when);
    }

    #[test]
    fn a_completed_move_deletes_the_one_per_game_file_of_before_and_leaves_what_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        let records = af.join(MOVE_RECORDS_DIR);
        let own = MoveRecord {
            app_folder: af,
            runner: "legendary",
            app_name: "app",
            from: "/x/a",
            to: "/x/b",
        };
        own.write().unwrap();
        let old_shape = records.join("legendary-app.json");
        std::fs::write(
            &old_shape,
            json!({"runner":"legendary","appName":"app","from":"/x/a","to":"/x/z"}).to_string(),
        )
        .unwrap();
        let other = records.join("legendary-other.json");
        std::fs::write(
            &other,
            json!({"runner":"legendary","appName":"other","from":"/x/a","to":"/x/z"}).to_string(),
        )
        .unwrap();
        let junk = records.join("junk.json");
        std::fs::write(&junk, "not json").unwrap();
        let other_bytes = std::fs::read(&other).unwrap();

        own.complete();

        assert!(!old_shape.exists());
        assert_eq!(std::fs::read(&other).unwrap(), other_bytes);
        assert_eq!(std::fs::read(&junk).unwrap(), b"not json");

        let alone = tempfile::tempdir().unwrap();
        let own = MoveRecord {
            app_folder: alone.path(),
            ..own
        };
        own.write().unwrap();
        own.complete();
        assert!(!alone.path().join(MOVE_RECORDS_DIR).exists());
    }

    #[test]
    fn unfinished_moves_lists_every_record_of_the_folder_in_order_with_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        assert!(unfinished_moves(af).is_empty(), "no records folder yet");
        write_record(af, "legendary", "app", "/x/old/app", "/x/other/app");
        write_record(af, "legendary", "app", "/x/old/app", "/x/new/app");

        let held = unfinished_moves(af);

        let got: Vec<(&str, &str)> = held
            .iter()
            .map(|m| (m.to.as_str(), m.id.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("/x/new/app", "1e2ca8547c4c"),
                ("/x/other/app", "75bf777116ad"),
            ]
        );
        assert_eq!(held[0].runner, "legendary");
        assert_eq!(held[0].app_name, "app");
        assert_eq!(held[0].from, "/x/old/app");
        assert!(held[0].record(af).matches());
    }

    #[test]
    fn unfinished_moves_leaves_out_and_on_disk_whatever_does_not_vouch() {
        let dir = tempfile::tempdir().unwrap();
        let af = dir.path();
        let kept = write_record(af, "gog", "app", "/x/a", "/x/b");
        let records = af.join(MOVE_RECORDS_DIR);
        let good = json!({"runner":"gog","appName":"app","from":"/x/a","to":"/x/c"});
        let mut left: Vec<PathBuf> = Vec::new();
        let mut put = |name: PathBuf, text: String| {
            std::fs::write(&name, text).unwrap();
            left.push(name);
        };
        put(records.join("junk.json"), "not json".to_string());
        // The right name for its own fields, with one field missing, empty or not text.
        for (case, (field, value)) in [
            ("runner", Value::Null),
            ("appName", json!("")),
            ("from", json!("")),
            ("from", json!(7)),
            ("to", Value::Null),
        ]
        .into_iter()
        .enumerate()
        {
            let mut bad = good.clone();
            bad["to"] = json!(format!("/x/{case}"));
            if value.is_null() {
                bad.as_object_mut().unwrap().remove(field);
            } else {
                bad[field] = value;
            }
            let text = |key: &str| bad.get(key).and_then(Value::as_str).unwrap_or_default();
            let name = MoveRecord {
                app_folder: af,
                runner: text("runner"),
                app_name: text("appName"),
                from: text("from"),
                to: text("to"),
            }
            .file();
            put(name, bad.to_string());
        }
        // Authentic fields at a name they do not compute, and a temporary file at the right one.
        put(records.join("gog-app.json"), good.to_string());
        let temporary = MoveRecord {
            app_folder: af,
            runner: "gog",
            app_name: "app",
            from: "/x/a",
            to: "/x/c",
        }
        .file()
        .with_extension("tmp1-0");
        put(temporary, good.to_string());

        let held = unfinished_moves(af);

        assert_eq!(held.len(), 1, "{held:?}");
        assert_eq!(held[0].to, "/x/b");
        assert!(kept.exists());
        for file in left {
            assert!(file.exists(), "{file:?} was removed");
        }
    }
}
