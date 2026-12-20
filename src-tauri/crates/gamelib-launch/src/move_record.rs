//! GameLib's own record of a move in progress (98.2 review CR-01). The movers refuse a destination that already holds
//! something, and this record is the one thing that lets an interrupted move go on into what it left behind. It is kept
//! in the app data folder, never in the destination, so nothing already at a destination can vouch for itself.
//!
//! One file per game, `<app folder>/moves-in-progress/<runner>-<name>.json`, holding the runner, the app name, the
//! source and the destination. It is written before the first file moves and removed when the move completes. A move of
//! the same game somewhere else replaces it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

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
    /// The record's file. A character a file name may not hold becomes `_`; the fields inside are what is compared.
    pub fn file(&self) -> PathBuf {
        let name: String = self
            .app_name
            .chars()
            .map(|c| match c {
                c if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
                _ => '_',
            })
            .collect();
        self.app_folder
            .join(MOVE_RECORDS_DIR)
            .join(format!("{}-{name}.json", self.runner))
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
