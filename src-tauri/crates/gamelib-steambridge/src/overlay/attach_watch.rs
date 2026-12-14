//! The overlay attach watch (`overlayAttachWatch.ts`, ported in 97.2-03): the diagnostic that reads Mac Steam's
//! `console_log.txt` for the `GameOverlay: started` line after a launch.

use std::path::{Path, PathBuf};

use crate::bottled::waiting::LocalZone;

/// How often the watch reads the log (`OVERLAY_ATTACH_POLL_MS`).
pub const OVERLAY_ATTACH_POLL_MS: u64 = 1000;

/// How long the watch waits for the attach on a TCP clone (`OVERLAY_ATTACH_TIMEOUT_MS`).
pub const OVERLAY_ATTACH_TIMEOUT_MS: u64 = 10_000;

/// How long it waits on a DRM clone (`OVERLAY_ATTACH_DRM_TIMEOUT_MS`).
pub const OVERLAY_ATTACH_DRM_TIMEOUT_MS: u64 = 30_000;

/// The most bytes one read takes from the end of the log (`TAIL_BYTES`).
pub const TAIL_BYTES: u64 = 65_536;

/// How much before the launch a line may be stamped and still count (`CUTOFF_SLACK_MS`).
pub const CUTOFF_SLACK_MS: i64 = 5000;

/// The two pids of one attach line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayAttach {
    pub overlay_pid: u64,
    pub game_pid: u64,
}

/// Mac Steam's console log under `user_home`.
pub fn mac_steam_console_log_path(user_home: &Path) -> PathBuf {
    user_home
        .join("Library")
        .join("Application Support")
        .join("Steam")
        .join("logs")
        .join("console_log.txt")
}

/// RED stub: finds nothing.
pub fn find_overlay_attach(
    _tail: &str,
    _launch_started_ms: i64,
    _game_pid: Option<u64>,
    _zone: &dyn LocalZone,
) -> Option<OverlayAttach> {
    None
}
