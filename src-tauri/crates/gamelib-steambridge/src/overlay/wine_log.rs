//! The overlay's wine-log trace root, its retention and the new log's path (`openOverlayWineLog`, `overlayWineLog.ts`, ported
//! in 97.2-02; D-11, T-97.2-04).
//!
//! The overlay's wine log is `<appFolder>/steam-bridge/overlay/trace/<appId>-<stamp>.overlay.wine.log`
//! ([`head::wine_log`](crate::head::wine_log) decides the roots and the name). [`prepare_overlay_wine_log`] does what has to
//! happen before the file exists, in the TypeScript's order:
//!
//! 1. the app id is one to ten digits and the app folder is absolute;
//! 2. the trace root is made (mode `0700`), is a real directory (`lstat`, never a link or a file), and is set to `0700`;
//! 3. retention: of the `<appId>-<1-16 digits>.overlay.wine.log` regular files already there (by `lstat`: a link or a
//!    directory of that name is not one), all but the newest [`OVERLAY_WINE_LOG_KEEP_PER_APP`]` - 1` by numeric id are
//!    removed, so the new log makes eight. Nothing else is touched: no other app's log, no other name, no directory.
//!    A removal that fails is a warning, never a refusal;
//! 4. an entry of any kind already at the new path refuses (it is never reused, followed or replaced).
//!
//! **The file is not created here (RESEARCH delta 4, D-11).** The TypeScript created it with an exclusive open and kept the
//! descriptor. The Rust answers the path only; the launch op's own open ([`BoundedWineLog::open`](crate::prod::BoundedWineLog::open):
//! `O_NOFOLLOW`, `O_NONBLOCK`, an fstat that must say regular file, mode `0600`) creates it, so no check of a name is ever
//! separated from the open of it.
//!
//! **A refusal logs fixed words (RESEARCH delta 3, T-28-04):** `SteamGame: appId <id> overlay wine log unavailable (<word>)`,
//! never a path or a thrown error's text, and the app id only as `<id>` when it is one to ten digits (else `invalid`).
//! The log is a diagnostic: a refusal never fails the launch, the caller launches without the sink.

use std::fs;
use std::path::{Path, PathBuf};

use super::notice::safe_id;
use crate::head::wine_log::{overlay_wine_log_path, trace_roots};

/// How many overlay wine logs one app keeps, the new one counted (`OVERLAY_WINE_LOG_KEEP_PER_APP`).
pub const OVERLAY_WINE_LOG_KEEP_PER_APP: usize = 8;

/// The suffix of an overlay wine log's name, after `<appId>-<digits>`.
const SUFFIX: &str = ".overlay.wine.log";

/// One to ten ASCII digits (`^[0-9]{1,10}$`).
fn is_app_id(text: &str) -> bool {
    (1..=10).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// `<digits>` of `<appId>-<digits>.overlay.wine.log` for a name of that shape (one to sixteen digits), else `None`.
fn retained_id(name: &str, app_id: &str) -> Option<u64> {
    let stem = name.strip_suffix(SUFFIX)?;
    let digits = stem.strip_prefix(app_id)?.strip_prefix('-')?;
    if !(1..=16).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// One refusal: a warning of fixed words and `None`.
fn refuse(app_id: &str, word: &str) -> Option<PathBuf> {
    log::warn!(
        "SteamGame: appId {} overlay wine log unavailable ({word})",
        safe_id(app_id)
    );
    None
}

/// Makes the trace root (mode `0700`), checks it is a real directory, and sets it to `0700`. The word names what failed.
pub(crate) fn make_trace_root(root: &Path) -> Result<(), &'static str> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(root)
            .map_err(|_| "root-unavailable")?;
        let is_dir = fs::symlink_metadata(root)
            .map_err(|_| "root-unavailable")?
            .is_dir();
        if !is_dir {
            return Err("root-not-directory");
        }
        // The mode is set through a descriptor opened without following a link, so a root swapped for a link after the
        // check above is refused (`ELOOP`) rather than chmod'ed.
        let dir = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(root)
            .map_err(|_| "root-unavailable")?;
        dir.set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|_| "root-unavailable")
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(root).map_err(|_| "root-unavailable")?;
        let is_dir = fs::symlink_metadata(root)
            .map_err(|_| "root-unavailable")?
            .is_dir();
        if is_dir {
            Ok(())
        } else {
            Err("root-not-directory")
        }
    }
}

/// Removes the overlay wine logs of all but the newest [`OVERLAY_WINE_LOG_KEEP_PER_APP`]` - 1` ids of `app_id` under `root`.
/// Only regular files (`lstat`, never a link) whose name matched are removed. A listing or a removal that fails is a
/// warning of fixed words; a listing that fails removes nothing.
fn prune_old_logs(root: &Path, app_id: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        log::warn!(
            "SteamGame: appId {} overlay wine log retention failed",
            safe_id(app_id)
        );
        return;
    };
    let mut found: Vec<(u64, String)> = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(id) = retained_id(&name, app_id) else {
            continue;
        };
        if !fs::symlink_metadata(root.join(&name)).is_ok_and(|m| m.is_file()) {
            continue;
        }
        found.push((id, name));
    }
    // Newest first, a tie keeping the order found (the TypeScript's stable sort).
    found.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, name) in found.into_iter().skip(OVERLAY_WINE_LOG_KEEP_PER_APP - 1) {
        if fs::remove_file(root.join(&name)).is_err() {
            log::warn!(
                "SteamGame: appId {} overlay wine log removal failed",
                safe_id(app_id)
            );
        }
    }
}

/// `openOverlayWineLog` without the open: prepares the overlay trace root under `app_folder` for `app_id`'s log stamped
/// `now_ms` and answers the log's path, which the launch op then opens (`BoundedWineLog::open`). `None` (with one warning
/// of fixed words) for an app id that is not one to ten digits, an app folder that is not absolute, a trace root that cannot
/// be made, is a link or is not a directory, or an entry of any kind already at the new path.
pub fn prepare_overlay_wine_log(app_folder: &Path, app_id: &str, now_ms: u64) -> Option<PathBuf> {
    if !is_app_id(app_id) {
        return refuse(app_id, "invalid-app-id");
    }
    if !app_folder.is_absolute() {
        return refuse(app_id, "root-not-absolute");
    }
    let [_, root] = trace_roots(app_folder);
    if let Err(word) = make_trace_root(&root) {
        return refuse(app_id, word);
    }
    prune_old_logs(&root, app_id);
    let path = overlay_wine_log_path(app_folder, app_id, now_ms)?;
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(path),
        Err(_) => refuse(app_id, "path-unavailable"),
        Ok(_) => refuse(app_id, "path-taken"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_folder() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let app = fs::canonicalize(dir.path())
            .expect("canonicalise")
            .join("app");
        fs::create_dir(&app).expect("make the app folder");
        (dir, app)
    }

    #[test]
    fn a_name_is_retained_only_in_the_exact_shape_of_its_app() {
        let id = |name: &str| retained_id(name, "62");
        assert_eq!(id("62-5.overlay.wine.log"), Some(5));
        assert_eq!(
            id("62-1700000000000.overlay.wine.log"),
            Some(1_700_000_000_000)
        );
        assert_eq!(
            id("62-9999999999999999.overlay.wine.log"),
            Some(9_999_999_999_999_999)
        );
        for other in [
            "620-5.overlay.wine.log",
            "6-5.overlay.wine.log",
            "62-5.overlay.wine.log.bak",
            "62-5.wine.log",
            "62-x.overlay.wine.log",
            "62-.overlay.wine.log",
            "62-12345678901234567.overlay.wine.log",
            "62.overlay.wine.log",
            "62--5.overlay.wine.log",
        ] {
            assert_eq!(id(other), None, "{other}");
        }
    }

    #[test]
    fn retention_keeps_the_newest_seven_older_logs_by_number_so_the_new_one_makes_eight() {
        let (_guard, app) = app_folder();
        let root = trace_roots(&app)[1].clone();
        fs::create_dir_all(&root).expect("make the root");
        for id in [1_u64, 2, 3, 10, 20, 30, 100, 200, 300] {
            fs::write(root.join(format!("62-{id}.overlay.wine.log")), "x").expect("seed a log");
        }
        fs::write(root.join("63-1.overlay.wine.log"), "x").expect("seed another app's log");
        let path = prepare_overlay_wine_log(&app, "62", 1_000).expect("a path");
        assert_eq!(path, root.join("62-1000.overlay.wine.log"));
        let mut left: Vec<String> = fs::read_dir(&root)
            .expect("list the root")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "62-10.overlay.wine.log",
                "62-100.overlay.wine.log",
                "62-20.overlay.wine.log",
                "62-200.overlay.wine.log",
                "62-3.overlay.wine.log",
                "62-30.overlay.wine.log",
                "62-300.overlay.wine.log",
                "63-1.overlay.wine.log",
            ],
            "the two oldest (1 and 2) went; another app's log stayed"
        );
        assert_eq!(OVERLAY_WINE_LOG_KEEP_PER_APP, 8);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_root_is_refused_and_nothing_behind_it_is_removed() {
        let (_guard, app) = app_folder();
        let root = trace_roots(&app)[1].clone();
        fs::create_dir_all(root.parent().expect("a parent")).expect("make the overlay folder");
        let outside = app.join("outside");
        fs::create_dir(&outside).expect("make the link target");
        for id in 1..=9 {
            fs::write(outside.join(format!("62-{id}.overlay.wine.log")), "x").expect("seed a log");
        }
        std::os::unix::fs::symlink(&outside, &root).expect("link the root");
        assert_eq!(prepare_overlay_wine_log(&app, "62", 1_000), None);
        assert_eq!(fs::read_dir(&outside).expect("list").count(), 9);
    }
}
