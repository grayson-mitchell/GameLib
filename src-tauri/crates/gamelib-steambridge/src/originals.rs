//! The original-file rules of the Steam bridge (95-08), ported from `shimOriginals.ts`: the shim marker
//! test, the `.gamelib-orig` backup kept before a shim overwrites a game's own dll, the size-plus-sha1
//! fingerprints of those originals, the byte-identity test, and the restorable probe and restore.
//!
//! Every path is checked with [`is_contained_within`] against the bottle before anything is read or
//! written. Only a game's `steam_api(64).dll` and its `<dll>.gamelib-orig` are ever written; a backup that
//! carries shim bytes is never restored from or fingerprinted (the DRM boundary: a tampered backup would
//! put our own shim back as the "original"), and a backup that is a symlink or not a regular file is no
//! backup. Nothing here spawns or removes a tree.
//!
//! Nothing here follows a link out of the bottle (95-16, CR-02), and says how: a target that is itself a
//! symlink is refused by [`backup_original_before_overwrite`] and [`restore_original_if_backed_up`]
//! themselves; the target's parent directory is resolved through links with
//! `gamelib_scan::contain::contained_real` ([`parent_is_within_bottle`]) and must sit strictly inside the
//! bottle's real path before any write; and every write goes through [`write_file_atomically`], whose
//! temp file is created exclusively and so never opens through a link.
//!
//! Nothing here truncates a file in place (95-16, CR-01): a write is a same-directory temp, filled, synced
//! and renamed over the target, so an interrupted write leaves the old file, not a prefix of the new one.
//! An existing regular, non-shim `.gamelib-orig` is the only copy of a game's original and is kept when the
//! target in hand is not a complete PE ([`is_plausible_pe_file`]); size is not a test (WR-06).
//!
//! The TypeScript read whole files to hash or compare them; here a file is streamed in chunks, so a file
//! of any size is never held whole.
//!
//! Secret hygiene (T-28-04): the diagnostics go through the `log` facade and name a reason only, never a
//! path or an app id.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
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

/// The suffix of the same-directory temp file [`write_file_atomically`] fills before it renames it into place.
const ATOMIC_TEMP_SUFFIX: &str = ".gamelib-tmp";

/// How much of a PE [`is_plausible_pe_file`] reads: the DOS header, the NT headers and the section table.
const PE_PREFIX_BYTES: usize = 64 * 1024;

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
    /// The target itself is a symbolic link (95-16, CR-02): the write would land on whatever it points at.
    TargetIsSymlink,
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

/// True when `path` itself is a symbolic link (a dangling one included).
fn is_symlink_leaf(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// CR-02: true iff the directory holding `path`, resolved through every link, sits strictly inside the
/// bottle's own resolved path. A lexical check cannot see a directory link inside the bottle that points
/// outside it, and a write follows it there.
///
/// This calls `gamelib_scan::contain::contained_real` in process and not through the `PeScans` port's
/// `contained_real` (the 95-16 plan text suggests the port). Deviation, and why: every `PeScans` call is a
/// scan call that `golden_place.rs`'s `Recorded` port holds to the TypeScript recording, the recorder's
/// TypeScript is deleted, and so an extra port call would fail every place replay. `InProcessScans`
/// answers its `contained_real` with this same function, so the meaning is identical.
pub fn parent_is_within_bottle(bottle_dir: &Path, path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    gamelib_scan::contain::contained_real(parent, bottle_dir)
        .real
        .is_some()
}

/// CR-01: the one temp-then-rename core. `dst` is, at every instant, either its old content or the complete
/// new one. A same-directory temp (`<dst>.gamelib-tmp`) is created exclusively (`O_EXCL` never follows a
/// link, and a stale entry at that path, a link included, is removed first: `remove_file` removes the link
/// and never its referent), filled by `fill`, synced and renamed over `dst`. On any error the temp is removed
/// and `dst` is untouched.
///
/// The caller holds the per-bottle placement lock, so two writers never share a temp path.
///
/// `mode` (Unix only, a no-op elsewhere) is the permission bits the temp is created with and then set to on the open
/// descriptor, so the umask cannot widen them and the renamed file is, at every instant, never wider than `mode`
/// (96.2-02: the launch cfg carries the launch secret).
fn write_atomically_with(
    dst: &Path,
    mode: Option<u32>,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let mut temp_name = dst.as_os_str().to_os_string();
    temp_name.push(ATOMIC_TEMP_SUFFIX);
    let temp = PathBuf::from(temp_name);
    if fs::symlink_metadata(&temp).is_ok() {
        fs::remove_file(&temp)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if let Some(bits) = mode {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, bits);
    }
    let mut out = options.open(&temp)?;
    #[cfg(unix)]
    let pinned = match mode {
        Some(bits) => out.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(bits)),
        None => Ok(()),
    };
    #[cfg(not(unix))]
    let pinned: io::Result<()> = {
        let _ = mode;
        Ok(())
    };
    let filled = pinned
        .and_then(|()| fill(&mut out))
        .and_then(|()| out.sync_all());
    drop(out);
    let renamed = filled.and_then(|()| fs::rename(&temp, dst));
    if renamed.is_err() {
        let _ = fs::remove_file(&temp);
    }
    renamed
}

/// CR-01: copies `src` over `dst` atomically (see [`write_atomically_with`]). `fs::copy` is not used: it
/// follows a link at its destination and truncates in place. A source that cannot be opened fails before any
/// temp exists.
pub fn write_file_atomically(src: &Path, dst: &Path) -> io::Result<()> {
    let mut from = File::open(src)?;
    write_atomically_with(dst, None, |out| {
        io::copy(&mut from, out)?;
        // The copy kept the source's mode; a failure to set it is not a failure to copy.
        if let Ok(meta) = from.metadata() {
            let _ = out.set_permissions(meta.permissions());
        }
        Ok(())
    })
}

/// CR-01: writes `bytes` to `dst` atomically (see [`write_atomically_with`]): the per-bottle ledger and any
/// other small file that must never be torn or redirected through a link at its temp name.
pub fn write_bytes_atomically(dst: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomically_with(dst, None, |out| out.write_all(bytes))
}

/// [`write_bytes_atomically`] for a file that holds a secret (96.2-02, the launch cfg): the temp is created with
/// `mode` (0600) and set to it on the open descriptor before a byte is written, so no instant exists at which the
/// bytes sit in a wider file. A no-op for the mode on a non-Unix target.
pub fn write_bytes_atomically_private(dst: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    write_atomically_with(dst, Some(mode), |out| out.write_all(bytes))
}

/// `Some(true)` iff `prefix` (the first bytes of a file of `len` bytes) holds a PE whose headers and section
/// table fit and whose every section's raw data lies inside the file.
fn pe_prefix_is_complete(prefix: &[u8], len: u64) -> Option<bool> {
    let u16_at = |at: usize| -> Option<usize> {
        let bytes: [u8; 2] = prefix.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(usize::from(u16::from_le_bytes(bytes)))
    };
    let u32_at = |at: usize| -> Option<u32> {
        let bytes: [u8; 4] = prefix.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    if prefix.get(..2)? != b"MZ" {
        return Some(false);
    }
    let nt = usize::try_from(u32_at(0x3C)?).ok()?;
    if prefix.get(nt..nt.checked_add(4)?)? != b"PE\0\0" {
        return Some(false);
    }
    let sections = u16_at(nt.checked_add(6)?)?;
    let optional_size = u16_at(nt.checked_add(20)?)?;
    let table = nt.checked_add(24)?.checked_add(optional_size)?;
    prefix.get(table..table.checked_add(sections.checked_mul(40)?)?)?;
    for index in 0..sections {
        let at = table + index * 40;
        let raw_size = u64::from(u32_at(at + 16)?);
        let raw_pointer = u64::from(u32_at(at + 20)?);
        if raw_pointer + raw_size > len {
            return Some(false);
        }
    }
    Some(true)
}

/// CR-01: true iff `path` is a complete PE as far as its own headers say: `MZ`, an `e_lfanew` that leaves room
/// for the COFF header, `PE\0\0` there, a section table inside the first 64 KiB, and every section's raw data
/// (`PointerToRawData + SizeOfRawData`) inside the file. The last check is what catches a truncated copy.
/// Unreadable is not plausible.
pub fn is_plausible_pe_file(path: &Path) -> bool {
    let read = || -> io::Result<Option<bool>> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut prefix = vec![0u8; PE_PREFIX_BYTES];
        let filled = read_full(&mut file, &mut prefix)?;
        prefix.truncate(filled);
        Ok(pe_prefix_is_complete(&prefix, len))
    };
    read().ok().flatten().unwrap_or(false)
}

/// `backupOriginalBeforeOverwrite` (quick 261024-j4l, T-j4l-03), hardened by 95-16 (CR-01, CR-02): keeps the
/// game-original dll as `<target>.gamelib-orig` before it is overwritten. In order:
///
/// - both the target and the backup must sit inside the bottle lexically (T-95-22);
/// - a target that is itself a symlink is refused (a directory target still reads as `Unreadable`);
/// - a target that is already a GameLib shim has nothing to keep (`Ok`, nothing written);
/// - a backup path that is a symlink or not a regular file is refused;
/// - an existing regular, non-shim backup is the only copy of the original and is NOT replaced when the
///   target is byte-identical to it (`Ok`, nothing written), or is not a complete PE (a truncated copy reads
///   as a game original): the backup is kept and the caller goes on to overwrite the bad target with the
///   shim. A backup carrying shim bytes, or one that cannot be read, is replaced;
/// - the target's parent, resolved through links, must sit inside the bottle ([`parent_is_within_bottle`]);
/// - the shim check runs again just before the write, then [`write_file_atomically`] writes the backup.
///
/// WR-06: size is deliberately not a test. A genuine Steam update can ship a smaller `steam_api` (a downgrade,
/// a trimmed build, another SDK), and keeping the older, larger backup would make it the restore source and
/// lose the new dll. The "smaller than the backup" clause caught a truncated shim prefix from an interrupted
/// placement; since 95-16 the target is only replaced by `rename` of a completed temp, so that state no longer
/// arises, and [`is_plausible_pe_file`] still catches a truncated PE through its section extents. Never panics.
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
    if is_symlink_leaf(target) {
        log::warn!("steambridge: refused to back up an original: the target is a symbolic link");
        return Err(BackupRefusal::TargetIsSymlink);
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
        if matches!(is_gamelib_shim_file(&backup), Ok(false)) {
            if is_byte_identical(target, &backup) {
                return Ok(());
            }
            if !is_plausible_pe_file(target) {
                log::warn!(
                    "steambridge: kept the existing .gamelib-orig: the target is not a complete PE"
                );
                return Ok(());
            }
        }
    }
    if !parent_is_within_bottle(bottle_dir, target) {
        log::warn!(
            "steambridge: refused to back up an original: the folder resolves outside the bridge bottle"
        );
        return Err(BackupRefusal::OutsideBottle);
    }
    // The shim check ran before the backup was examined; a placement that ended in between must not have its
    // shim copied over the original.
    match is_gamelib_shim_file(target) {
        Err(e) => return Err(BackupRefusal::Unreadable(e.kind())),
        Ok(true) => return Ok(()),
        Ok(false) => {}
    }
    if let Err(e) = write_file_atomically(target, &backup) {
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
/// file and must not carry shim bytes. A target that is a symlink, or whose parent resolves outside the
/// bottle, is refused here (95-16, CR-02), before the probe, so the function is safe without a caller's
/// check. The write is atomic ([`write_file_atomically`]). The backup is kept. Never panics.
pub fn restore_original_if_backed_up(bottle_dir: &Path, target: &Path) -> RestoreOutcome {
    if is_symlink_leaf(target) || !parent_is_within_bottle(bottle_dir, target) {
        log::warn!(
            "steambridge: not restoring an original: the target is a link or outside the bottle"
        );
        return RestoreOutcome::Refused;
    }
    match probe_original_backup(bottle_dir, target) {
        OriginalProbe::NoBackup => RestoreOutcome::NoBackup,
        OriginalProbe::Refused => {
            log::warn!("steambridge: not restoring an original: the backup is refused");
            RestoreOutcome::Refused
        }
        OriginalProbe::Restorable => {
            match write_file_atomically(&backup_path_for(target), target) {
                Ok(()) => {
                    log::info!("steambridge: restored the game original from .gamelib-orig");
                    RestoreOutcome::Restored
                }
                Err(_) => {
                    log::warn!("steambridge: could not restore an original from its backup");
                    RestoreOutcome::Refused
                }
            }
        }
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

    #[cfg(unix)]
    /// A canonical temp root holding `bottle/game`, for the write tests.
    fn bottle_fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = fs::canonicalize(dir.path()).expect("canonical");
        let bottle = root.join("bottle");
        let game = bottle.join("game");
        fs::create_dir_all(&game).expect("mkdir");
        (dir, bottle, game)
    }

    #[test]
    fn write_file_atomically_leaves_the_target_untouched_on_a_failed_copy() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dst = dir.path().join("steam_api.dll");
        fs::write(&dst, b"the original").expect("write");
        let error = write_file_atomically(&dir.path().join("missing.dll"), &dst)
            .expect_err("a missing source fails");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(fs::read(&dst).expect("read"), b"the original");
        assert!(!dir.path().join("steam_api.dll.gamelib-tmp").exists());
        // A source that is a directory fails after the temp exists: the temp is removed too.
        let dir_source = dir.path().join("a-directory");
        fs::create_dir(&dir_source).expect("mkdir");
        assert!(write_file_atomically(&dir_source, &dst).is_err());
        assert_eq!(fs::read(&dst).expect("read"), b"the original");
        assert!(!dir.path().join("steam_api.dll.gamelib-tmp").exists());
    }

    #[test]
    fn write_file_atomically_replaces_the_target_with_the_source_bytes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (src, dst) = (dir.path().join("src.dll"), dir.path().join("dst.dll"));
        fs::write(&src, b"new bytes").expect("write");
        fs::write(&dst, b"old bytes that are longer").expect("write");
        write_file_atomically(&src, &dst).expect("write");
        assert_eq!(fs::read(&dst).expect("read"), b"new bytes");
        assert!(!dir.path().join("dst.dll.gamelib-tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_file_atomically_never_writes_through_a_stale_temp_symlink() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outside = dir.path().join("outside.txt");
        fs::write(&outside, b"someone else's file").expect("write");
        let (src, dst) = (dir.path().join("src.dll"), dir.path().join("dst.dll"));
        fs::write(&src, b"shim bytes").expect("write");
        std::os::unix::fs::symlink(&outside, dir.path().join("dst.dll.gamelib-tmp"))
            .expect("symlink");
        write_file_atomically(&src, &dst).expect("write");
        assert_eq!(fs::read(&outside).expect("read"), b"someone else's file");
        assert_eq!(fs::read(&dst).expect("read"), b"shim bytes");
        assert!(!dir.path().join("dst.dll.gamelib-tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_target_is_refused_by_backup_and_restore_themselves() {
        let (dir, bottle, game) = bottle_fixture();
        let outside = fs::canonicalize(dir.path())
            .expect("canonical")
            .join("outside.dll");
        fs::write(&outside, b"someone else's file").expect("write");
        let target = game.join("steam_api.dll");
        std::os::unix::fs::symlink(&outside, &target).expect("symlink");
        assert_eq!(
            backup_original_before_overwrite(&bottle, &target),
            Err(BackupRefusal::TargetIsSymlink)
        );
        assert!(!backup_path_for(&target).exists());
        fs::write(backup_path_for(&target), b"MZ the game original").expect("write");
        assert_eq!(
            restore_original_if_backed_up(&bottle, &target),
            RestoreOutcome::Refused
        );
        assert_eq!(fs::read(&outside).expect("read"), b"someone else's file");
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_link_out_of_the_bottle_is_refused_by_backup_and_restore() {
        let (dir, bottle, game) = bottle_fixture();
        let outside_dir = fs::canonicalize(dir.path())
            .expect("canonical")
            .join("outside");
        fs::create_dir_all(&outside_dir).expect("mkdir");
        fs::write(outside_dir.join("steam_api.dll"), b"MZ a game original").expect("write");
        fs::write(
            outside_dir.join("steam_api.dll.gamelib-orig"),
            b"MZ a game original, the backup",
        )
        .expect("write");
        std::os::unix::fs::symlink(&outside_dir, game.join("bin")).expect("symlink");
        let target = game.join("bin").join("steam_api.dll");
        assert!(!parent_is_within_bottle(&bottle, &target));
        assert!(parent_is_within_bottle(
            &bottle,
            &game.join("steam_api.dll")
        ));
        // With no backup in the way the parent check is what refuses.
        fs::remove_file(outside_dir.join("steam_api.dll.gamelib-orig")).expect("rm");
        assert_eq!(
            backup_original_before_overwrite(&bottle, &target),
            Err(BackupRefusal::OutsideBottle)
        );
        assert!(!outside_dir.join("steam_api.dll.gamelib-orig").exists());
        fs::write(
            outside_dir.join("steam_api.dll.gamelib-orig"),
            b"MZ original",
        )
        .expect("write");
        assert_eq!(
            restore_original_if_backed_up(&bottle, &target),
            RestoreOutcome::Refused
        );
        assert_eq!(
            fs::read(outside_dir.join("steam_api.dll")).expect("read"),
            b"MZ a game original"
        );
    }

    #[test]
    fn is_plausible_pe_file_rejects_a_truncated_pe() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pe = synthetic_pe();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).expect("write");
            path
        };
        assert!(is_plausible_pe_file(&write("whole.dll", &pe)));
        // Cut mid-section, and cut inside the section table.
        assert!(!is_plausible_pe_file(&write(
            "cut-section.dll",
            &pe[..0x300]
        )));
        assert!(!is_plausible_pe_file(&write("cut-table.dll", &pe[..0x190])));
        assert!(!is_plausible_pe_file(&write(
            "text.dll",
            b"MZ game original"
        )));
        assert!(!is_plausible_pe_file(&write("prefix.dll", b"MZ ")));
        assert!(!is_plausible_pe_file(&write("empty.dll", b"")));
        assert!(!is_plausible_pe_file(&dir.path().join("missing.dll")));
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_backup_is_kept_unless_the_target_is_a_complete_pe() {
        let (_dir, bottle, game) = bottle_fixture();
        let target = game.join("steam_api.dll");
        let backup = backup_path_for(&target);
        let pe = synthetic_pe();
        fs::write(&backup, &pe).expect("write");
        // A truncated prefix never replaces it.
        fs::write(&target, &pe[..0x300]).expect("write");
        assert_eq!(backup_original_before_overwrite(&bottle, &target), Ok(()));
        assert!(fs::read(&backup).expect("read") == pe);
        // A different complete PE of the same size is a new original: it replaces the backup.
        let mut other = pe.clone();
        other[0x500] = 0x11;
        fs::write(&target, &other).expect("write");
        assert_eq!(backup_original_before_overwrite(&bottle, &target), Ok(()));
        assert!(fs::read(&backup).expect("read") == other);
        // WR-06: a genuine Steam update that ships a SMALLER, complete PE is a new original too. It replaces
        // the backup; the older, larger one must not become the restore source.
        let mut smaller = pe[..0x400].to_vec();
        smaller[0x188..0x18C].copy_from_slice(&0x200u32.to_le_bytes());
        fs::write(&target, &smaller).expect("write");
        assert!(is_plausible_pe_file(&target));
        assert!(smaller.len() < fs::read(&backup).expect("read").len());
        assert_eq!(backup_original_before_overwrite(&bottle, &target), Ok(()));
        assert!(fs::read(&backup).expect("read") == smaller);
        // A backup carrying shim bytes is replaced, never kept.
        fs::write(&backup, b"MZ GameLibSteamBridgeShim/2 x86").expect("write");
        fs::write(&target, &pe[..0x300]).expect("write");
        assert_eq!(backup_original_before_overwrite(&bottle, &target), Ok(()));
        assert!(fs::read(&backup).expect("read") == pe[..0x300]);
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
