//! Copy half of acfState.ts (enumerate, find-other-manifests, scan-downloading, remove). Ported by
//! plan 05 (D-12).
//!
//! `remove_copy` deletes directories, so it is the security-critical piece of Phase 80: the install
//! root passes [`guard_install_root`] (and only that guard, which exists only in Rust) before any
//! `remove_dir_all`. Bottle lifecycle stays TS: a bridge removal only reports which per-game
//! bottle the caller should hand to `removePerGameBridgeBottle`; this module never removes a
//! bottle. Logging: appId, source and outcome only (T-80-14).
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
fn top_level_segment(installdir: &str) -> Option<String> {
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
        /// (`GameLibSteamBridge-<appId>`) the TS caller resolves (legacy shared bottle => skip)
        /// and hands to `removePerGameBridgeBottle`. Rust never removes a bottle.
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

/// Deletes ONE root's install copy for `app_id` (acfState.ts `removeSteamInstallCopy`), branch for
/// branch. Never panics. A refusal with `delete_failed` false leaves the disk untouched. With it
/// true, a delete errored and files may already be gone: the game folder is deleted first and the
/// manifest last, so the manifest is still there and a second call finishes the job.
pub fn remove_copy(roots: &PollRoots, app_id: &str, source: AcfSource) -> RemoveCopyResult {
    let src = source_name(source);
    if !is_numeric_app_id(app_id) {
        eprintln!("gamelib-steampoll: remove_copy rejected non-numeric appId (source {src})");
        return refused(source, "invalid appId");
    }
    let (state, location) = read_acf_state_located(roots, app_id, source);
    match state {
        AcfState::Absent => return RemoveCopyResult::Absent { source },
        AcfState::Unknown => return refused(source, "install state unknown"),
        AcfState::Downloading { .. } => {
            eprintln!("gamelib-steampoll: remove_copy refused appId {app_id} source {src}: install in progress");
            return refused(source, "install in progress");
        }
        AcfState::Installed { .. } => {}
    }
    let Some(location) = location else {
        return refused(source, "no install path");
    };
    let installdir = location.installdir.unwrap_or_default();
    if installdir.is_empty() {
        return refused(source, "no install path");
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
            return refused(source, "installdir is not a single folder");
        }
        InstalldirShape::Escaping => {
            eprintln!(
                "gamelib-steampoll: remove_copy refused appId {app_id} source {src}: outside common/"
            );
            return refused(source, "install path outside common/");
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
        return refused(source, "install path outside common/");
    }

    let conflicting =
        find_other_manifests_with_installdir(&steamapps_dir.to_string_lossy(), &segment, app_id);
    if !conflicting.is_empty() {
        eprintln!(
            "gamelib-steampoll: remove_copy appId {app_id} source {src}: installdir shared with {}; manifest only",
            conflicting.join(",")
        );
        if let Err(e) = remove_manifest(&manifest_path) {
            return manifest_remove_failed(app_id, source, &e);
        }
        return RemoveCopyResult::Removed {
            source,
            manifest_only: true,
            bridge_bottle: None,
        };
    }

    // guard_install_root above has vetted install_root; remove_dir_all does not follow a
    // symlink at the top level either.
    if let Err(e) = std::fs::remove_dir_all(&install_root) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!(
                "gamelib-steampoll: remove_copy appId {app_id} source {src}: remove failed ({:?})",
                e.kind()
            );
            return delete_failed(source, "remove failed");
        }
    }
    if let Err(e) = remove_manifest(&manifest_path) {
        return manifest_remove_failed(app_id, source, &e);
    }
    eprintln!("gamelib-steampoll: remove_copy removed appId {app_id} source {src}");

    RemoveCopyResult::Removed {
        source,
        manifest_only: false,
        bridge_bottle: (source == AcfSource::Bridge)
            .then(|| format!("{BRIDGE_BOTTLE_PREFIX}{app_id}")),
    }
}

#[cfg(test)]
mod tests {
    use super::remove_manifest;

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
