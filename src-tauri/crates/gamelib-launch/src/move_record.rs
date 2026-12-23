//! GameLib's own record of a move in progress (98.2 review CR-01). The movers refuse a destination that already holds
//! something, and this record is the one thing that lets an interrupted move go on into what it left behind. It is kept
//! in the app data folder, never in the destination, so nothing already at a destination can vouch for itself.
//!
//! One file per game and destination, `<app folder>/moves-in-progress/<runner>-<name>-<hash>.json`, holding the runner,
//! the app name, the source and the destination. It is written before the first file moves and removed when the move
//! completes. A move of the same game to another folder writes its own record beside the first, so what the first
//! attempt left in its destination stays vouched for (user decision, quick 261223-hqo).
//!
//! `<hash>` is the first 6 bytes of SHA-256 over the app name, a NUL byte and the destination text as recorded, as 12
//! lowercase hex characters. The source is not in the name. The hash must stay stable (a test pins it): a change would
//! orphan every record across an upgrade. The one-per-game file of before, `<runner>-<name>.json`, is never read: its
//! name lacks the hash, so it vouches for nothing (no users yet, so no back-compat).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The folder of the records, inside the app data folder.
pub const MOVE_RECORDS_DIR: &str = "moves-in-progress";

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

impl MoveRecord<'_> {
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
        let mut hasher = Sha256::new();
        hasher.update(self.app_name.as_bytes());
        hasher.update([0u8]);
        hasher.update(self.to.as_bytes());
        let mut hash = String::with_capacity(12);
        for byte in &hasher.finalize()[..6] {
            let _ = write!(hash, "{byte:02x}");
        }
        self.app_folder
            .join(MOVE_RECORDS_DIR)
            .join(format!("{}-{name}-{hash}.json", self.runner))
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

    /// Writes the record, whole or not at all.
    pub fn write(&self) -> std::io::Result<()> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let file = self.file();
        std::fs::create_dir_all(self.app_folder.join(MOVE_RECORDS_DIR))?;
        let temp = file.with_extension(format!(
            "tmp{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&temp, self.value().to_string())?;
        std::fs::rename(&temp, &file).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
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
}
