//! The wine session output of the DRM bottle stage (`stageWineLog.ts`, Phase 97.1-08; Phase 56 plan 32).
//!
//! The stage's `reg add` runs in its own wine session, which the game later reuses, and its output used to go nowhere. This
//! opens a bounded, link-safe sink for it beside the DRM traces: `<trace root>/<appId>-<id>.stage.wine.log`.
//!
//! Retention is owned here: `<appId>-<id>.stage.wine.log` is never matched by the launch's per-id retention
//! (`trace::retained_launch_id` reads `.log` and `.wine.log` only, and `.stage` follows the digits), and this module never
//! touches `<appId>-<id>.log` or `<appId>-<id>.wine.log`. At most [`DRM_STAGE_LOG_KEEP_PER_APP`] stage logs of one app stay.
//!
//! The open follows the 97-05 wine log's rules (D-11, T-97.1-31): the trace root is a real directory (never a link), the file
//! is created exclusively (`O_EXCL`, so a file or link planted at the name is refused) with `O_NOFOLLOW | O_NONBLOCK` (a link
//! or a FIFO there never reaches a read or write), mode 0600, and the opened file's own `fstat` must say regular file.
//!
//! Nothing here fails the stage: a log that cannot be opened is `None`, and a write that fails ends the log. A log line names
//! the app id and the bottle's name, never a path (T-28-04).

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// How many stage logs one app keeps, the new one counted (`DRM_STAGE_LOG_KEEP_PER_APP`).
pub const DRM_STAGE_LOG_KEEP_PER_APP: usize = 8;

/// The most a stage log holds (`maxBytes`, 2 MiB).
pub const STAGE_LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// An open stage log.
#[derive(Debug)]
pub struct StageWineLog {
    /// The log's path.
    pub path: PathBuf,
    file: Option<File>,
    written: u64,
    max_bytes: u64,
}

/// One to ten ASCII digits (`^[0-9]{1,10}$`).
fn is_app_id(text: &str) -> bool {
    (1..=10).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// `<digits>` of `<appId>-<digits>.stage.wine.log` for a name of that shape (one to sixteen digits), else `None`.
fn stage_log_id(name: &str, app_id: &str) -> Option<u64> {
    let stem = name.strip_suffix(".stage.wine.log")?;
    let digits = stem.strip_prefix(app_id)?.strip_prefix('-')?;
    if !(1..=16).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// `new Date(ms).toISOString()`: `YYYY-MM-DDTHH:MM:SS.mmmZ`, UTC.
pub fn iso_from_ms(ms: u64) -> String {
    let days = i64::try_from(ms / 86_400_000).unwrap_or(0);
    let day_ms = ms % 86_400_000;
    // Days since 1970-01-01 to a civil date (Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_ms / 3_600_000,
        day_ms / 60_000 % 60,
        day_ms / 1000 % 60,
        day_ms % 1000
    )
}

/// Removes the stage logs of all but the newest `DRM_STAGE_LOG_KEEP_PER_APP - 1` ids of `app_id` under `root`, so the new
/// one makes [`DRM_STAGE_LOG_KEEP_PER_APP`]. Only regular files (`lstat`, never a link) whose name matched are removed. A
/// removal that fails is a warning; a listing that fails removes nothing.
fn prune_old_stage_logs(root: &Path, app_id: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        log::warn!("stageWineLog: retention failed for appId {app_id}");
        return;
    };
    let mut found: Vec<(u64, String)> = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(id) = stage_log_id(&name, app_id) else {
            continue;
        };
        if !fs::symlink_metadata(root.join(&name)).is_ok_and(|m| m.is_file()) {
            continue;
        }
        found.push((id, name));
    }
    // Newest first, a tie keeping the order found (the TypeScript's stable sort).
    found.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, name) in found.into_iter().skip(DRM_STAGE_LOG_KEEP_PER_APP - 1) {
        if fs::remove_file(root.join(&name)).is_err() {
            log::warn!("stageWineLog: a stage log removal failed for appId {app_id}");
        }
    }
}

/// Makes the trace root (mode 0700, a real directory, never a link).
fn make_trace_root(root: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root)?;
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(std::io::Error::other("the trace dir is not a directory"));
        }
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(root)?;
        if !fs::symlink_metadata(root)?.is_dir() {
            return Err(std::io::Error::other("the trace dir is not a directory"));
        }
        Ok(())
    }
}

/// `openStageWineLog`: opens `<trace_root>/<app_id>-<now_ms>.stage.wine.log` after pruning the old ones, and writes its
/// first line. `None` (with one warning) for an app id that is not one to ten digits, a trace root that is not absolute or
/// is a link, or a file that cannot be created.
pub fn open_stage_wine_log(
    trace_root: &Path,
    app_id: &str,
    now_ms: u64,
    bottle_name: &str,
) -> Option<StageWineLog> {
    open_stage_wine_log_capped(trace_root, app_id, now_ms, bottle_name, STAGE_LOG_MAX_BYTES)
}

/// [`open_stage_wine_log`] with another cap (a test's).
pub fn open_stage_wine_log_capped(
    trace_root: &Path,
    app_id: &str,
    now_ms: u64,
    bottle_name: &str,
    max_bytes: u64,
) -> Option<StageWineLog> {
    let opened = (|| -> Result<StageWineLog, &'static str> {
        if !is_app_id(app_id) {
            return Err("invalid appId");
        }
        if !trace_root.is_absolute() {
            return Err("trace root is not absolute");
        }
        make_trace_root(trace_root).map_err(|_| "trace dir is a symlink or not a directory")?;
        prune_old_stage_logs(trace_root, app_id);
        let path = trace_root.join(format!("{app_id}-{now_ms}.stage.wine.log"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options
            .open(&path)
            .map_err(|_| "the log could not be created")?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err("the log is not a regular file");
        }
        Ok(StageWineLog {
            path,
            file: Some(file),
            written: 0,
            max_bytes,
        })
    })();
    match opened {
        Ok(mut log) => {
            log.write(&format!(
                "[gamelib] stage session appId={app_id} bottle={bottle_name} started={}\n",
                iso_from_ms(now_ms)
            ));
            Some(log)
        }
        Err(why) => {
            log::warn!("stageWineLog: unavailable: {why}");
            None
        }
    }
}

impl StageWineLog {
    /// Appends `text`, or as much as the cap leaves and then a fixed truncation line; nothing once the cap was reached. The
    /// cut is backed off to a character boundary, so a capped log is still UTF-8.
    pub fn write(&mut self, text: &str) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        let bytes = text.as_bytes();
        let len = bytes.len() as u64;
        let result = if self.written + len > self.max_bytes {
            let mut room = usize::try_from(self.max_bytes.saturating_sub(self.written))
                .unwrap_or(0)
                .min(text.len());
            while room > 0 && !text.is_char_boundary(room) {
                room -= 1;
            }
            let marker = format!(
                "\n[gamelib] stage wine log truncated at {} bytes\n",
                self.max_bytes
            );
            self.written = self.max_bytes;
            let head = file.write_all(&bytes[..room]);
            let tail = file.write_all(marker.as_bytes());
            // Nothing more is written after the cap.
            self.file = None;
            head.and(tail)
        } else {
            self.written += len;
            file.write_all(bytes)
        };
        if result.is_err() {
            self.file = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_iso_time_is_the_javascript_one() {
        assert_eq!(iso_from_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_from_ms(1_795_953_600_000), "2026-11-29T12:00:00.000Z");
        assert_eq!(iso_from_ms(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(iso_from_ms(4_102_444_799_999), "2099-12-31T23:59:59.999Z");
    }

    fn trace_root() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap().join("trace");
        (dir, root)
    }

    #[test]
    fn a_log_is_created_exclusively_under_the_trace_root_and_pruned_to_eight() {
        let (_dir, root) = trace_root();
        fs::create_dir_all(&root).unwrap();
        for id in 1..=10u64 {
            fs::write(root.join(format!("7-{id}.stage.wine.log")), "old").unwrap();
        }
        // Another app's, the launch's own two shapes and a name that only looks like one stay.
        for other in [
            "8-1.stage.wine.log",
            "7-1.log",
            "7-1.wine.log",
            "7-x.stage.wine.log",
        ] {
            fs::write(root.join(other), "keep").unwrap();
        }
        let mut log = open_stage_wine_log(&root, "7", 99, "GameLibSteamBridge-7").expect("opened");
        assert_eq!(log.path, root.join("7-99.stage.wine.log"));
        log.write("[gamelib] stage attempt 0\n");
        drop(log);
        let mut names: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with("7-") && n.ends_with(".stage.wine.log"))
            .filter(|n| n != "7-x.stage.wine.log")
            .collect();
        names.sort();
        // Seven newest old ones (4..=10) and the new one.
        assert_eq!(names.len(), DRM_STAGE_LOG_KEEP_PER_APP);
        assert!(!names.contains(&"7-3.stage.wine.log".to_string()));
        assert!(names.contains(&"7-4.stage.wine.log".to_string()));
        assert!(names.contains(&"7-99.stage.wine.log".to_string()));
        for kept in [
            "8-1.stage.wine.log",
            "7-1.log",
            "7-1.wine.log",
            "7-x.stage.wine.log",
        ] {
            assert!(root.join(kept).exists(), "{kept}");
        }
        let body = fs::read_to_string(root.join("7-99.stage.wine.log")).unwrap();
        assert!(body.starts_with(
            "[gamelib] stage session appId=7 bottle=GameLibSteamBridge-7 started=1970-01-01T00:00:00.099Z\n"
        ));
        assert!(body.ends_with("[gamelib] stage attempt 0\n"));
    }

    #[test]
    fn the_launch_retention_never_matches_a_stage_log_name() {
        for name in ["7-1.stage.wine.log", "7-12345.stage.wine.log"] {
            assert_eq!(crate::drm::trace::retained_launch_id(name, "7"), None);
            assert!(stage_log_id(name, "7").is_some());
        }
        // And the reverse: a stage log's retention reads no launch file.
        for name in ["7-1.log", "7-1.wine.log", "7-1.overlay.wine.log"] {
            assert_eq!(stage_log_id(name, "7"), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_link_or_file_at_the_name_is_refused_and_never_followed() {
        let (dir, root) = trace_root();
        fs::create_dir_all(&root).unwrap();
        let victim = dir.path().join("victim");
        fs::write(&victim, "victim").unwrap();
        std::os::unix::fs::symlink(&victim, root.join("7-5.stage.wine.log")).unwrap();
        assert!(open_stage_wine_log(&root, "7", 5, "b").is_none());
        assert_eq!(fs::read_to_string(&victim).unwrap(), "victim");
        fs::remove_file(root.join("7-5.stage.wine.log")).unwrap();
        fs::write(root.join("7-6.stage.wine.log"), "planted").unwrap();
        assert!(open_stage_wine_log(&root, "7", 6, "b").is_none());
        assert_eq!(
            fs::read_to_string(root.join("7-6.stage.wine.log")).unwrap(),
            "planted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_trace_root_that_is_a_link_is_refused() {
        let (dir, root) = trace_root();
        let real = dir.path().join("real");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &root).unwrap();
        assert!(open_stage_wine_log(&root, "7", 1, "b").is_none());
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
    }

    #[test]
    fn a_bad_app_id_or_a_relative_root_opens_nothing() {
        let (_dir, root) = trace_root();
        assert!(open_stage_wine_log(&root, "7x", 1, "b").is_none());
        assert!(open_stage_wine_log(&root, "", 1, "b").is_none());
        assert!(open_stage_wine_log(&root, "12345678901", 1, "b").is_none());
        assert!(open_stage_wine_log(Path::new("trace"), "7", 1, "b").is_none());
        assert!(!root.exists());
    }

    #[test]
    fn a_log_is_bounded_and_ends_with_the_truncation_line() {
        let (_dir, root) = trace_root();
        let mut log = open_stage_wine_log_capped(&root, "7", 1, "b", 100).expect("opened");
        log.write(&"x".repeat(500));
        log.write("after");
        let path = log.path.clone();
        drop(log);
        let body = fs::read_to_string(path).unwrap();
        assert!(body.ends_with("\n[gamelib] stage wine log truncated at 100 bytes\n"));
        assert!(!body.contains("after"));
        assert_eq!(body.matches("truncated").count(), 1);
    }

    #[test]
    fn a_capped_log_is_cut_at_a_character_boundary() {
        let (_dir, root) = trace_root();
        let log = open_stage_wine_log_capped(&root, "7", 1, "b", 1 << 20).expect("opened");
        let first_line = fs::metadata(&log.path).unwrap().len();
        drop(log);

        // Characters of two, three and four bytes, more of them than any cap below leaves room for.
        let text = "é€😀".repeat(4);
        let mut split = Vec::new();
        for room in 0..=8 {
            let cap = first_line + room;
            let mut log =
                open_stage_wine_log_capped(&root, "7", 2 + room, "b", cap).expect("opened");
            log.write(&text);
            let path = log.path.clone();
            drop(log);
            let body = fs::read(path).unwrap();
            let marker = format!("\n[gamelib] stage wine log truncated at {cap} bytes\n");
            assert!(body.ends_with(marker.as_bytes()), "room {room}");
            assert!((body.len() - marker.len()) as u64 <= cap, "room {room}");
            if std::str::from_utf8(&body).is_err() {
                split.push(room);
            }
        }
        assert_eq!(split, Vec::<u64>::new(), "rooms that left half a character");
    }
}
