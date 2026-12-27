//! An installed Amazon game's files against nile's manifest (quick 261228-8i2), and the free space of the disk they are on.
//!
//! An install or update looks at sizes ([`check_sizes`]), a Verify reads every file ([`damaged_by_contents`]).
//!
//! Only paths of [`crate::manifest::read`] are asked about, and in the size check each one's `<path>.patch` sibling.
//! Everything here only reads. The reading runs on a blocking thread that looks at its token between files and between the
//! blocks of a file, so a quit is not waited for: the op is dropped, its registrant with it, and the thread stops at its next
//! file or block.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::manifest::{join, ManifestFile};

/// Less free space than this is a full disk: nile says nothing when its own disk fills in the middle of a run.
pub const NO_SPACE_LEFT: u64 = 64 * 1024 * 1024;

/// The block a file is read in.
const BLOCK: usize = 1024 * 1024;

/// How many of `files` are damaged in `folder`: missing, no regular file, of another size, or with nile's leftover beside
/// them. nile writes each file as `<path>.patch` first and moves it into place, so a `.patch` left behind marks a download
/// that did not end, also where the old file has the right size. A game can own a real file of that name, so the sibling is
/// a leftover only when `manifest` (the whole new one) does not list it.
///
/// `None` when a shutdown stopped the check, or its thread failed: nothing is known then.
pub async fn check_sizes(
    folder: PathBuf,
    files: Vec<ManifestFile>,
    manifest: Vec<ManifestFile>,
    token: CancellationToken,
) -> Option<u64> {
    tokio::task::spawn_blocking(move || damaged_by_size(&folder, &files, &manifest, &token))
        .await
        .ok()
        .flatten()
}

fn damaged_by_size(
    folder: &Path,
    files: &[ManifestFile],
    manifest: &[ManifestFile],
    token: &CancellationToken,
) -> Option<u64> {
    // Without regard to case: a case-insensitive disk finds the file under either spelling.
    let listed: HashSet<String> = manifest.iter().map(|f| f.path.to_lowercase()).collect();
    let mut damaged = 0;
    for file in files {
        if token.is_cancelled() {
            return None;
        }
        let whole = std::fs::metadata(join(folder, &file.path))
            .is_ok_and(|found| found.is_file() && found.len() == file.size);
        let sibling = format!("{}.patch", file.path);
        let left_over = !listed.contains(&sibling.to_lowercase())
            && std::fs::metadata(join(folder, &sibling)).is_ok_and(|found| found.is_file());
        if !whole || left_over {
            damaged += 1;
        }
    }
    Some(damaged)
}

/// The files of `files` whose contents are not what the manifest says: missing, no regular file, of another size (and then
/// not read), unreadable or of another sha256. A `.patch` beside a file says nothing here, the contents do. The caller hands
/// in files that all have a sha256.
///
/// `None` when the token was cancelled, or the thread failed: nothing is known then.
pub async fn damaged_by_contents(
    folder: PathBuf,
    files: Vec<ManifestFile>,
    token: CancellationToken,
) -> Option<Vec<ManifestFile>> {
    tokio::task::spawn_blocking(move || {
        let mut block = vec![0; BLOCK];
        let mut damaged = Vec::new();
        for file in files {
            if token.is_cancelled() {
                return None;
            }
            if !holds(&join(&folder, &file.path), &file, &mut block, &token)? {
                damaged.push(file);
            }
        }
        Some(damaged)
    })
    .await
    .ok()
    .flatten()
}

/// Whether `path` is a regular file of the listed size and sha256; `None` when the token was cancelled.
fn holds(
    path: &Path,
    file: &ManifestFile,
    block: &mut [u8],
    token: &CancellationToken,
) -> Option<bool> {
    let sized =
        std::fs::metadata(path).is_ok_and(|found| found.is_file() && found.len() == file.size);
    if !sized {
        return Some(false);
    }
    let Ok(mut open) = File::open(path) else {
        return Some(false);
    };
    let mut hash = Sha256::new();
    loop {
        if token.is_cancelled() {
            return None;
        }
        match open.read(block) {
            Ok(0) => break,
            Ok(read) => hash.update(&block[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Some(false),
        }
    }
    let found: [u8; 32] = hash.finalize().into();
    Some(file.sha256 == Some(found))
}

/// The files of `new` an update had to bring: those whose path `old` does not list, or whose hash or size differs. All of
/// them when there is no old manifest. nile compares the two the same way.
pub fn changed(old: Option<&[ManifestFile]>, new: &[ManifestFile]) -> Vec<ManifestFile> {
    let Some(old) = old else {
        return new.to_vec();
    };
    let old: HashMap<&str, &ManifestFile> = old.iter().map(|f| (f.path.as_str(), f)).collect();
    new.iter()
        .filter(|file| {
            old.get(file.path.as_str())
                .is_none_or(|was| was.hash != file.hash || was.size != file.size)
        })
        .cloned()
        .collect()
}

/// The bytes a new file may still take on the disk of `folder`; `None` where the system does not say.
#[cfg(unix)]
pub fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;

    let name = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` is a plain C struct that all zeroes fills validly, `name` is NUL-terminated and outlives the call,
    // and the call writes only into `volume`, which is read only when it answers 0.
    let volume = unsafe {
        let mut volume: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(name.as_ptr(), &mut volume) == 0).then_some(volume)?
    };
    // The two fields are narrower than 64 bits on some systems.
    #[allow(clippy::unnecessary_cast)]
    Some((volume.f_bavail as u64).saturating_mul(volume.f_frsize as u64))
}

/// The bytes the user may still take on the disk of `folder`; `None` where the system does not say.
#[cfg(windows)]
pub fn free_bytes(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `name` is NUL-terminated and outlives the call, `free` is a valid place for the one value asked for, and the
    // two other outputs may be null.
    let answered = unsafe {
        GetDiskFreeSpaceExW(
            name.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (answered != 0).then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(path: &str, size: u64) -> ManifestFile {
        ManifestFile {
            path: path.to_string(),
            size,
            hash: Vec::new(),
            sha256: None,
        }
    }

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let target = join(dir.path(), path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, text).unwrap();
        }
        dir
    }

    async fn damaged(dir: &tempfile::TempDir, manifest: &[ManifestFile]) -> Option<u64> {
        check_sizes(
            dir.path().to_path_buf(),
            manifest.to_vec(),
            manifest.to_vec(),
            CancellationToken::new(),
        )
        .await
    }

    #[tokio::test]
    async fn a_missing_a_short_a_folder_and_a_left_over_file_are_each_damaged() {
        let dir = folder(&[
            ("bin/whole.exe", "1234"),
            ("short.pak", "12"),
            ("folder.pak/inside", "x"),
            ("patched.pak", "1234"),
            ("patched.pak.patch", "12"),
            ("empty.cfg", ""),
        ]);
        for (file, want) in [
            (listed("bin/whole.exe", 4), 0),
            (listed("empty.cfg", 0), 0),
            (listed("gone.pak", 4), 1),
            (listed("gone.cfg", 0), 1),
            (listed("short.pak", 4), 1),
            (listed("folder.pak", 1), 1),
            (listed("patched.pak", 4), 1),
        ] {
            let manifest = [file.clone()];
            assert_eq!(damaged(&dir, &manifest).await, Some(want), "{}", file.path);
        }
    }

    #[tokio::test]
    async fn a_game_that_owns_a_patch_file_is_whole_and_loses_it_like_any_other() {
        let manifest = [listed("mod.pak", 4), listed("mod.pak.patch", 2)];
        let whole = folder(&[("mod.pak", "1234"), ("mod.pak.patch", "12")]);
        assert_eq!(damaged(&whole, &manifest).await, Some(0));
        // The list is compared without regard to case, as a case-insensitive disk would find the file.
        let other_case = [listed("mod.pak", 4), listed("MOD.pak.PATCH", 2)];
        assert_eq!(
            check_sizes(
                whole.path().to_path_buf(),
                vec![other_case[0].clone()],
                other_case.to_vec(),
                CancellationToken::new(),
            )
            .await,
            Some(0)
        );
        let missing = folder(&[("mod.pak", "1234")]);
        assert_eq!(damaged(&missing, &manifest).await, Some(1));
        let short = folder(&[("mod.pak", "1234"), ("mod.pak.patch", "1")]);
        assert_eq!(damaged(&short, &manifest).await, Some(1));
    }

    #[tokio::test]
    async fn only_the_files_asked_about_are_counted() {
        let dir = folder(&[("a", "1")]);
        let manifest = vec![listed("a", 1), listed("gone", 1)];
        assert_eq!(
            check_sizes(
                dir.path().to_path_buf(),
                vec![manifest[0].clone()],
                manifest,
                CancellationToken::new(),
            )
            .await,
            Some(0)
        );
    }

    #[tokio::test]
    async fn a_cancelled_check_knows_nothing() {
        let dir = folder(&[]);
        let token = CancellationToken::new();
        token.cancel();
        let manifest = vec![listed("gone", 1)];
        assert_eq!(
            check_sizes(dir.path().to_path_buf(), manifest.clone(), manifest, token).await,
            None
        );
    }

    #[tokio::test]
    async fn contents_are_compared_and_a_patch_file_says_nothing() {
        let hashed = |path: &str, text: &str| ManifestFile {
            sha256: Some(Sha256::digest(text).into()),
            ..listed(path, text.len() as u64)
        };
        // Longer than one block.
        let long = "x".repeat(BLOCK + 7);
        let dir = folder(&[
            ("whole", "1234"),
            ("long", &long),
            ("changed", "1235"),
            ("short", "12"),
            ("empty", ""),
            ("patched", "1234"),
            ("patched.patch", "12"),
            ("folder/inside", "x"),
        ]);
        let files = vec![
            hashed("whole", "1234"),
            hashed("long", &long),
            hashed("changed", "1234"),
            hashed("short", "1234"),
            hashed("empty", ""),
            hashed("patched", "1234"),
            hashed("folder", "x"),
            hashed("gone", ""),
        ];
        let damaged = damaged_by_contents(
            dir.path().to_path_buf(),
            files.clone(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
        let names: Vec<&str> = damaged.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["changed", "short", "folder", "gone"]);
        let token = CancellationToken::new();
        token.cancel();
        assert_eq!(
            damaged_by_contents(dir.path().to_path_buf(), files, token).await,
            None
        );
    }

    #[test]
    fn an_update_changed_the_new_files_and_those_of_another_hash_or_size() {
        let file = |path: &str, size: u64, hash: u8| ManifestFile {
            hash: vec![hash],
            ..listed(path, size)
        };
        let old = [
            file("same", 1, 1),
            file("other hash", 1, 1),
            file("other size", 1, 1),
            file("removed", 1, 1),
        ];
        let new = [
            file("same", 1, 1),
            file("other hash", 1, 2),
            file("other size", 2, 1),
            file("added", 1, 1),
        ];
        let names = |files: Vec<ManifestFile>| -> Vec<String> {
            files.into_iter().map(|f| f.path).collect()
        };
        assert_eq!(
            names(changed(Some(&old), &new)),
            ["other hash", "other size", "added"]
        );
        assert_eq!(names(changed(None, &new)), names(new.to_vec()));
        assert_eq!(names(changed(Some(&new), &new)), Vec::<String>::new());
    }

    #[test]
    fn the_free_space_of_a_folder_is_read_and_of_none_is_not() {
        let dir = folder(&[]);
        assert!(free_bytes(dir.path()).is_some_and(|free| free > 0));
        assert_eq!(free_bytes(&dir.path().join("no-such-folder")), None);
    }
}
