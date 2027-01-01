//! Copy half of acfState.ts (enumerate, find-other-manifests, scan-downloading, remove). Ported by
//! plan 05 (D-12).
//!
//! `remove_copy` deletes directories, so it is the security-critical piece of Phase 80: the install
//! root passes [`guard_install_root`] (and only that guard, which exists only in Rust) before any
//! `remove_dir_all`. Bottle lifecycle stays TS: a bridge removal only reports which per-game
//! bottle the caller should hand to `removePerGameBridgeBottle`; this module never removes a
//! bottle. Logging: appId, source and outcome only (T-80-14). The one exception is the warning for
//! a folder that could not be removed, which also gives a count, at most 20 of the leftover names
//! and, on Windows, at most 5 names of what another program keeps from being deleted, all relative
//! to that folder and escaped, never an absolute path.
//!
//! Known deltas from the TS, all in the refusing direction: a symlinked install root or common dir
//! is refused (TS removed the link only), and an `installdir` that is absolute, drive-prefixed or
//! has a `.`/`..` segment is refused. The library root is the steamapps dir the manifest was read
//! from, never one recovered from the installdir-derived install path (80-REVIEW A/CR-01). A
//! delete error is a `Refused` with `delete_failed` where the TS threw, and its caller treats the
//! two alike. The conflict scan also counts two spellings of one folder (case and Unicode form on
//! macOS and Windows, and any two names the disk resolves to one directory) and a sibling folder
//! it could not look up, and a sibling that names the folder but carries no appid, where the TS
//! compared names exactly and dropped that sibling; it still over-reports rather than
//! under-reports.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use gamelib_safety::safe_path::fold_key;
use gamelib_steamfiles::library::scan_acfs;
use serde::{Deserialize, Serialize};

use crate::acf_state::{
    read_acf_state, read_acf_state_located, steam_libraries, AcfSource, AcfState, PollRoots,
};

/// Sentinel conflict: "could not read, assume a co-installed app" (T-75-55, WR-02).
pub const UNKNOWN_CONFLICT: &str = "<unknown>";

/// Per-game bridge bottle name prefix (`bridgeBottleNameFor`).
const BRIDGE_BOTTLE_PREFIX: &str = "GameLibSteamBridge-";

const ALL_ACF_SOURCES: [AcfSource; 3] = [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge];

/// How long [`remove_copy`] waits before its one retry of a failed folder removal.
const REMOVE_RETRY_WAIT: Duration = Duration::from_secs(1);
/// At most this many leftover names go into the warning.
const MAX_LEFTOVER_NAMES: usize = 20;
/// At most this many names of what cannot be deleted go into the warning.
const MAX_BLOCKED_NAMES: usize = 5;
/// The walk for the leftovers stops after this many entries.
const MAX_LEFTOVER_ENTRIES: usize = 100_000;

fn is_numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

fn source_name(source: AcfSource) -> &'static str {
    match source {
        AcfSource::Native => "native",
        AcfSource::Bottle => "bottle",
        AcfSource::Bridge => "bridge",
    }
}

/// One installed copy (acfState.ts `SteamInstallCopy`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamInstallCopy {
    pub source: AcfSource,
    pub install_path: String,
    pub size_on_disk: String,
}

/// Probes native, bottle, bridge in that order; lists installed copies only. A probe that learns
/// nothing (`Unknown`) is skipped, never fatal.
pub fn enumerate_copies(roots: &PollRoots, app_id: &str) -> Vec<SteamInstallCopy> {
    let mut copies = Vec::new();
    for source in ALL_ACF_SOURCES {
        match read_acf_state(roots, app_id, source) {
            AcfState::Installed {
                install_path,
                size_on_disk,
                ..
            } if !install_path.is_empty() => copies.push(SteamInstallCopy {
                source,
                install_path,
                size_on_disk,
            }),
            AcfState::Unknown => {
                eprintln!(
                    "gamelib-steampoll: enumerate_copies probe unknown for appId {app_id} source {}",
                    source_name(source)
                );
            }
            _ => {}
        }
    }
    copies
}

/// AppIds in `steamapps_dir` (other than `self_app_id`) whose manifest declares the same
/// top-level folder under `common/`. Any manifest or directory the scan could not read, and any
/// installdir that does not reduce to one plain folder, yields a conflict instead of "no
/// conflict", because the result gates a recursive delete. A missing directory is
/// `[]`, as in the TS.
///
/// Two independent rules, either one a conflict. The name rule ([`same_installdir`]): on macOS and
/// Windows case and Unicode normalization form are ignored, because the default volumes there
/// fold them and `Game`/`game` are one directory (80-REVIEW A/WR-02); elsewhere names are
/// compared exactly. The disk rule: the app's own folder and the sibling's folder are looked up
/// under `common/`, and if they are one directory the sibling is a conflict whatever the names
/// look like (a filesystem-specific case fold, an 8.3 alias, a link). A folder that is not there
/// (`NotFound`, which on Windows also covers a dangling junction or a missing drive) is no
/// conflict; any other lookup failure is one. Over-reporting only downgrades the removal to
/// manifest-only, the safe direction.
///
/// A sibling in this folder that does not say which app it is (no `appid`, or an empty one) counts
/// as the unknown conflict, listed once however many there are. Two things are skipped on purpose:
/// a second file that carries the app's own id (it describes the app being removed, so its folder
/// is the right one to delete), and a manifest with no `installdir` key (it names no folder, so it
/// is no evidence about this one).
pub fn find_other_manifests_with_installdir(
    steamapps_dir: &str,
    installdir_segment: &str,
    self_app_id: &str,
) -> Vec<String> {
    let scan = scan_acfs(&[steamapps_dir.to_string()]);
    let own = format!("appmanifest_{self_app_id}.acf");
    let mut conflicting = Vec::new();
    if scan.skipped.iter().any(|s| s.file_name != own) {
        conflicting.push(UNKNOWN_CONFLICT.to_string());
    }
    // Both sides are reduced to the top-level folder under `common/` before comparing, because
    // that folder is what a removal deletes: `Studio/GameB`, `Studio/`, `.\Studio` (and on
    // Windows `Studio.`) all live in `common/Studio` (80-REVIEW iteration 2, A/WR-01). An
    // installdir that does not reduce to a plain folder is counted as a conflict.
    let Some(target) = top_level_segment(installdir_segment) else {
        if conflicting.is_empty() {
            conflicting.push(UNKNOWN_CONFLICT.to_string());
        }
        return conflicting;
    };
    // What the app's own folder is on disk, looked up once. Only the output of `top_level_segment`
    // (no separator, `..`, `:` or NUL) is joined onto `common`, and only metadata is read.
    let common = Path::new(steamapps_dir).join("common");
    let own_folder = folder_id(&common.join(&target));
    let insensitive = cfg!(any(target_os = "macos", windows));
    for rec in &scan.records {
        if rec.file_name == own {
            continue;
        }
        let Some(raw) = rec.record.installdir.as_deref() else {
            continue;
        };
        if top_level_segment(raw).is_some_and(|seg| {
            !same_installdir(&seg, &target, insensitive)
                && !may_be_one_folder(&own_folder, &folder_id(&common.join(&seg)))
        }) {
            continue;
        }
        // A sibling that names this folder but does not say which app it is may be any app, so it
        // is the unknown conflict. The own-id test comes first: a second file that carries this
        // app's own id describes the app being removed and is no conflict.
        let appid = match rec.record.appid.as_deref() {
            Some(id) if !id.is_empty() => id,
            _ => UNKNOWN_CONFLICT,
        };
        if appid != self_app_id && !conflicting.iter().any(|c| c == appid) {
            conflicting.push(appid.to_string());
        }
    }
    conflicting
}

/// The folder directly under `common/` that a raw manifest `installdir` lives in, or `None` when
/// that cannot be read off it: empty, absolute, any `..` segment, a drive or ADS marker, or NUL.
/// Both `/` and `\` separate on every OS, since a Wine prefix's manifests use either. Win32
/// strips trailing dots and spaces from a name, so `Studio.` is `Studio` there.
pub fn top_level_segment(installdir: &str) -> Option<String> {
    if installdir.starts_with(['/', '\\']) || installdir.contains([':', '\0']) {
        return None;
    }
    let mut parts = installdir.split(['/', '\\']);
    if parts.clone().any(|s| s == "..") {
        return None;
    }
    let seg = parts.find(|s| !s.is_empty() && *s != ".")?;
    #[cfg(windows)]
    let seg = seg.trim_end_matches(['.', ' ']);
    if seg.is_empty() {
        return None;
    }
    Some(seg.to_string())
}

/// Whether two installdir names are one folder by NAME. With `insensitive` set, case and Unicode
/// normalization form are ignored (`gamelib-safety`'s `fold_key`, NFC then lowercase, the rule its
/// own path checks use); unset, the names must be equal. The conflict scan passes the host's rule
/// (set on macOS and Windows, whose default volumes fold names), and the running scan always passes
/// the folding one, because it only answers for macOS. The disk is asked separately (see
/// [`may_be_one_folder`]), because the name rule cannot know which folding the volume under the
/// library really applies.
pub(crate) fn same_installdir(a: &str, b: &str, insensitive: bool) -> bool {
    a == b || fold_key(Path::new(a), insensitive) == fold_key(Path::new(b), insensitive)
}

/// Which directory is at `path` (links followed), for comparing two names by what they resolve to.
#[cfg(unix)]
type FolderId = (u64, u64);
#[cfg(not(unix))]
type FolderId = PathBuf;

/// `Ok(Some(id))` for a folder that is there, `Ok(None)` for `NotFound` and `Err` for any other
/// failure. On unix the id is `(dev, ino)`: `canonicalize` there returns the spelling it was
/// given, so two names of one exFAT or casefolded-ext4 folder would look different. Elsewhere it
/// is the canonical path, which carries the on-disk spelling on Windows (case, 8.3 aliases and
/// junctions resolved) and is what [`guard_install_root`] already relies on.
#[cfg(unix)]
fn folder_id(path: &Path) -> std::io::Result<Option<FolderId>> {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(path) {
        Ok(m) => Ok(Some((m.dev(), m.ino()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
#[cfg(not(unix))]
fn folder_id(path: &Path) -> std::io::Result<Option<FolderId>> {
    match std::fs::canonicalize(path) {
        Ok(p) => Ok(Some(p)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether two folder lookups may be one directory. A folder that is not there cannot be shared,
/// and two ids are compared. Everything else is true: a lookup that failed cannot rule the shared
/// folder out, and the answer gates a recursive delete, so uncertain means "may be one".
fn may_be_one_folder(
    a: &std::io::Result<Option<FolderId>>,
    b: &std::io::Result<Option<FolderId>>,
) -> bool {
    match (a, b) {
        (Ok(None), _) | (_, Ok(None)) => false,
        (Ok(Some(x)), Ok(Some(y))) => x == y,
        _ => true,
    }
}

/// JS `parseInt(s, 10)` for non-negative values: leading digits, else `None`.
fn parse_int_prefix(s: &str) -> Option<u64> {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// AppIds whose manifest has StateFlags bit 4 unset (download in progress), across all native
/// libraries. The TS additionally keeps only appIds present in the in-memory library map; that
/// filter is sidecar state, so the caller applies it. An unreadable library list or scan yields
/// `[]`.
pub fn scan_downloading_app_ids(roots: &PollRoots) -> Vec<String> {
    let Ok(libs) = steam_libraries(&roots.steam_root, false) else {
        return Vec::new();
    };
    let dirs: Vec<String> = libs
        .iter()
        .map(|l| l.join("steamapps").to_string_lossy().into_owned())
        .collect();
    let scan = scan_acfs(&dirs);
    let mut out = Vec::new();
    for rec in scan.records {
        let Some(id) = rec.record.appid.as_deref().and_then(parse_int_prefix) else {
            continue;
        };
        if let Some(flags) = rec.record.state_flags {
            if flags & 4 == 0 {
                out.push(id.to_string());
            }
        }
    }
    out
}

/// Outcome of a single-root [`remove_copy`] (acfState.ts `RemoveCopyResult`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum RemoveCopyResult {
    #[serde(rename_all = "camelCase")]
    Removed {
        source: AcfSource,
        manifest_only: bool,
        /// Set only for a full `bridge` removal: the per-game bottle name
        /// (`GameLibSteamBridge-<appId>`) the TS caller resolves and hands to
        /// `removePerGameBridgeBottle`. Rust never removes a bottle.
        bridge_bottle: Option<String>,
    },
    Absent {
        source: AcfSource,
    },
    #[serde(rename_all = "camelCase")]
    Refused {
        source: AcfSource,
        reason: String,
        /// True when a delete was attempted and errored, so files may already be gone. False
        /// for every guard refusal, which touches nothing.
        delete_failed: bool,
    },
}

fn refused(source: AcfSource, reason: &str) -> RemoveCopyResult {
    RemoveCopyResult::Refused {
        source,
        reason: reason.to_string(),
        delete_failed: false,
    }
}

/// A refusal after a delete errored: files may already be gone (see `delete_failed`).
fn delete_failed(source: AcfSource, reason: &str) -> RemoveCopyResult {
    RemoveCopyResult::Refused {
        source,
        reason: reason.to_string(),
        delete_failed: true,
    }
}

/// Whether an untrusted manifest `installdir` is safe to delete as `common/<installdir>`.
#[derive(Debug, PartialEq, Eq)]
enum InstalldirShape {
    /// Exactly one plain segment.
    Single,
    /// Plain relative segments, but more than one (`Studio/GameA`): deleting it would mean
    /// deleting a parent other apps may share (80-REVIEW A/WR-01).
    Nested,
    /// Absolute, drive-prefixed, or carrying a `.`/`..` segment (80-REVIEW A/CR-01).
    Escaping,
}

fn installdir_shape(installdir: &str) -> InstalldirShape {
    // `\` and `:` are separators or drive markers on Windows; NUL is never a valid name. Refuse
    // them on every OS so one manifest means one thing everywhere.
    if installdir.contains(['\\', ':', '\0']) {
        return InstalldirShape::Escaping;
    }
    let path = Path::new(installdir);
    if path.is_absolute() || path.has_root() {
        return InstalldirShape::Escaping;
    }
    let mut count = 0usize;
    for c in path.components() {
        match c {
            Component::Normal(_) => count += 1,
            _ => return InstalldirShape::Escaping,
        }
    }
    match count {
        0 => InstalldirShape::Escaping,
        1 => InstalldirShape::Single,
        _ => InstalldirShape::Nested,
    }
}

fn is_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Windows junctions and mount points are reparse points that `is_symlink` does not report.
#[cfg(windows)]
fn is_reparse_point(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    std::fs::symlink_metadata(p)
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}
#[cfg(not(windows))]
fn is_reparse_point(_p: &Path) -> bool {
    false
}

/// The only install-root guard (D-12, T-80-11/12). Refuses unless `install_root` is absolute, has
/// no `.` or `..` segment, has a `steamapps` ancestor (case-insensitive), is not itself a symlink
/// or reparse point, has a `common` parent that is not one, and (when it exists) canonicalizes
/// strictly inside `canonicalize(steamapps_dir)/common`. `common` itself is refused, so a name
/// that Win32 reads as `common` (`...`, a single space) cannot hand `remove_dir_all` the library.
pub fn guard_install_root(steamapps_dir: &Path, install_root: &Path) -> Result<(), String> {
    let bad = |why: &str| Err(format!("install root refused: {why}"));
    if !install_root.is_absolute() {
        return bad("not absolute");
    }
    let text = install_root.to_string_lossy();
    let segs: Vec<&str> = text.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if segs.iter().any(|s| *s == "." || *s == "..") {
        return bad("dot segment");
    }
    let Some((_leaf, ancestors)) = segs.split_last() else {
        return bad("empty");
    };
    if !ancestors
        .iter()
        .any(|s| s.eq_ignore_ascii_case("steamapps"))
    {
        return bad("no steamapps ancestor");
    }
    let Some(common) = install_root.parent() else {
        return bad("no parent");
    };
    if is_symlink(install_root)
        || is_reparse_point(install_root)
        || is_symlink(common)
        || is_reparse_point(common)
    {
        return bad("symlinked root");
    }
    if std::fs::symlink_metadata(install_root).is_err() {
        // Nothing to delete; the caller removes the manifest only.
        return Ok(());
    }
    let (Ok(canon_root), Ok(canon_steamapps)) = (
        std::fs::canonicalize(install_root),
        std::fs::canonicalize(steamapps_dir),
    ) else {
        return bad("cannot canonicalize");
    };
    // Built by joining the plain name onto the canonical steamapps dir, never by canonicalizing
    // `common` itself: that would follow a link there and move the trust root.
    let canon_common = canon_steamapps.join("common");
    if canon_root.starts_with(&canon_common) && canon_root != canon_common {
        Ok(())
    } else {
        bad("outside steamapps/common")
    }
}

/// Logs a manifest delete error (appId, source and the OS error text; no path, T-80-14) and builds
/// the refusal.
fn manifest_remove_failed(app_id: &str, source: AcfSource, e: &std::io::Error) -> RemoveCopyResult {
    eprintln!(
        "gamelib-steampoll: remove_copy appId {app_id} source {}: manifest remove failed ({e})",
        source_name(source)
    );
    delete_failed(source, "manifest remove failed")
}

/// Deletes the manifest file. A manifest that is already gone counts as removed: it was read a
/// moment earlier in the same call, so "gone now" means Steam or a second removal deleted it
/// first, which is the state a removal wants. This is the TS `rmSync(path, { force: true })` rule,
/// and the game folder delete beside it treats `NotFound` the same way.
fn remove_manifest(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The answer of a removal that took the folder and the manifest.
fn removed_in_full(app_id: &str, source: AcfSource) -> RemoveCopyResult {
    RemoveCopyResult::Removed {
        source,
        manifest_only: false,
        bridge_bottle: (source == AcfSource::Bridge)
            .then(|| format!("{BRIDGE_BOTTLE_PREFIX}{app_id}")),
    }
}

/// What a removal does to the world besides reading manifests. `remove_copy` passes the real
/// ones; the tests in this module script them.
struct Removal<'a> {
    remove_dir: &'a dyn Fn(&Path) -> std::io::Result<()>,
    wait: &'a dyn Fn(Duration),
    exiting: &'a dyn Fn() -> bool,
    warn: &'a dyn Fn(&str),
}

/// Deletes ONE root's install copy for `app_id` (acfState.ts `removeSteamInstallCopy`), branch for
/// branch. Never panics. A refusal with `delete_failed` false leaves the disk untouched. With it
/// true, a delete errored and files may already be gone: the game folder is deleted first and the
/// manifest last, so the manifest is still there and a later call finishes the job. A folder that
/// could not be removed gets one more try here before that answer: the whole pass again, guards
/// included, after [`REMOVE_RETRY_WAIT`] (skipped while the app is exiting).
pub fn remove_copy(roots: &PollRoots, app_id: &str, source: AcfSource) -> RemoveCopyResult {
    let run = Removal {
        remove_dir: &|folder| std::fs::remove_dir_all(folder),
        wait: &std::thread::sleep,
        exiting: &|| gamelib_core::shutdown::global().token().is_cancelled(),
        warn: &|line| log::warn!("{line}"),
    };
    remove_copy_with(roots, app_id, source, &run)
}

fn remove_copy_with(
    roots: &PollRoots,
    app_id: &str,
    source: AcfSource,
    run: &Removal,
) -> RemoveCopyResult {
    let (first, left) = remove_copy_pass(roots, app_id, source, run.remove_dir);
    let Some((folder, error)) = left else {
        return first;
    };
    let warn_left = |attempt: u8, folder: &Path, e: &std::io::Error| {
        let code = e
            .raw_os_error()
            .map(|code| format!(", os error {code}"))
            .unwrap_or_default();
        (run.warn)(&format!(
            "gamelib-steampoll: remove_copy appId {app_id} source {}: try {attempt} failed ({:?}{code}), {}",
            source_name(source),
            e.kind(),
            leftover_names(folder, MAX_LEFTOVER_ENTRIES)
        ));
    };
    warn_left(1, &folder, &error);
    if (run.exiting)() {
        return first;
    }
    (run.wait)(REMOVE_RETRY_WAIT);
    if (run.exiting)() {
        return first;
    }
    // Nothing of the first pass is handed on: the second one reads the manifest and checks the
    // disk again, because either may have changed during the wait.
    let (second, still_left) = remove_copy_pass(roots, app_id, source, run.remove_dir);
    let answer = match second {
        RemoveCopyResult::Removed { .. } => second,
        // Both the manifest and the folder are gone: that is what was asked for. The steamapps
        // folder must still be there, or the whole library went away with the game on it.
        RemoveCopyResult::Absent { .. }
            if std::fs::symlink_metadata(&folder)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                && folder.ancestors().nth(2).is_some_and(Path::is_dir) =>
        {
            removed_in_full(app_id, source)
        }
        _ => {
            if let Some((folder, error)) = still_left {
                warn_left(2, &folder, &error);
            }
            return first;
        }
    };
    let done = match answer {
        RemoveCopyResult::Removed {
            manifest_only: true,
            ..
        } => "removed the manifest only, the folder is shared",
        _ => "removed it",
    };
    (run.warn)(&format!(
        "gamelib-steampoll: remove_copy appId {app_id} source {}: the second try {done}",
        source_name(source)
    ));
    answer
}

/// The system's error code when `path` cannot be opened for deletion, such as 32 for a file another
/// program has open without sharing it. It deletes nothing and follows no link. A program file that is
/// running can be opened this way and still not be deleted, so `None` is not a promise.
#[cfg(windows)]
fn delete_blocked(path: &Path) -> Option<i32> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    std::fs::OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        // The first flag is what lets a folder be opened.
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .err()?
        .raw_os_error()
}

/// An open file never keeps itself from being deleted here.
#[cfg(not(windows))]
fn delete_blocked(_path: &Path) -> Option<i32> {
    None
}

/// What is left in `folder`, for the warning: first what cannot be deleted ([`delete_blocked`], `.` is
/// `folder` itself), because the removal stops at the first such file and can leave thousands, then
/// how many files, links and empty folders there are,
/// and the names of the newest (a file written while the removal ran sorts to the top). Names are
/// relative to `folder`, joined with `/`, and escaped, so that a line break in a name stays inside
/// the log line. No link or reparse point is entered, the folder itself included, and what cannot
/// be read is skipped. The walk stops after `max_entries`.
fn leftover_names(folder: &Path, max_entries: usize) -> String {
    let is_folder = |p: &Path, m: &std::fs::Metadata| m.is_dir() && !is_reparse_point(p);
    let mut found: Vec<(Option<SystemTime>, String)> = Vec::new();
    let mut blocked: Vec<String> = Vec::new();
    let mut note_blocked = |path: &Path, name: &str| {
        if blocked.len() < MAX_BLOCKED_NAMES {
            if let Some(code) = delete_blocked(path) {
                blocked.push(format!("{name:?} (os error {code})"));
            }
        }
    };
    let mut pending = Vec::new();
    if std::fs::symlink_metadata(folder).is_ok_and(|m| is_folder(folder, &m)) {
        note_blocked(folder, ".");
        pending.push((folder.to_path_buf(), String::new()));
    }
    let mut visited = 0usize;
    let mut cut_short = false;
    'walk: while let Some((dir, prefix)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut empty = true;
        for entry in entries.flatten() {
            empty = false;
            if visited == max_entries {
                cut_short = true;
                break 'walk;
            }
            visited += 1;
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            note_blocked(&path, &name);
            if is_folder(&path, &meta) {
                pending.push((path, format!("{name}/")));
            } else {
                found.push((meta.modified().ok(), name));
            }
        }
        // An empty folder is what is left of it, under its own name; its `prefix` ends in `/`.
        if empty && !prefix.is_empty() {
            let modified = std::fs::symlink_metadata(&dir).and_then(|m| m.modified());
            found.push((modified.ok(), prefix));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let at_least = if cut_short { "at least " } else { "" };
    let mut line = String::new();
    if !blocked.is_empty() {
        line = format!("cannot be deleted: {}; ", blocked.join(", "));
    }
    line.push_str(&format!("{at_least}{} files left", found.len()));
    let names: Vec<String> = found
        .iter()
        .take(MAX_LEFTOVER_NAMES)
        .map(|(_, name)| format!("{name:?}"))
        .collect();
    if !names.is_empty() {
        line.push_str(": ");
        line.push_str(&names.join(", "));
    }
    line
}

/// One whole pass: read the manifest, check everything, remove. The second value is set only when
/// the folder removal itself errored: the folder that is left, and the error.
fn remove_copy_pass(
    roots: &PollRoots,
    app_id: &str,
    source: AcfSource,
    remove_dir: &dyn Fn(&Path) -> std::io::Result<()>,
) -> (RemoveCopyResult, Option<(PathBuf, std::io::Error)>) {
    let src = source_name(source);
    if !is_numeric_app_id(app_id) {
        eprintln!("gamelib-steampoll: remove_copy rejected non-numeric appId (source {src})");
        return (refused(source, "invalid appId"), None);
    }
    let (state, location) = read_acf_state_located(roots, app_id, source);
    match state {
        AcfState::Absent => return (RemoveCopyResult::Absent { source }, None),
        AcfState::Unknown => return (refused(source, "install state unknown"), None),
        AcfState::Downloading { .. } => {
            eprintln!("gamelib-steampoll: remove_copy refused appId {app_id} source {src}: install in progress");
            return (refused(source, "install in progress"), None);
        }
        AcfState::Installed { .. } => {}
    }
    let Some(location) = location else {
        return (refused(source, "no install path"), None);
    };
    let installdir = location.installdir.unwrap_or_default();
    if installdir.is_empty() {
        return (refused(source, "no install path"), None);
    }

    // The library root is the steamapps dir the manifest was actually read from (one of the
    // configured roots), never recovered from installPath: an absolute or `..`-climbing
    // installdir could otherwise point the root, the guard and the conflict scan at another
    // library (80-REVIEW A/CR-01). The installdir itself must be exactly one plain segment, so
    // the directory deleted is the one the manifest names (80-REVIEW A/WR-01). The conflict scan
    // reduces every other manifest's installdir to its top-level folder before comparing, so a
    // nested or oddly spelled co-install in this folder still counts (iteration 2, A/WR-01).
    match installdir_shape(&installdir) {
        InstalldirShape::Single => {}
        InstalldirShape::Nested => {
            eprintln!(
                "gamelib-steampoll: remove_copy refused appId {app_id} source {src}: nested installdir"
            );
            return (refused(source, "installdir is not a single folder"), None);
        }
        InstalldirShape::Escaping => {
            eprintln!(
                "gamelib-steampoll: remove_copy refused appId {app_id} source {src}: outside common/"
            );
            return (refused(source, "install path outside common/"), None);
        }
    }
    let segment = Path::new(&installdir)
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();

    let steamapps_dir = PathBuf::from(&location.steamapps_dir);
    let common_root = steamapps_dir.join("common");
    let install_root = common_root.join(&segment);
    let manifest_path = steamapps_dir.join(format!("appmanifest_{app_id}.acf"));

    if let Err(reason) = guard_install_root(&steamapps_dir, &install_root) {
        eprintln!("gamelib-steampoll: remove_copy refused appId {app_id} source {src}: {reason}");
        return (refused(source, "install path outside common/"), None);
    }

    let conflicting =
        find_other_manifests_with_installdir(&steamapps_dir.to_string_lossy(), &segment, app_id);
    if !conflicting.is_empty() {
        eprintln!(
            "gamelib-steampoll: remove_copy appId {app_id} source {src}: installdir shared with {}; manifest only",
            conflicting.join(",")
        );
        if let Err(e) = remove_manifest(&manifest_path) {
            return (manifest_remove_failed(app_id, source, &e), None);
        }
        let removed = RemoveCopyResult::Removed {
            source,
            manifest_only: true,
            bridge_bottle: None,
        };
        return (removed, None);
    }

    // guard_install_root above has vetted install_root; `remove_dir` is remove_dir_all, which
    // does not follow a symlink at the top level either.
    if let Err(e) = remove_dir(&install_root) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!(
                "gamelib-steampoll: remove_copy appId {app_id} source {src}: remove failed ({:?})",
                e.kind()
            );
            let left = Some((install_root, e));
            return (delete_failed(source, "remove failed"), left);
        }
    }
    if let Err(e) = remove_manifest(&manifest_path) {
        return (manifest_remove_failed(app_id, source, &e), None);
    }
    eprintln!("gamelib-steampoll: remove_copy removed appId {app_id} source {src}");

    (removed_in_full(app_id, source), None)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io::{Error, ErrorKind};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
    use tempfile::TempDir;

    use super::{
        leftover_names, remove_copy_with, remove_manifest, Removal, RemoveCopyResult,
        MAX_LEFTOVER_ENTRIES,
    };
    use crate::acf_state::{AcfSource, PollRoots};

    const APP: &str = "63000";
    /// Distinctive, so that a log line holding it cannot be an accident.
    const FOLDER: &str = "HoardInstallDir";

    /// One installed app in a library under a temporary directory. The same steamapps folder is
    /// the bridge root, so the bridge cases need no second setup.
    struct World {
        tmp: TempDir,
        roots: PollRoots,
        steamapps: PathBuf,
        game: PathBuf,
        manifest: PathBuf,
    }

    fn put_manifest(steamapps: &Path, app_id: &str) {
        let params = AppManifestParams {
            app_id: app_id.to_string(),
            installdir: FOLDER.to_string(),
            name: "Game".to_string(),
            size_on_disk: "9000".to_string(),
            buildid: Some("1".to_string()),
            last_owner: None,
            state_flags: Some("4".to_string()),
            bytes: None,
            beta_key: None,
            installed_depots: Vec::new(),
        };
        write_app_manifest(steamapps, &params, 1_700_000_000).unwrap();
    }

    fn world() -> World {
        let tmp = TempDir::new().unwrap();
        let steam = tmp.path().join("steam");
        let steamapps = steam.join("steamapps");
        let game = steamapps.join("common").join(FOLDER);
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("game.bin"), b"x").unwrap();
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
            steam.display()
        );
        std::fs::write(steamapps.join("libraryfolders.vdf"), vdf).unwrap();
        put_manifest(&steamapps, APP);
        let roots = PollRoots {
            steam_root: steam.to_string_lossy().into_owned(),
            bottle_steamapps_root: None,
            bridge_steamapps_root: Some(steamapps.to_string_lossy().into_owned()),
        };
        let manifest = steamapps.join(format!("appmanifest_{APP}.acf"));
        World {
            tmp,
            roots,
            steamapps,
            game,
            manifest,
        }
    }

    /// What the scripted pieces saw.
    struct Seen {
        result: RemoveCopyResult,
        removals: usize,
        waits: Vec<Duration>,
        lines: Vec<String>,
    }

    /// Runs `remove_copy` with a folder removal that errors `failures` times and then really
    /// removes. `exit_at_start` sets the exit flag before the call, and `during_wait` runs inside
    /// the wait and answers whether the flag is set afterwards.
    fn run(
        w: &World,
        source: AcfSource,
        failures: usize,
        exit_at_start: bool,
        during_wait: &dyn Fn(&World) -> bool,
    ) -> Seen {
        let removals = Cell::new(0);
        let exiting = Cell::new(exit_at_start);
        let waits = RefCell::new(Vec::new());
        let lines = RefCell::new(Vec::new());
        let result = remove_copy_with(
            &w.roots,
            APP,
            source,
            &Removal {
                remove_dir: &|folder| {
                    removals.set(removals.get() + 1);
                    if removals.get() <= failures {
                        return Err(Error::other("scripted"));
                    }
                    std::fs::remove_dir_all(folder)
                },
                wait: &|for_how_long| {
                    waits.borrow_mut().push(for_how_long);
                    exiting.set(during_wait(w));
                },
                exiting: &|| exiting.get(),
                warn: &|line| lines.borrow_mut().push(line.to_string()),
            },
        );
        Seen {
            result,
            removals: removals.get(),
            waits: waits.into_inner(),
            lines: lines.into_inner(),
        }
    }

    fn nothing(_: &World) -> bool {
        false
    }

    fn removed(manifest_only: bool) -> RemoveCopyResult {
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only,
            bridge_bottle: None,
        }
    }

    fn first_refusal(source: AcfSource) -> RemoveCopyResult {
        RemoveCopyResult::Refused {
            source,
            reason: "remove failed".to_string(),
            delete_failed: true,
        }
    }

    fn no_line_names_a_path(w: &World, lines: &[String]) {
        let tmp = w.tmp.path().to_string_lossy().into_owned();
        let tmp_name = w.tmp.path().file_name().unwrap().to_string_lossy();
        for line in lines {
            assert!(!line.contains(&tmp), "{line}");
            assert!(!line.contains(&*tmp_name), "{line}");
            assert!(!line.contains(FOLDER), "{line}");
            assert!(!line.contains('\n'), "{line}");
        }
    }

    #[test]
    fn a_removal_that_errors_once_is_tried_again_after_a_second() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 1, false, &nothing);
        assert_eq!(seen.result, removed(false));
        assert_eq!(seen.removals, 2);
        assert_eq!(seen.waits, vec![Duration::from_secs(1)]);
        assert_eq!(seen.lines.len(), 2, "{:?}", seen.lines);
        assert!(
            seen.lines[0].contains("appId 63000 source native: try 1"),
            "{}",
            seen.lines[0]
        );
        assert!(
            seen.lines[0].contains("1 files left: \"game.bin\""),
            "{}",
            seen.lines[0]
        );
        assert!(
            seen.lines[1].contains("the second try removed it"),
            "{}",
            seen.lines[1]
        );
        no_line_names_a_path(&w, &seen.lines);
        assert!(!w.game.exists() && !w.manifest.exists());
    }

    #[test]
    fn a_removal_that_errors_twice_answers_the_first_refusal() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 2, false, &nothing);
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.removals, 2);
        assert_eq!(seen.waits.len(), 1);
        assert_eq!(seen.lines.len(), 2, "{:?}", seen.lines);
        assert!(seen.lines[0].contains("try 1") && seen.lines[0].contains("files left"));
        assert!(seen.lines[1].contains("try 2") && seen.lines[1].contains("files left"));
        no_line_names_a_path(&w, &seen.lines);
        assert!(w.manifest.exists(), "the manifest is what a retry needs");
    }

    #[test]
    fn a_removal_that_works_at_once_is_neither_repeated_nor_logged() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 0, false, &nothing);
        assert_eq!(seen.result, removed(false));
        assert_eq!(seen.removals, 1);
        assert!(seen.waits.is_empty() && seen.lines.is_empty());
    }

    #[test]
    fn a_folder_that_is_not_found_counts_as_removed() {
        let w = world();
        let lines = RefCell::new(Vec::new());
        let result = remove_copy_with(
            &w.roots,
            APP,
            AcfSource::Native,
            &Removal {
                remove_dir: &|_| Err(Error::from(ErrorKind::NotFound)),
                wait: &|_| panic!("no wait"),
                exiting: &|| false,
                warn: &|line| lines.borrow_mut().push(line.to_string()),
            },
        );
        assert_eq!(result, removed(false));
        assert!(lines.borrow().is_empty());
    }

    #[test]
    fn a_manifest_that_cannot_be_deleted_is_not_tried_again() {
        let w = world();
        let result = remove_copy_with(
            &w.roots,
            APP,
            AcfSource::Native,
            &Removal {
                // A directory where the manifest was: `remove_file` refuses it on every system.
                remove_dir: &|folder| {
                    std::fs::remove_file(&w.manifest)?;
                    std::fs::create_dir(&w.manifest)?;
                    std::fs::remove_dir_all(folder)
                },
                wait: &|_| panic!("no wait"),
                exiting: &|| false,
                warn: &|line| panic!("no warning: {line}"),
            },
        );
        assert_eq!(
            result,
            RemoveCopyResult::Refused {
                source: AcfSource::Native,
                reason: "manifest remove failed".to_string(),
                delete_failed: true
            }
        );
    }

    #[test]
    fn at_exit_there_is_no_wait_and_no_second_try() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 1, true, &nothing);
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.removals, 1);
        assert!(seen.waits.is_empty());
        assert_eq!(seen.lines.len(), 1, "{:?}", seen.lines);
        assert!(seen.lines[0].contains("try 1"));
        assert!(w.manifest.exists() && w.game.join("game.bin").exists());
    }

    #[test]
    fn an_exit_during_the_wait_stops_the_second_try() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 1, false, &|_| true);
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.removals, 1);
        assert_eq!(seen.waits.len(), 1);
        assert!(w.manifest.exists() && w.game.join("game.bin").exists());
    }

    /// The second pass runs the guard again, so a link planted during the wait is not followed.
    #[cfg(unix)]
    #[test]
    fn a_link_planted_during_the_wait_is_refused_and_its_target_is_untouched() {
        let w = world();
        let victim = w.tmp.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("precious.txt"), b"keep").unwrap();
        let seen = run(&w, AcfSource::Native, 1, false, &|w| {
            std::fs::remove_dir_all(&w.game).unwrap();
            std::os::unix::fs::symlink(&victim, &w.game).unwrap();
            false
        });
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.removals, 1, "the removal is not called for a link");
        assert!(victim.join("precious.txt").exists());
        assert!(w.manifest.exists());
    }

    /// The second pass scans for shared folders again.
    #[test]
    fn a_second_manifest_planted_during_the_wait_keeps_the_folder() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 1, false, &|w| {
            put_manifest(&w.steamapps, "228980");
            false
        });
        assert_eq!(seen.result, removed(true));
        assert_eq!(
            seen.removals, 1,
            "the removal is not called for a shared folder"
        );
        assert!(
            seen.lines[1].contains("the second try removed the manifest only"),
            "{:?}",
            seen.lines
        );
        assert!(w.game.join("game.bin").exists());
        assert!(!w.manifest.exists());
        assert!(w.steamapps.join("appmanifest_228980.acf").exists());
    }

    #[test]
    fn manifest_and_folder_gone_during_the_wait_counts_as_removed() {
        for source in [AcfSource::Native, AcfSource::Bridge] {
            let w = world();
            let seen = run(&w, source, 1, false, &|w| {
                std::fs::remove_dir_all(&w.game).unwrap();
                std::fs::remove_file(&w.manifest).unwrap();
                false
            });
            assert_eq!(
                seen.result,
                RemoveCopyResult::Removed {
                    source,
                    manifest_only: false,
                    bridge_bottle: (source == AcfSource::Bridge)
                        .then(|| "GameLibSteamBridge-63000".to_string()),
                }
            );
            assert_eq!(seen.removals, 1);
        }
    }

    #[test]
    fn a_library_gone_during_the_wait_is_not_a_removal() {
        // An unplugged drive: nothing of it can be read, and the game is still on it.
        let w = world();
        let unplugged = w.tmp.path().join("unplugged");
        let seen = run(&w, AcfSource::Native, 1, false, &|w| {
            std::fs::rename(&w.steamapps, &unplugged).unwrap();
            false
        });
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert!(unplugged.join("common").join(FOLDER).exists());
    }

    #[test]
    fn a_manifest_alone_gone_during_the_wait_answers_the_first_refusal() {
        let w = world();
        let seen = run(&w, AcfSource::Native, 1, false, &|w| {
            std::fs::remove_file(&w.manifest).unwrap();
            false
        });
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.removals, 1);
        assert!(w.game.join("game.bin").exists());
    }

    fn file_modified_at(path: &Path, seconds: u64) {
        std::fs::write(path, b"x").unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }

    #[test]
    fn leftovers_name_at_most_twenty_entries_newest_first() {
        let tmp = TempDir::new().unwrap();
        for i in 0..25 {
            file_modified_at(&tmp.path().join(format!("f{i:02}")), 1_000 + i);
        }
        let expected: Vec<String> = (5..25).rev().map(|i| format!("\"f{i:02}\"")).collect();
        assert_eq!(
            leftover_names(tmp.path(), MAX_LEFTOVER_ENTRIES),
            format!("25 files left: {}", expected.join(", "))
        );
    }

    #[test]
    fn leftovers_are_relative_with_slashes_and_end_an_empty_folder_with_one() {
        let tmp = TempDir::new().unwrap();
        let sub = tmp.path().join("data").join("saves");
        std::fs::create_dir_all(&sub).unwrap();
        file_modified_at(&sub.join("slot.sav"), 1_000);
        std::fs::create_dir(tmp.path().join("empty")).unwrap();
        let line = leftover_names(tmp.path(), MAX_LEFTOVER_ENTRIES);
        // A folder that holds something is not counted itself. The empty one is newer than 1970.
        assert_eq!(line, "2 files left: \"empty/\", \"data/saves/slot.sav\"");
    }

    /// Windows allows no line break in a name, and making a link there needs a privilege.
    #[cfg(unix)]
    #[test]
    fn leftovers_escape_a_line_break_and_do_not_follow_a_link() {
        let tmp = TempDir::new().unwrap();
        let folder = tmp.path().join("folder");
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"x").unwrap();
        file_modified_at(&folder.join("a\nb"), 1_000);
        std::os::unix::fs::symlink(&outside, folder.join("link")).unwrap();
        let line = leftover_names(&folder, MAX_LEFTOVER_ENTRIES);
        assert_eq!(line, "2 files left: \"link\", \"a\\nb\"");

        // The folder itself replaced by a link: nothing behind it is named.
        let link = tmp.path().join("root-link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert_eq!(leftover_names(&link, MAX_LEFTOVER_ENTRIES), "0 files left");
    }

    /// Opens a file as a program that shares it with nobody.
    #[cfg(windows)]
    fn lock(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    }

    /// 32 is ERROR_SHARING_VIOLATION.
    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_named_with_the_error_code_on_both_tries() {
        let w = world();
        let data = w.game.join("Data");
        std::fs::create_dir(&data).unwrap();
        file_modified_at(&data.join("old.bmp"), 1_000);
        for i in 0..25 {
            file_modified_at(&data.join(format!("z{i:02}")), 2_000 + i);
        }
        let held = lock(&data.join("old.bmp"));
        let seen = run(&w, AcfSource::Native, 0, false, &nothing);
        assert_eq!(seen.result, first_refusal(AcfSource::Native));
        assert_eq!(seen.lines.len(), 2, "{:?}", seen.lines);
        for line in &seen.lines {
            assert!(
                line.contains("os error 32), cannot be deleted: \"Data/old.bmp\" (os error 32); "),
                "{line}"
            );
        }
        no_line_names_a_path(&w, &seen.lines);
        assert!(w.manifest.exists());

        drop(held);
        let seen = run(&w, AcfSource::Native, 0, false, &nothing);
        assert_eq!(seen.result, removed(false));
        assert!(seen.lines.is_empty() && !w.game.exists());
    }

    #[cfg(windows)]
    #[test]
    fn at_most_five_locked_files_are_named_and_all_are_kept() {
        let tmp = TempDir::new().unwrap();
        let mut held = Vec::new();
        for i in 0..7 {
            let path = tmp.path().join(format!("f{i}"));
            std::fs::write(&path, b"x").unwrap();
            held.push(lock(&path));
        }
        let line = leftover_names(tmp.path(), MAX_LEFTOVER_ENTRIES);
        assert_eq!(line.matches("(os error 32)").count(), 5, "{line}");
        assert!(line.contains("; 7 files left: "), "{line}");
        drop(held);
        // Asking deletes nothing.
        let line = leftover_names(tmp.path(), MAX_LEFTOVER_ENTRIES);
        assert!(line.starts_with("7 files left: "), "{line}");
    }

    #[test]
    fn leftovers_of_an_empty_or_missing_folder_are_zero() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(
            leftover_names(tmp.path(), MAX_LEFTOVER_ENTRIES),
            "0 files left"
        );
        assert_eq!(
            leftover_names(&tmp.path().join("gone"), MAX_LEFTOVER_ENTRIES),
            "0 files left"
        );
    }

    #[test]
    fn leftovers_stop_at_the_entry_limit_and_say_at_least() {
        let tmp = TempDir::new().unwrap();
        for i in 0..5 {
            file_modified_at(&tmp.path().join(format!("f{i}")), 1_000);
        }
        assert!(leftover_names(tmp.path(), 3).starts_with("at least 3 files left: "));
        assert!(leftover_names(tmp.path(), 5).starts_with("5 files left: "));
    }

    /// In-module because `remove_copy` reads the manifest first, so no public call can reach
    /// "already gone" without a race.
    #[test]
    fn a_manifest_that_is_already_gone_counts_as_removed() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("appmanifest_63000.acf");
        std::fs::write(&path, b"x").unwrap();
        remove_manifest(&path).unwrap();
        assert!(!path.exists());
        remove_manifest(&path).unwrap();
    }
}
