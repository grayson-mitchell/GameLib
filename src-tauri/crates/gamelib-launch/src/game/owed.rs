//! The after script a Steam game owes, kept on disk (quick 261230-tdo): `<appFolder>/launches/steam-<appId>-<hash>.owed`.
//!
//! The funnel never runs a Steam game, so no [`LaunchRecord`](super::record::LaunchRecord) is written for one and the boot scan of
//! those records does not see it (it reads `.json` files only). This file goes through the same checked read and atomic write.
//! It holds no script and no settings: whoever settles it runs the script the settings name then, as an after script always
//! does. Who writes, claims and settles it is `gamelib_steamlaunch::scripts`.

use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::capture::launch_file_stem;
use super::readopt::record_names;
use super::record::{is_ours_regular_file, read_checked, remove_record, write_json, RecordError};
use crate::runner::RunnerName;

/// The format this build reads and writes.
pub const OWED_VERSION: u32 = 1;

const SUFFIX: &str = ".owed";

/// How many owed scripts one boot reads.
pub const OWED_CAP: usize = 64;

/// The process a launch without Steam started, by which the next start knows whether the game is still open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwedGame {
    pub pid: u32,
    /// Its `probe::start_time` stamp.
    pub stamp: Option<u64>,
    pub install_path: String,
}

/// One owed after script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwedScript {
    pub version: u32,
    pub app_id: String,
    /// The prefix the script is told.
    pub prefix: Option<PathBuf>,
    /// `None` for a bridged game, and for a launch that was cut short before its game started.
    pub game: Option<OwedGame>,
}

/// Where `app_id`'s owed after script is kept.
pub fn owed_path(app_folder: &Path, app_id: &str) -> PathBuf {
    app_folder.join("launches").join(format!(
        "{}{SUFFIX}",
        launch_file_stem(RunnerName::Steam.as_str(), app_id)
    ))
}

/// Writes `owed`, replacing what the app owed before.
pub fn write_owed(app_folder: &Path, owed: &OwedScript) -> Result<(), RecordError> {
    write_json(&owed_path(app_folder, &owed.app_id), owed)
}

/// Removes `app_id`'s file. One that is already gone is fine.
pub fn remove_owed(app_folder: &Path, app_id: &str) -> Result<(), RecordError> {
    remove_record(&owed_path(app_folder, app_id))
}

/// The checked read of one small file of the `launches` folder, of exactly `version`.
pub(super) fn read_kept<T: DeserializeOwned>(path: &Path, version: u32) -> Result<T, RecordError> {
    let value: serde_json::Value =
        serde_json::from_slice(&read_checked(path)?).map_err(|_| RecordError::Decode)?;
    if value.get("version").and_then(serde_json::Value::as_u64) != Some(u64::from(version)) {
        return Err(RecordError::Version);
    }
    serde_json::from_value(value).map_err(|_| RecordError::Decode)
}

/// Every file of the `launches` folder ending in `suffix` that reads as a `T` of `version` and lies where `path_of` puts it,
/// at most `cap` files looked at. A file that is none (undecodable, or not at its own path) is removed when it is ours; a
/// newer build's stays.
pub(super) fn kept_files<T: DeserializeOwned>(
    app_folder: &Path,
    suffix: &str,
    version: u32,
    cap: usize,
    path_of: impl Fn(&T) -> PathBuf,
) -> Vec<T> {
    let dir = app_folder.join("launches");
    let mut found = Vec::new();
    for name in record_names(&dir, suffix).into_iter().take(cap) {
        let path = dir.join(name);
        match read_kept::<T>(&path, version) {
            Ok(kept) if path_of(&kept) == path => found.push(kept),
            Ok(_) | Err(RecordError::Decode | RecordError::TooLarge | RecordError::Insecure) => {
                if is_ours_regular_file(&path) {
                    let _ = remove_record(&path);
                }
            }
            Err(_) => {}
        }
    }
    found
}

/// Every owed after script on disk, at most [`OWED_CAP`]; the rest waits for a later start. A file that is none (undecodable,
/// or not at the path its own appId names) is removed when it is ours; a newer build's stays.
pub fn owed_scripts(app_folder: &Path) -> Vec<OwedScript> {
    kept_files(
        app_folder,
        SUFFIX,
        OWED_VERSION,
        OWED_CAP,
        |owed: &OwedScript| owed_path(app_folder, &owed.app_id),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owed(app_id: &str) -> OwedScript {
        OwedScript {
            version: OWED_VERSION,
            app_id: app_id.to_string(),
            prefix: Some(PathBuf::from("/b")),
            game: Some(OwedGame {
                pid: 7,
                stamp: Some(9),
                install_path: "/g".to_string(),
            }),
        }
    }

    #[test]
    fn what_was_written_is_read_back_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(owed_scripts(dir.path()).is_empty());
        write_owed(dir.path(), &owed("10")).unwrap();
        write_owed(dir.path(), &owed("20")).unwrap();
        assert_eq!(owed_scripts(dir.path()).len(), 2);
        remove_owed(dir.path(), "10").unwrap();
        remove_owed(dir.path(), "10").unwrap();
        assert_eq!(owed_scripts(dir.path()), [owed("20")]);
    }

    #[test]
    fn a_file_that_is_no_owed_script_is_removed_and_a_newer_builds_stays() {
        let dir = tempfile::tempdir().unwrap();
        write_owed(dir.path(), &owed("10")).unwrap();
        let ours = owed_path(dir.path(), "10");
        // Misfiled: the content names another app than the path does.
        let misfiled = owed_path(dir.path(), "20");
        std::fs::copy(&ours, &misfiled).unwrap();
        let newer = owed_path(dir.path(), "30");
        let mut other = owed("30");
        other.version = OWED_VERSION + 1;
        write_json(&newer, &other).unwrap();
        std::fs::write(&ours, b"{").unwrap();
        assert!(owed_scripts(dir.path()).is_empty());
        assert!(!ours.exists() && !misfiled.exists() && newer.exists());
    }
}
