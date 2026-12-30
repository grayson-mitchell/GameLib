//! What a running watch of a Steam game keeps for the next start (quick 261231-fqv):
//! `<appFolder>/launches/steam-<appId>-<hash>.followed`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::capture::launch_file_stem;
use super::record::{RecordError, RecordMember};
use crate::runner::RunnerName;

/// The format this build reads and writes.
pub const FOLLOWED_VERSION: u32 = 1;

const SUFFIX: &str = ".followed";

/// How many followed games one boot reads.
pub const FOLLOWED_CAP: usize = 64;

/// How many processes one record names.
pub const FOLLOWED_PIDS: usize = 64;

/// One followed game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FollowedGame {
    pub version: u32,
    pub app_id: String,
    pub pids: Vec<RecordMember>,
}

/// Where `app_id`'s record is kept.
pub fn followed_path(app_folder: &Path, app_id: &str) -> PathBuf {
    app_folder.join("launches").join(format!(
        "{}{SUFFIX}",
        launch_file_stem(RunnerName::Steam.as_str(), app_id)
    ))
}

/// Writes `followed`, replacing what was kept for the app before.
pub fn write_followed(_app_folder: &Path, _followed: &FollowedGame) -> Result<(), RecordError> {
    Ok(())
}

/// Removes `app_id`'s record. One that is already gone is fine.
pub fn remove_followed(_app_folder: &Path, _app_id: &str) -> Result<(), RecordError> {
    Ok(())
}

/// Every record on disk.
pub fn followed_games(_app_folder: &Path) -> Vec<FollowedGame> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::super::record::write_json;
    use super::*;

    fn followed(app_id: &str) -> FollowedGame {
        FollowedGame {
            version: FOLLOWED_VERSION,
            app_id: app_id.to_string(),
            pids: vec![RecordMember { pid: 7, stamp: 9 }],
        }
    }

    #[test]
    fn what_was_written_is_read_back_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(followed_games(dir.path()).is_empty());
        write_followed(dir.path(), &followed("10")).unwrap();
        write_followed(dir.path(), &followed("20")).unwrap();
        assert_eq!(followed_games(dir.path()).len(), 2);
        remove_followed(dir.path(), "10").unwrap();
        remove_followed(dir.path(), "10").unwrap();
        assert_eq!(followed_games(dir.path()), [followed("20")]);
    }

    #[test]
    fn a_record_names_at_most_the_capped_pids() {
        let dir = tempfile::tempdir().unwrap();
        let mut many = followed("10");
        many.pids = (1..=FOLLOWED_PIDS as u32 + 5)
            .map(|pid| RecordMember { pid, stamp: 9 })
            .collect();
        write_followed(dir.path(), &many).unwrap();
        assert_eq!(followed_games(dir.path())[0].pids.len(), FOLLOWED_PIDS);
    }

    #[test]
    fn a_file_that_is_no_record_is_removed_and_a_newer_builds_stays() {
        let dir = tempfile::tempdir().unwrap();
        write_followed(dir.path(), &followed("10")).unwrap();
        let ours = followed_path(dir.path(), "10");
        assert!(ours.exists(), "the record was written");
        // Misfiled: the content names another app than the path does.
        let misfiled = followed_path(dir.path(), "20");
        std::fs::copy(&ours, &misfiled).unwrap();
        let newer = followed_path(dir.path(), "30");
        let mut other = followed("30");
        other.version = FOLLOWED_VERSION + 1;
        write_json(&newer, &other).unwrap();
        std::fs::write(&ours, b"{").unwrap();
        assert!(followed_games(dir.path()).is_empty());
        assert!(!ours.exists() && !misfiled.exists() && newer.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_is_left_alone_and_a_file_others_can_read_is_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        write_followed(dir.path(), &followed("10")).unwrap();
        let open = followed_path(dir.path(), "10");
        assert!(open.exists(), "the record was written");
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
        let target = dir.path().join("target");
        std::fs::write(&target, b"not ours to touch").unwrap();
        let link = followed_path(dir.path(), "20");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(followed_games(dir.path()).is_empty());
        assert!(!open.exists());
        assert!(std::fs::symlink_metadata(&link).is_ok());
        assert_eq!(std::fs::read(&target).unwrap(), b"not ours to touch");
    }
}
