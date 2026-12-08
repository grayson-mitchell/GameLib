//! The original-file rules of the Steam bridge (95-08), ported from `shimOriginals.ts`: the shim marker
//! test, the `.gamelib-orig` backup kept before a shim overwrites a game's own dll, the size-plus-sha1
//! fingerprints of those originals, the byte-identity test, and the restorable probe and restore.
//!
//! Every path is checked with [`is_contained_within`] against the bottle before anything is read or
//! written. Only a game's `steam_api(64).dll` and its `<dll>.gamelib-orig` are ever written; a backup that
//! carries shim bytes is never restored from or fingerprinted (the DRM boundary: a tampered backup would
//! put our own shim back as the "original"), and a backup that is a symlink or not a regular file is no
//! backup. Nothing here spawns, removes a tree or follows a link out of the bottle.
//!
//! The TypeScript read whole files to hash or compare them; here a file is streamed in chunks, so a file
//! of any size is never held whole.
//!
//! Secret hygiene (T-28-04): the diagnostics go through the `log` facade and name a reason only, never a
//! path or an app id.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use gamelib_scan::interface_versions::{read_interface_version_strings, DEFAULT_MAX_BYTES};
use sha1::{Digest, Sha1};

use crate::verdict::Fingerprint;
use crate::walk::{is_contained_within, lexical_resolve};

/// The 32-bit shim's file name inside a game folder.
pub const BRIDGE_SHIM_FILENAME: &str = "steam_api.dll";
/// The 64-bit shim's file name inside a game folder.
pub const BRIDGE_SHIM64_FILENAME: &str = "steam_api64.dll";

/// quick 261024-j4l: the game-original dll is copied here before the shim overwrites it, so the guard can
/// restore it. Both walks exclude the backup by construction (exact-name dll match; `.exe`/`.dll`-only
/// importer walk).
pub const ORIGINAL_BACKUP_SUFFIX: &str = ".gamelib-orig";

/// The native generator's marker string (`meta/gen_vtables.ts`, `g_gamelib_shim_marker`). Matched as a
/// substring so a version suffix like `/2` never breaks the match on a future bump.
const GAMELIB_SHIM_MARKER: &[u8] = b"GameLibSteamBridgeShim";
/// The ASCII loopback address the shim's helper-socket connect call embeds literally. A game's own
/// depot-shipped dll has no reason to contain it.
const GAMELIB_SHIM_LOOPBACK_MARKER: &[u8] = b"127.0.0.1";

/// How many bytes one read of a streamed file takes.
const STREAM_CHUNK: usize = 64 * 1024;

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// `isGameLibShimBytes` (Phase 51 Plan 07): true iff `buf` is a GameLib-produced bridge shim (the current
/// or an older release) rather than a game's own `steam_api(64).dll`: either marker alone is enough. The
/// markers are ASCII; a UTF-16 spelling is not a match.
pub fn is_gamelib_shim_bytes(buf: &[u8]) -> bool {
    contains(buf, GAMELIB_SHIM_MARKER) || contains(buf, GAMELIB_SHIM_LOOPBACK_MARKER)
}

/// [`is_gamelib_shim_bytes`] over a file, read in chunks with the overlap a marker split across two
/// chunks needs, so a file of any size is never held whole. An `Err` is a file that cannot be read.
pub fn is_gamelib_shim_file(path: &Path) -> io::Result<bool> {
    let overlap = GAMELIB_SHIM_MARKER
        .len()
        .max(GAMELIB_SHIM_LOOPBACK_MARKER.len())
        - 1;
    let mut file = File::open(path)?;
    let mut window: Vec<u8> = Vec::with_capacity(STREAM_CHUNK + overlap);
    let mut chunk = vec![0u8; STREAM_CHUNK];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            return Ok(false);
        }
        window.extend_from_slice(&chunk[..n]);
        if is_gamelib_shim_bytes(&window) {
            return Ok(true);
        }
        let keep_from = window.len().saturating_sub(overlap);
        window.drain(..keep_from);
    }
}

/// A path with `<dll>.gamelib-orig` as its name: `target + ORIGINAL_BACKUP_SUFFIX`.
pub fn backup_path_for(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_os_string();
    name.push(ORIGINAL_BACKUP_SUFFIX);
    PathBuf::from(name)
}

/// Why [`backup_original_before_overwrite`] refused: the shim is then not placed over this original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupRefusal {
    /// The target or its backup path is not inside the bridge bottle.
    OutsideBottle,
    /// Something is already at the backup path and it is a symlink or not a regular file.
    BackupNotRegular,
    /// The target could not be read (it is gone, or not ours to read).
    Unreadable(io::ErrorKind),
    /// The copy itself failed.
    CopyFailed(io::ErrorKind),
}

/// What [`probe_original_backup`] decided about a target's backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalProbe {
    /// A regular, non-shim backup inside the bottle: the original can be put back.
    Restorable,
    /// No backup, or one that is a symlink or not a regular file.
    NoBackup,
    /// Outside the bottle, an unreadable backup, or a backup carrying shim bytes.
    Refused,
}

/// What [`restore_original_if_backed_up`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreOutcome {
    Restored,
    NoBackup,
    Refused,
}

/// `backupOriginalBeforeOverwrite` (quick 261024-j4l, T-j4l-03): keeps the game-original dll as
/// `<target>.gamelib-orig` before it is overwritten. A target that is already a GameLib shim has nothing
/// to keep (`Ok`, no backup written). A symlink or non-regular backup path is refused; both the target and
/// the backup must sit inside the bottle (T-95-22). An existing regular backup is overwritten, whatever it
/// holds (the original in hand is the one to keep). Never panics.
pub fn backup_original_before_overwrite(
    bottle_dir: &Path,
    target: &Path,
) -> Result<(), BackupRefusal> {
    let backup = backup_path_for(target);
    if !is_contained_within(bottle_dir, &lexical_resolve(&backup))
        || !is_contained_within(bottle_dir, &lexical_resolve(target))
    {
        log::warn!("steambridge: refused to back up an original: outside the bridge bottle");
        return Err(BackupRefusal::OutsideBottle);
    }
    match is_gamelib_shim_file(target) {
        Err(e) => {
            log::warn!("steambridge: refused to back up an original: the target is unreadable");
            return Err(BackupRefusal::Unreadable(e.kind()));
        }
        Ok(true) => return Ok(()),
        Ok(false) => {}
    }
    if let Ok(meta) = fs::symlink_metadata(&backup) {
        if meta.file_type().is_symlink() || !meta.is_file() {
            log::warn!(
                "steambridge: refused to back up an original: the backup path is not a regular file"
            );
            return Err(BackupRefusal::BackupNotRegular);
        }
    }
    if let Err(e) = fs::copy(target, &backup) {
        log::warn!("steambridge: refused to back up an original: the copy failed");
        return Err(BackupRefusal::CopyFailed(e.kind()));
    }
    log::info!("steambridge: kept the game original as .gamelib-orig before placing the shim");
    Ok(())
}

/// `probeOriginalBackup` (Phase 52 Plan 15): the read-only twin of [`restore_original_if_backed_up`]. It
/// runs the same containment, `lstat` and not-shim-bytes checks but never copies and never logs, so the
/// withhold guard can decide before touching the disk whether every shim in scope can really be put back
/// (T-52-55).
pub fn probe_original_backup(bottle_dir: &Path, target: &Path) -> OriginalProbe {
    let backup = backup_path_for(target);
    if !is_contained_within(bottle_dir, &lexical_resolve(target))
        || !is_contained_within(bottle_dir, &lexical_resolve(&backup))
    {
        return OriginalProbe::Refused;
    }
    match fs::symlink_metadata(&backup) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
        _ => return OriginalProbe::NoBackup,
    }
    match is_gamelib_shim_file(&backup) {
        Ok(false) => OriginalProbe::Restorable,
        _ => OriginalProbe::Refused,
    }
}

/// `restoreOriginalIfBackedUp` (quick 261024-j4l, T-j4l-04): puts a game-original dll back from its
/// `.gamelib-orig` backup. Both paths must sit inside the bottle, the backup must be a regular non-symlink
/// file and must not carry shim bytes. The backup is kept. Never panics.
pub fn restore_original_if_backed_up(bottle_dir: &Path, target: &Path) -> RestoreOutcome {
    match probe_original_backup(bottle_dir, target) {
        OriginalProbe::NoBackup => RestoreOutcome::NoBackup,
        OriginalProbe::Refused => {
            log::warn!("steambridge: not restoring an original: the backup is refused");
            RestoreOutcome::Refused
        }
        OriginalProbe::Restorable => match fs::copy(backup_path_for(target), target) {
            Ok(_) => {
                log::info!("steambridge: restored the game original from .gamelib-orig");
                RestoreOutcome::Restored
            }
            Err(_) => {
                log::warn!("steambridge: could not restore an original from its backup");
                RestoreOutcome::Refused
            }
        },
    }
}

/// `fingerprintFile` (quick 261026-lif): size and lowercase hex sha1 of a file, streamed. `None` when it
/// cannot be read.
fn fingerprint_file(path: &Path) -> Option<Fingerprint> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; STREAM_CHUNK];
    let mut size: u64 = 0;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Some(Fingerprint {
        size: size as f64,
        sha1: hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    })
}

/// `fingerprintKey`: the shim target's path relative to the bottle, `/`-separated (`..` segments for a
/// target outside it, as `path.relative` spells it).
fn fingerprint_key(bottle_dir: &Path, target: &Path) -> String {
    let root = lexical_resolve(bottle_dir);
    let target = lexical_resolve(target);
    let root_parts: Vec<Component<'_>> = root.components().collect();
    let target_parts: Vec<Component<'_>> = target.components().collect();
    let common = root_parts
        .iter()
        .zip(&target_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<String> = vec!["..".to_string(); root_parts.len() - common];
    parts.extend(
        target_parts[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// `originalFingerprintFor` (quick 261026-lif): the fingerprint of the game original behind `target`: the
/// target itself when it is a non-shim original, or its restorable `.gamelib-orig` when it is a GameLib
/// shim. `None` when no original is readable.
fn original_fingerprint_for(bottle_dir: &Path, target: &Path) -> Option<Fingerprint> {
    if !is_contained_within(bottle_dir, &lexical_resolve(target)) {
        return None;
    }
    match is_gamelib_shim_file(target) {
        Err(_) => return None,
        Ok(false) => return fingerprint_file(target),
        Ok(true) => {}
    }
    (probe_original_backup(bottle_dir, target) == OriginalProbe::Restorable)
        .then(|| fingerprint_file(&backup_path_for(target)))
        .flatten()
}

/// `collectOriginalFingerprints`: fingerprints for every target whose original is readable, keyed by the
/// target's bottle-relative path; `None` when there are none.
pub fn collect_original_fingerprints(
    bottle_dir: &Path,
    targets: &[PathBuf],
) -> Option<BTreeMap<String, Fingerprint>> {
    let mut out = BTreeMap::new();
    for target in targets {
        if let Some(fingerprint) = original_fingerprint_for(bottle_dir, target) {
            out.insert(fingerprint_key(bottle_dir, target), fingerprint);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `backupFingerprintChanged` (quick 261026-lif): true when any shim in scope has a restorable
/// `.gamelib-orig` whose fingerprint is absent from, or differs from, the persisted verdict's: the
/// persisted verdict is then stale and the title is rescanned.
pub fn backup_fingerprint_changed(
    bottle_dir: &Path,
    shim_paths: &[PathBuf],
    persisted: Option<&BTreeMap<String, Fingerprint>>,
) -> bool {
    for target in shim_paths {
        if probe_original_backup(bottle_dir, &lexical_resolve(target)) != OriginalProbe::Restorable
        {
            continue;
        }
        let now = fingerprint_file(&backup_path_for(target));
        let was = persisted.and_then(|p| p.get(&fingerprint_key(bottle_dir, target)));
        let same =
            matches!((&now, was), (Some(n), Some(w)) if n.size == w.size && n.sha1 == w.sha1);
        if !same {
            log::info!(
                "steambridge: {} -- discarding the persisted verdict and rescanning",
                if was.is_none() {
                    "new .gamelib-orig"
                } else {
                    "fingerprint changed"
                }
            );
            return true;
        }
    }
    false
}

/// Reads into `buf` until it is full or the file ends; the count read.
fn read_full(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

/// `isByteIdentical` (D-UAT-24-04): true iff the file at `a` is byte-identical to the file at `b`: sizes
/// compared first, then the contents streamed side by side. Any read failure (an fs race, a vanished file)
/// is "not identical", the safe default: the coverage-checked overwrite runs again.
pub fn is_byte_identical(a: &Path, b: &Path) -> bool {
    let compared = || -> io::Result<bool> {
        if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
            return Ok(false);
        }
        let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
        let mut buf_a = vec![0u8; STREAM_CHUNK];
        let mut buf_b = vec![0u8; STREAM_CHUNK];
        loop {
            let n = read_full(&mut fa, &mut buf_a)?;
            let m = read_full(&mut fb, &mut buf_b)?;
            if n != m || buf_a[..n] != buf_b[..m] {
                return Ok(false);
            }
            if n == 0 {
                return Ok(true);
            }
        }
    };
    compared().unwrap_or(false)
}

/// `readVersionsOrEmpty`: the interface-version strings of `path` through `gamelib-scan`'s reader, or no
/// versions (with a logged reason, never a failure) on any read failure: a missing or unreadable file
/// degrades to "no versions found" rather than aborting placement, since an absent version pool only means
/// every required family resolves as `<family>@unknown-version` further down.
pub fn read_versions_or_empty(path: &Path) -> Vec<String> {
    match read_interface_version_strings(path, DEFAULT_MAX_BYTES) {
        Ok(versions) => versions,
        Err(_) => {
            log::warn!("steambridge: could not read interface-version strings from the original");
            Vec::new()
        }
    }
}

/// A hand-built, complete PE of 1,536 bytes for the tests: one section whose raw data ends at the file's end,
/// so a copy cut anywhere short of it is a truncated PE. No dependency, no marker bytes.
#[cfg(test)]
pub(crate) fn synthetic_pe() -> Vec<u8> {
    let mut pe = vec![0xABu8; 0x600];
    pe[..0x80].fill(0);
    pe[0..2].copy_from_slice(b"MZ");
    pe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    pe[0x80..0x84].copy_from_slice(b"PE\0\0");
    // COFF header: machine x86, one section, a 0xE0-byte optional header.
    pe[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    pe[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    pe[0x94..0x96].copy_from_slice(&0xE0u16.to_le_bytes());
    pe[0x98..0x178].fill(0);
    // The section table starts at 0x80 + 24 + 0xE0 = 0x178: SizeOfRawData at +16, PointerToRawData at +20.
    pe[0x178..0x1A0].fill(0);
    pe[0x178..0x17D].copy_from_slice(b".text");
    pe[0x188..0x18C].copy_from_slice(&0x400u32.to_le_bytes());
    pe[0x18C..0x190].copy_from_slice(&0x200u32.to_le_bytes());
    pe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_marker_alone_marks_a_shim() {
        assert!(is_gamelib_shim_bytes(b"MZ GameLibSteamBridgeShim/2"));
        assert!(is_gamelib_shim_bytes(b"MZ connect 127.0.0.1 port"));
        assert!(!is_gamelib_shim_bytes(b"MZ 127.0.0.2 and 127,0,0,1"));
        assert!(!is_gamelib_shim_bytes(b"MZ gamelibsteambridgeshim"));
        assert!(!is_gamelib_shim_bytes(b""));
    }

    #[test]
    fn a_marker_split_across_two_chunks_is_still_found() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("big.dll");
        let mut bytes = vec![b'x'; STREAM_CHUNK - 5];
        bytes.extend_from_slice(b"GameLibSteamBridgeShim");
        bytes.extend(std::iter::repeat_n(b'y', 100_000));
        fs::write(&path, &bytes).expect("write");
        assert!(is_gamelib_shim_file(&path).expect("read"));
        fs::write(&path, vec![b'x'; 200_000]).expect("write");
        assert!(!is_gamelib_shim_file(&path).expect("read"));
        assert!(is_gamelib_shim_file(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn byte_identity_streams_past_one_chunk() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.bin");
        let b = dir.path().join("b.bin");
        let mut bytes = vec![7u8; STREAM_CHUNK * 2 + 10];
        fs::write(&a, &bytes).expect("write");
        fs::write(&b, &bytes).expect("write");
        assert!(is_byte_identical(&a, &b));
        let last = bytes.len() - 1;
        bytes[last] = 8;
        fs::write(&b, &bytes).expect("write");
        assert!(!is_byte_identical(&a, &b));
    }

    #[test]
    fn the_fingerprint_key_is_bottle_relative_with_slashes() {
        let bottle = Path::new("/b/bottle");
        assert_eq!(
            fingerprint_key(bottle, Path::new("/b/bottle/drive_c/x/steam_api.dll")),
            "drive_c/x/steam_api.dll"
        );
        assert_eq!(
            fingerprint_key(bottle, Path::new("/b/other/steam_api.dll")),
            "../other/steam_api.dll"
        );
    }
}
