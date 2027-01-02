//! The clone core's file primitives (`runnerCrossover.ts`, Phase 97.1-04): the bounded hash, the regular-file stat, the path
//! containment check, and the runners-root removal and in-use helpers.
//!
//! Containment is the control that keeps a removal inside the runners root, so [`is_contained`], [`safe_remove`] and
//! [`remove_inside`] are the TypeScript's, byte for byte in what they accept. A removal goes through gamelib-safety's
//! `remove_tree` (T-97.1-13), never a recursive delete of this module's own. Failures carry fixed words: a path never
//! reaches a message (T-28-04), which is the one place an error here is worded differently from the TypeScript's (its
//! `ENOENT: ..., lstat '<path>'` text).
//!
//! Paths are POSIX text: the clone is a macOS feature.

use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gamelib_safety::remove::remove_tree;
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{Outcome, Request, Target, TargetKind};
use regex::Regex;
use sha2::{Digest, Sha256};

use super::ports::RunToolPort;
use super::RUNNER_TIMEOUTS;

/// Why a regular-file check refused (`statRegular`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatError {
    /// A symlink, a directory or anything but a regular file; the file's own name.
    NotRegular(String),
    /// Larger than the cap; the file's own name.
    TooLarge(String),
    /// The file could not be read at all (missing, no permission); the file's own name.
    Unreadable(String),
}

impl StatError {
    /// The refusal as the TypeScript worded it (`<name> is not a regular file`, `<name> is too large`); an unreadable file
    /// is `cannot read <name>`, where the TypeScript passed Node's `ENOENT: ..., lstat '<path>'` through.
    pub fn message(&self) -> String {
        match self {
            StatError::NotRegular(name) => format!("{name} is not a regular file"),
            StatError::TooLarge(name) => format!("{name} is too large"),
            StatError::Unreadable(name) => format!("cannot read {name}"),
        }
    }
}

/// `path.basename`: the last segment, trailing slashes ignored.
pub fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

/// `path.dirname` of a POSIX path: everything before the last segment, `/` for a top-level name, `.` for a bare name.
pub fn dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        None => ".".to_string(),
        Some(0) => "/".to_string(),
        Some(i) => trimmed[..i].to_string(),
    }
}

/// `path.join(base, rel)` for the layouts here: `base` and `rel` joined by one `/`.
pub fn join(base: &str, rel: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), rel)
}

/// `sha256File`: the lowercase hex sha256 of the file's bytes, read in 64 KiB chunks.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hex(&hash.finalize()))
}

/// Lowercase hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// `statRegular`: `lstat` a path that must be a regular, non-symlink file of at most `max_bytes`.
pub fn stat_regular(path: &Path, max_bytes: u64) -> Result<Metadata, StatError> {
    let name = basename(&path.to_string_lossy()).to_string();
    let meta = fs::symlink_metadata(path).map_err(|_| StatError::Unreadable(name.clone()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(StatError::NotRegular(name));
    }
    if meta.len() > max_bytes {
        return Err(StatError::TooLarge(name));
    }
    Ok(meta)
}

/// Resolves `path` to its segments the way `path.relative` does: against the working directory when it is relative, with
/// `.` dropped and `..` popped.
fn segments(path: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    if !path.starts_with('/') {
        if let Ok(cwd) = std::env::current_dir() {
            for part in cwd.to_string_lossy().split('/') {
                if !part.is_empty() {
                    parts.push(part.to_string());
                }
            }
        }
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other.to_string()),
        }
    }
    parts
}

/// `isContained`: `candidate` lies strictly inside `root` (`path.relative(root, candidate)` is neither empty nor starts with
/// `..`).
pub fn is_contained(root: &str, candidate: &str) -> bool {
    let root = segments(root);
    let candidate = segments(candidate);
    let common = root
        .iter()
        .zip(candidate.iter())
        .take_while(|(a, b)| a == b)
        .count();
    // Anything of the root left over is a `..` in the relative path; nothing of the candidate left over is `''`.
    common == root.len() && candidate.len() > common
}

/// `^(crossover-[0-9.]+|\.crossover-[0-9.]+\.partial-[A-Za-z0-9]+)$`: the only names a removal under the runners root may
/// name.
fn removable_name() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(crossover-[0-9.]+|\.crossover-[0-9.]+\.partial-[A-Za-z0-9]+)$")
            .expect("the removable-name pattern is valid")
    })
}

/// Whether `name` is one the runners root may lose (`REMOVABLE_RE`).
pub fn is_removable_name(name: &str) -> bool {
    removable_name().is_match(name)
}

/// One recursive removal of `target` under `trust_root`, through gamelib-safety's guard. `true` when nothing is left.
///
/// It asks no protected-roots list (`gamelib_engine::config::protected_roots`), because no caller can be pointed at a
/// user folder (98.2 SC3 audit, quick 261229-vhm). Every target is a name GameLib made, under a root no setting moves:
/// - the runner clones, the Valve client cache and the DRM component: `crossover-<build>`, `<manifest version>`,
///   `<component id>`, their `.partial-` and `.stale-` siblings, and files inside a partial, all under
///   `<app>/steam-bridge/{drm,overlay}`;
/// - the restore staging tree: `<bottle>/.gamelib-restore/<appId>`, wherever the bottle is. A bottle that is itself a
///   protected root would not change the answer: the target is strictly inside it;
/// - the old save backups of a bridged game: `<app>/save-backups/steam-cloud/<appId>/<13 digits>`.
///
/// A new caller whose target or root can come from a setting must pass the list.
pub(crate) fn guarded_remove(trust_root: &str, target: &str) -> bool {
    let request = Request {
        targets: vec![Target {
            id: "clone".to_string(),
            path: target.to_string(),
            kind: TargetKind::AppData,
            trust_root: Some(trust_root.to_string()),
            executable: None,
        }],
        // No game owns a runner directory: the list is known and empty, not unreadable.
        known_installs: Some(Vec::new()),
        self_key: None,
        protected_roots: Vec::new(),
    };
    remove_tree(&request, CaseMode::Auto).outcome == Outcome::Removed
}

/// How long a partial directory must have gone untouched before a sweep or prune may remove it (WR-01, T-97.1-48).
///
/// A removal by name alone is only safe if this process's flight is the only writer of the directory. Until 97.3 it is
/// not: the TypeScript DRM launch path (`valveClient.ts`, `steamclientLayerInstall.ts`, `runnerClone.ts`) writes the same
/// directories under the same names, and neither side can see the other's flight. So the one signal both share is the
/// directory's age. The bound is derived, not asserted: the longest a writer, Rust or TypeScript, goes without touching its
/// partial is the runner `cp` ([`RUNNER_TIMEOUTS`]`.cp`, 900 s), then the Valve package download
/// (`VALVE_PACKAGE_TIMEOUT_MS`, 600 s), then the component download (`COMPONENT_DOWNLOAD_TIMEOUT_MS`, 300 s). One hour is
/// longer than all three, so a partial untouched for more than that has no live writer.
pub const ABANDONED_AFTER: Duration = Duration::from_secs(3600);

/// Whether the directory at `path` is a partial that no writer has touched for more than [`ABANDONED_AFTER`].
///
/// Fails closed: a path that cannot be stat'ed, whose modification time the platform cannot give, or whose time is in the
/// future is not abandoned. A `.stale-{pid}-{ms}` name is aged by the creation stamp it carries, because the rename that
/// made the directory stale kept its old contents' mtime. A `.partial-` name is never read for a stamp (its random
/// suffix can be all digits); it is aged by mtime.
pub fn is_abandoned(path: &Path) -> bool {
    is_abandoned_at(path, SystemTime::now())
}

/// [`is_abandoned`] at a chosen `now`.
pub(crate) fn is_abandoned_at(path: &Path, now: SystemTime) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    let touched = match stale_stamp(path) {
        Some(ms) => UNIX_EPOCH + Duration::from_millis(ms),
        None => match meta.modified() {
            Ok(time) => time,
            Err(_) => return false,
        },
    };
    now.duration_since(touched)
        .is_ok_and(|elapsed| elapsed > ABANDONED_AFTER)
}

/// The creation stamp (epoch milliseconds) in a `.stale-{pid}-{ms}` name, or `None` for any other name or one that does
/// not parse.
fn stale_stamp(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    let (_, after) = name.rsplit_once(".stale-")?;
    let (pid, ms) = after.split_once('-')?;
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if ms.is_empty() || !ms.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    ms.parse().ok()
}

/// Sets the modification time of the directory at `path` back by `by` (a test seeds a leftover an earlier run made).
#[cfg(test)]
pub(crate) fn backdate(path: &Path, by: Duration) {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    // Windows refuses a plain open of a directory: it needs backup semantics, and write access to set a time.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options.write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    let dir = options.open(path).expect("open the directory");
    dir.set_modified(SystemTime::now() - by)
        .expect("set the directory's mtime");
}

/// `safeRemove`: the only removal path for entries directly under the runners root. `false` for a target that is not a
/// direct child of `root`, whose name is not a runner or partial name, that does not exist, or that is a symlink.
pub fn safe_remove(root: &str, target: &str) -> bool {
    if !is_contained(root, target) || dirname(target) != root {
        return false;
    }
    if !is_removable_name(basename(target)) {
        return false;
    }
    match fs::symlink_metadata(target) {
        Ok(meta) if !meta.file_type().is_symlink() => guarded_remove(root, target),
        _ => false,
    }
}

/// `removeInside`: removes something inside a partial dir (containment checked, best effort, never fails).
pub fn remove_inside(root: &str, target: &str) {
    if is_contained(root, target) && fs::symlink_metadata(target).is_ok() {
        let _ = guarded_remove(root, target);
    }
}

/// `psListing`: the process listing (`ps -axww -o command=`); `None` when `ps` failed, timed out or was cancelled, which
/// the callers count as in use.
pub async fn ps_listing(tools: &dyn RunToolPort, timeout_ms: u64) -> Option<String> {
    let run = tools
        .run(
            "/bin/ps",
            vec![
                "-axww".to_string(),
                "-o".to_string(),
                "command=".to_string(),
            ],
            timeout_ms,
            None,
        )
        .await;
    run.succeeded().then_some(run.stdout)
}

/// `isPathInUse`: a running process names a file under `dir`. The clone's wineserver runs under its own unix path for as
/// long as any Wine process in the bottle lives, so this full-width command scan catches a running game even though Wine
/// retitles game processes to Windows paths. A failed `ps` counts as in use (fail safe).
pub async fn is_path_in_use(tools: &dyn RunToolPort, dir: &str) -> bool {
    match ps_listing(tools, RUNNER_TIMEOUTS.ps).await {
        None => true,
        Some(listing) => listing.contains(&format!("{dir}/")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_is_strictly_inside() {
        assert!(is_contained("/a/b", "/a/b/c"));
        assert!(is_contained("/a/b", "/a/b/c/d"));
        assert!(is_contained("/a/b/", "/a/b/c"));
        assert!(!is_contained("/a/b", "/a/b"));
        assert!(!is_contained("/a/b", "/a"));
        assert!(!is_contained("/a/b", "/a/bc"));
        assert!(!is_contained("/a/b", "/a/b/../c"));
        assert!(is_contained("/a/b", "/a/b/c/../d"));
        assert!(!is_contained("/a/b", "/x/y"));
    }

    #[test]
    fn dirname_and_basename_follow_path_posix() {
        assert_eq!(dirname("/a/b/c"), "/a/b");
        assert_eq!(dirname("/a/b/c/"), "/a/b");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(dirname("a"), ".");
        assert_eq!(basename("/a/b/c"), "c");
        assert_eq!(basename("/a/b/c/"), "c");
        assert_eq!(basename("c"), "c");
    }

    fn made(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().expect("a temp dir");
        let dir = root.path().join(name);
        fs::create_dir(&dir).expect("make the directory");
        (root, dir)
    }

    #[test]
    fn the_bound_is_longer_than_every_writer_silent_window() {
        let bound = ABANDONED_AFTER.as_millis() as u64;
        assert!(bound > RUNNER_TIMEOUTS.cp);
        assert!(bound > crate::drm::valve_client::VALVE_PACKAGE_TIMEOUT_MS);
        assert!(bound > crate::drm::component::COMPONENT_DOWNLOAD_TIMEOUT_MS);
    }

    #[test]
    fn a_directory_is_abandoned_only_past_the_bound() {
        let (_root, dir) = made(".partial-abc123");
        let now = SystemTime::now();
        assert!(!is_abandoned_at(&dir, now));
        assert!(!is_abandoned_at(
            &dir,
            now + ABANDONED_AFTER - Duration::from_secs(60)
        ));
        assert!(is_abandoned_at(
            &dir,
            now + ABANDONED_AFTER + Duration::from_secs(60)
        ));
        backdate(&dir, ABANDONED_AFTER + Duration::from_secs(60));
        assert!(is_abandoned(&dir));
        backdate(&dir, ABANDONED_AFTER - Duration::from_secs(60));
        assert!(!is_abandoned(&dir));
    }

    #[test]
    fn a_stale_directory_is_aged_by_its_name_stamp_not_its_mtime() {
        let now = SystemTime::now();
        let now_ms = now
            .duration_since(UNIX_EPOCH)
            .expect("after the epoch")
            .as_millis();
        // Old contents' mtime, fresh stamp: the rename kept the mtime, so it must not count.
        let (_a, fresh) = made(&format!(".stale-77-{now_ms}"));
        backdate(&fresh, Duration::from_secs(7200));
        assert!(!is_abandoned(&fresh));
        // Fresh mtime, ancient stamp: the stamp decides.
        let (_b, ancient) = made(".stale-1-2");
        assert!(is_abandoned(&ancient));
        // The same for the component cache's name.
        let (_c, component) = made(".AbC.stale-4242-1");
        assert!(is_abandoned(&component));
        // An unparseable stamp falls back to mtime.
        let (_d, odd) = made(".stale-nope");
        assert!(!is_abandoned(&odd));
        backdate(&odd, Duration::from_secs(7200));
        assert!(is_abandoned(&odd));
    }

    #[test]
    fn a_partial_suffix_of_digits_is_never_read_as_a_stamp() {
        // `.stale-` is the only marker that carries a stamp: six digits here would parse as a tiny, ancient one.
        let (_root, dir) = made(".partial-123456");
        assert!(!is_abandoned(&dir));
        let (_root, dir) = made(".crossover-26.3.0.39832.partial-000001");
        assert!(!is_abandoned(&dir));
    }

    #[test]
    fn the_age_check_fails_closed() {
        let root = tempfile::tempdir().expect("a temp dir");
        assert!(!is_abandoned(&root.path().join(".partial-missing")));
        assert!(!is_abandoned(&root.path().join(".stale-1-2")));
        let (_r, dir) = made(".partial-future");
        let past = SystemTime::now() - Duration::from_secs(7200);
        assert!(
            !is_abandoned_at(&dir, past),
            "an mtime in the future is not abandoned"
        );
    }

    #[test]
    fn only_runner_and_partial_names_are_removable() {
        for ok in [
            "crossover-26.3.0.39832",
            ".crossover-26.3.0.39832.partial-a1B2c3",
        ] {
            assert!(is_removable_name(ok), "{ok}");
        }
        for no in [
            "crossover-",
            "crossover-1.0.0/..",
            "Crossover-26.3.0",
            ".crossover-26.3.0.partial-",
            ".crossover-26.3.0.partial-a_b",
            "crossover-26.3.0.39832 ",
            "other",
            "",
        ] {
            assert!(!is_removable_name(no), "{no:?}");
        }
    }
}
