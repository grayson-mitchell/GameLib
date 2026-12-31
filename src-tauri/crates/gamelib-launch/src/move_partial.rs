//! The temporary file a killed rsync leaves at the destination (quick 261230-scz): the one test for it, shared by Finish
//! move and Delete leftover, and the walk that finds them in a destination.
//!
//! The names. openrsync (macOS's `/usr/bin/rsync`) leaves a dot, the whole file name, a dot and 10 letters or digits, so
//! `.hidden.dat` gives `..hidden.dat.XXXXXXXXXX`. GNU rsync (`get_tmpname` in its `receiver.c`) uses 6 characters and
//! drops a name's own leading dot, so `.hidden.dat` gives `.hidden.dat.XXXXXX`. Both sit in the folder of the real file.
//!
//! The dates. A finished file carries the source's date (`--archive`). An unfinished one has the time it was written,
//! which is after the move's record was written, because the record is written before rsync is spawned. A name the source
//! lacks proves nothing on its own: GNU's `--remove-source-files` takes real files out of the source as they arrive.
//!
//! The rule: every condition of [`is_partial`] must hold, and anything unreadable or unsure is not a temp file. A wrong
//! yes deletes a file of the game; a wrong no only leaves junk behind. Nothing here deletes.

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Whether `file` is what a killed rsync had not finished. `metadata` is the file's own (a link not followed), `twin` is
/// the same relative folder in the other tree, and `started` is when the move's record was written. All of these hold:
///
/// - the host is unix (no rsync runs on Windows);
/// - it is a regular file;
/// - its name is UTF-8: a dot, a real name, a dot and 6 or 10 ASCII letters or digits;
/// - a regular file (not a link) of at least its size stands at the real name, in its own folder or in `twin`. With 6
///   characters the real name with a dot in front counts too, since GNU drops it;
/// - it was not last written before `started`.
pub(crate) fn is_partial(
    file: &Path,
    metadata: &Metadata,
    twin: &Path,
    started: SystemTime,
) -> bool {
    if !cfg!(unix) || !metadata.is_file() {
        return false;
    }
    let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str()))
    else {
        return false;
    };
    let Some((real, suffix)) = name
        .strip_prefix('.')
        .and_then(|rest| rest.rsplit_once('.'))
    else {
        return false;
    };
    if real.is_empty()
        || !matches!(suffix.len(), 6 | 10)
        || !suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return false;
    }
    let mut real_names = vec![real.to_string()];
    if suffix.len() == 6 {
        real_names.push(format!(".{real}"));
    }
    let has_real_file = real_names.iter().any(|real| {
        [folder, twin].iter().any(|folder| {
            std::fs::symlink_metadata(folder.join(real))
                .is_ok_and(|there| there.is_file() && there.len() >= metadata.len())
        })
    });
    has_real_file && metadata.modified().is_ok_and(|written| written >= started)
}

/// The files under `destination` that [`is_partial`] holds for and where nothing stands at the same relative path in
/// `source`. `destination` must be a real folder and `source` a folder that is there, else there are none. The two trees
/// are walked in step; no link is followed. A folder that cannot be read is skipped, the walk ends past `cap` entries
/// with what it found (each path was judged on its own), and a walk `stopped` ended answers nothing.
pub(crate) fn find_partials(
    destination: &Path,
    source: &Path,
    started: SystemTime,
    cap: u64,
    stopped: &dyn Fn() -> bool,
) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !std::fs::symlink_metadata(destination).is_ok_and(|there| there.is_dir())
        || !std::fs::metadata(source).is_ok_and(|there| there.is_dir())
    {
        return found;
    }
    let mut seen: u64 = 0;
    let mut pending = vec![(destination.to_path_buf(), source.to_path_buf())];
    while let Some((folder, twin)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries {
            if stopped() {
                return Vec::new();
            }
            seen += 1;
            if seen > cap {
                return found;
            }
            let Ok(entry) = entry else {
                continue;
            };
            // Neither follows a link.
            let (Ok(kind), Ok(metadata)) = (entry.file_type(), entry.metadata()) else {
                continue;
            };
            let path = entry.path();
            let there = twin.join(entry.file_name());
            if kind.is_dir() {
                // Only a real folder, or nothing, stands for it in the source: a link there would be followed.
                let walkable = match std::fs::symlink_metadata(&there) {
                    Ok(there) => there.is_dir(),
                    Err(error) => error.kind() == std::io::ErrorKind::NotFound,
                };
                if walkable {
                    pending.push((path, there));
                }
            } else if is_partial(&path, &metadata, &twin, started)
                && matches!(std::fs::symlink_metadata(&there),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound)
            {
                found.push(path);
            }
        }
    }
    found
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::time::{Duration, UNIX_EPOCH};

    /// The record's date: a fixed whole second, in the past.
    fn started() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_700_000_000)
    }

    fn later() -> SystemTime {
        started() + Duration::from_secs(60)
    }

    /// Writes `length` bytes at `path`, dated `when`.
    fn put(path: &Path, length: usize, when: SystemTime) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; length]).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    }

    /// A destination folder (`own`) and the same folder of the source (`twin`).
    struct Pair {
        _dir: tempfile::TempDir,
        root: PathBuf,
        own: PathBuf,
        twin: PathBuf,
    }

    impl Pair {
        fn new() -> Pair {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_path_buf();
            let own = root.join("new");
            let twin = root.join("old");
            fs::create_dir_all(&own).unwrap();
            fs::create_dir_all(&twin).unwrap();
            Pair {
                _dir: dir,
                root,
                own,
                twin,
            }
        }

        fn partial(&self, name: &str) -> bool {
            let file = self.own.join(name);
            let metadata = fs::symlink_metadata(&file).unwrap();
            is_partial(&file, &metadata, &self.twin, started())
        }

        fn found(&self) -> Vec<PathBuf> {
            self.walk(100, &|| false)
        }

        fn walk(&self, cap: u64, stopped: &dyn Fn() -> bool) -> Vec<PathBuf> {
            let mut found = find_partials(&self.own, &self.twin, started(), cap, stopped);
            found.sort();
            found
        }
    }

    const TEMP: &str = ".big.bank.Tm0MBfH9zq";

    /// The positive case: a 10-byte temp file written a minute after the record, its 100-byte real file in the source.
    fn usual() -> Pair {
        let pair = Pair::new();
        put(&pair.own.join(TEMP), 10, later());
        put(&pair.twin.join("big.bank"), 100, started());
        pair
    }

    /// A temp file at `name` beside nothing, and a 100-byte real file at `real` in the source.
    fn named(name: &str, real: &str) -> bool {
        let pair = Pair::new();
        put(&pair.own.join(name), 10, later());
        put(&pair.twin.join(real), 100, started());
        pair.partial(name)
    }

    #[test]
    fn a_temp_file_of_either_rsync_is_one() {
        assert!(usual().partial(TEMP));
        assert!(named(".big.bank.Ab3dE9", "big.bank"), "6 characters");

        let same_size = usual();
        put(&same_size.own.join(TEMP), 100, later());
        assert!(same_size.partial(TEMP), "as large as the real file");

        let same_date = usual();
        put(&same_date.own.join(TEMP), 10, started());
        assert!(same_date.partial(TEMP), "dated as the record");

        let beside = Pair::new();
        put(&beside.own.join(TEMP), 10, later());
        put(&beside.own.join("big.bank"), 100, started());
        assert!(beside.partial(TEMP), "the real file beside it");

        assert!(named("..hidden.dat.Tm0MBfH9zq", ".hidden.dat"), "openrsync");
        assert!(named(".hidden.dat.Ab3dE9", ".hidden.dat"), "GNU");
    }

    #[test]
    fn an_older_file_is_not_one() {
        let pair = usual();
        put(&pair.own.join(TEMP), 10, started() - Duration::from_secs(1));
        assert!(!pair.partial(TEMP));
    }

    #[test]
    fn a_file_with_no_real_file_is_not_one() {
        let pair = usual();
        fs::remove_file(pair.twin.join("big.bank")).unwrap();
        assert!(!pair.partial(TEMP));
    }

    #[test]
    fn a_folder_or_a_link_at_the_real_name_is_not_a_real_file() {
        let folder = usual();
        fs::remove_file(folder.twin.join("big.bank")).unwrap();
        fs::create_dir(folder.twin.join("big.bank")).unwrap();
        assert!(!folder.partial(TEMP), "a folder");

        let link = usual();
        fs::remove_file(link.twin.join("big.bank")).unwrap();
        put(&link.root.join("elsewhere"), 100, started());
        symlink(link.root.join("elsewhere"), link.twin.join("big.bank")).unwrap();
        assert!(!link.partial(TEMP), "a link");
    }

    #[test]
    fn a_name_of_another_shape_is_not_one() {
        for name in [
            ".big.bank.Ab3dE",
            ".big.bank.Ab3dE9x",
            ".big.bank.Tm0MBfH9z",
            ".big.bank.Tm0MBfH9zqx",
            ".big.bank.Tm0MB-H9zq",
            ".big.bank.Tm0MB_H9zq",
            // Ten bytes, two of them one letter outside ASCII.
            ".big.bank.Tm0MBfH9\u{e9}",
            "big.bank.Tm0MBfH9zq",
        ] {
            let real = if name.starts_with('.') {
                "big.bank"
            } else {
                "ig.bank"
            };
            assert!(!named(name, real), "{name}");
        }
        assert!(!named("..Ab3dE9", "big.bank"), "an empty real name");
    }

    #[test]
    fn a_file_larger_than_the_real_one_is_not_one() {
        let pair = usual();
        put(&pair.own.join(TEMP), 101, later());
        assert!(!pair.partial(TEMP));
    }

    #[test]
    fn a_link_with_a_matching_name_is_not_one() {
        let pair = usual();
        fs::remove_file(pair.own.join(TEMP)).unwrap();
        put(&pair.own.join("t"), 1, later());
        symlink("t", pair.own.join(TEMP)).unwrap();
        assert!(!pair.partial(TEMP));
    }

    #[test]
    fn a_10_character_name_does_not_get_a_dot_put_back() {
        assert!(!named(".hidden.dat.Tm0MBfH9zq", ".hidden.dat"));
    }

    #[test]
    fn the_walk_finds_one_in_a_nested_folder() {
        let pair = Pair::new();
        put(&pair.own.join("a/b").join(TEMP), 10, later());
        put(&pair.twin.join("a/b/big.bank"), 100, started());
        assert_eq!(pair.found(), [pair.own.join("a/b").join(TEMP)]);
    }

    #[test]
    fn the_walk_leaves_one_the_source_also_has() {
        let pair = usual();
        assert_eq!(pair.found(), [pair.own.join(TEMP)]);
        put(&pair.twin.join(TEMP), 10, started());
        assert!(pair.found().is_empty());
    }

    #[test]
    fn the_walk_enters_no_linked_folder() {
        let pair = usual();
        let elsewhere = pair.root.join("elsewhere");
        put(&elsewhere.join(TEMP), 10, later());
        put(&elsewhere.join("big.bank"), 100, started());
        symlink(&elsewhere, pair.own.join("linked")).unwrap();
        assert_eq!(pair.found(), [pair.own.join(TEMP)]);
    }

    #[test]
    fn the_walk_looks_for_no_real_file_through_a_linked_source_folder() {
        let pair = Pair::new();
        put(&pair.own.join("sub").join(TEMP), 10, later());
        put(&pair.root.join("elsewhere/big.bank"), 100, started());
        symlink(pair.root.join("elsewhere"), pair.twin.join("sub")).unwrap();
        assert!(pair.found().is_empty());
    }

    #[test]
    fn the_walk_answers_nothing_without_both_folders_or_once_stopped() {
        let pair = usual();
        put(&pair.own.join("big.bank"), 100, started());

        assert!(pair.walk(100, &|| true).is_empty(), "stopped");

        let linked = pair.root.join("linked");
        symlink(&pair.own, &linked).unwrap();
        assert!(
            find_partials(&linked, &pair.twin, started(), 100, &|| false).is_empty(),
            "the destination is a link"
        );
        let gone = pair.root.join("gone");
        assert!(
            find_partials(&pair.own, &gone, started(), 100, &|| false).is_empty(),
            "the source is not there"
        );
        assert_eq!(pair.found(), [pair.own.join(TEMP)]);
    }

    #[test]
    fn the_walk_stops_past_its_cap() {
        let pair = Pair::new();
        for name in [".big.bank.Ab3dE1", ".big.bank.Ab3dE2", ".big.bank.Ab3dE3"] {
            put(&pair.own.join(name), 10, later());
        }
        put(&pair.twin.join("big.bank"), 100, started());
        assert_eq!(pair.walk(3, &|| false).len(), 3);
        assert_eq!(pair.walk(2, &|| false).len(), 2);
        assert!(pair.walk(0, &|| false).is_empty());
    }
}
