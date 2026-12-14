//! The overlay attach watch (`overlayAttachWatch.ts`, ported in 97.2-03): the diagnostic that reads Mac Steam's
//! `console_log.txt` for the `GameOverlay: started` line after a launch.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;

use crate::bottled::waiting::{stamped_ms, LocalZone};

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

/// The text before the path of an attach line, after the stamp: ` GameOverlay: started '`.
const LINE_HEAD: &str = " GameOverlay: started '";

/// The binary the path ends in.
const OVERLAY_BINARY: &str = "/gameoverlayui";

/// The text between the quote that closes the path and the overlay pid: `' (pid `.
const PID_OPEN: &str = "' (pid ";

/// The text between the overlay pid and the game pid: `) for game process `.
const GAME_OPEN: &str = ") for game process ";

/// The longest path the TypeScript's pattern allowed, in UTF-16 code units (`[^'\n]{1,1024}`).
const MAX_PATH_UNITS: usize = 1024;

/// One to ten ASCII digits at the start of `text` (the whole digit run), and what follows. `None` for none, or for a run of
/// eleven or more: the TypeScript's `[0-9]{1,10}` was followed by a fixed character, so a longer run never matched.
fn leading_pid(text: &str) -> Option<(u64, &str)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=10).contains(&digits) {
        return None;
    }
    let (run, after) = text.split_at(digits);
    run.parse().ok().map(|pid| (pid, after))
}

/// The two pids of one attach line's text after the stamp (`OVERLAY_ATTACH_RE`, by hand, no pattern engine, A2):
/// ` GameOverlay: started '<path>/gameoverlayui' (pid <1-10 digits>) for game process <1-10 digits>` and nothing after.
/// The path is 1-1024 UTF-16 units with no `'`, so the first `'` ends it.
fn parse_attach_text(text: &str) -> Option<OverlayAttach> {
    let after_head = text.strip_prefix(LINE_HEAD)?;
    let quote = after_head.find('\'')?;
    let (shown, rest) = after_head.split_at(quote);
    let path = shown.strip_suffix(OVERLAY_BINARY)?;
    // `[^'\n]` also excludes a newline; a line is split on `\n`, so none can be here.
    let units = path.encode_utf16().count();
    if !(1..=MAX_PATH_UNITS).contains(&units) {
        return None;
    }
    let (overlay_pid, rest) = leading_pid(rest.strip_prefix(PID_OPEN)?)?;
    let (game_pid, rest) = leading_pid(rest.strip_prefix(GAME_OPEN)?)?;
    rest.is_empty().then_some(OverlayAttach {
        overlay_pid,
        game_pid,
    })
}

/// The attach line of a console-log tail (`findOverlayAttach`): of the stamped lines at or after `launch_started_ms` minus
/// [`CUTOFF_SLACK_MS`] (the stamp is read in `zone`; an unstamped line never counts), the one that is a
/// `GameOverlay: started '<path>/gameoverlayui' (pid N) for game process M` line. With `game_pid` the first such line of
/// that game process wins, else the first such line (Pitfall 8: Steam may attach for another game of the same launch
/// window, so the preference is the caller's to pass once its pid is known).
///
/// The TypeScript's answer also held the matched console line, which carries `/Users/<name>/...`; this answers the two pids
/// only (RESEARCH delta 1, T-28-04).
pub fn find_overlay_attach(
    tail: &str,
    launch_started_ms: i64,
    game_pid: Option<u64>,
    zone: &dyn LocalZone,
) -> Option<OverlayAttach> {
    let cutoff = launch_started_ms - CUTOFF_SLACK_MS;
    let mut first: Option<OverlayAttach> = None;
    for raw in tail.split('\n') {
        let Some((stamped, text)) = stamped_ms(raw, zone) else {
            continue;
        };
        if stamped < cutoff {
            continue;
        }
        let Some(found) = parse_attach_text(text) else {
            continue;
        };
        if game_pid.is_none_or(|wanted| found.game_pid == wanted) {
            return Some(found);
        }
        first.get_or_insert(found);
    }
    first
}

/// The name the watch holds on the app-wide shutdown for as long as it is in flight (D-09).
pub const WATCH_REGISTRANT: &str = "steambridge-overlay-watch";

/// What one watch is asked to do (`watchOverlayAttach`'s options).
pub struct AttachWatchRequest {
    /// The appId: one to ten ASCII digits, else the watch reads nothing.
    pub app_id: String,
    /// Mac Steam's `console_log.txt` ([`mac_steam_console_log_path`]).
    pub console_log: PathBuf,
    /// When the launch started, in Unix milliseconds.
    pub launch_started_ms: i64,
    /// The game process to prefer when more than one attach line is in the window.
    pub game_pid: Option<u64>,
    /// How long to watch, `None` for [`OVERLAY_ATTACH_TIMEOUT_MS`]; clamped to 1 to 60 s.
    pub timeout_ms: Option<u64>,
}

/// What the watch reaches outside itself for: the log's tail and the zone its stamps are written in.
pub trait AttachWatchPorts: Send + Sync + 'static {
    /// At most `max` bytes from the end of the file at `path`, as text; empty for a file that cannot be read.
    fn read_tail(&self, path: &Path, max: u64) -> String;
    /// The zone the log's stamps are in.
    fn zone(&self) -> &dyn LocalZone;
}

/// The production ports: the bottled monitor's own tail reader, and the zone the shell fills.
pub struct ProdAttachWatchPorts {
    zone: Arc<dyn LocalZone>,
}

impl ProdAttachWatchPorts {
    pub fn new(zone: Arc<dyn LocalZone>) -> ProdAttachWatchPorts {
        ProdAttachWatchPorts { zone }
    }
}

impl AttachWatchPorts for ProdAttachWatchPorts {
    fn read_tail(&self, path: &Path, max: u64) -> String {
        crate::bottled::waiting::read_tail(path, max)
    }

    fn zone(&self) -> &dyn LocalZone {
        self.zone.as_ref()
    }
}

/// How a watch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachOutcome {
    /// The overlay UI attached to the game.
    Attached {
        overlay_pid: u64,
        game_pid: u64,
        elapsed_ms: u64,
    },
    /// The window passed (or the appId was not one) with no attach.
    NotAttached,
    /// The quit began.
    Aborted,
}

/// RED stub: answers at once, reads nothing.
pub async fn watch_overlay_attach(
    _request: AttachWatchRequest,
    _ports: Arc<dyn AttachWatchPorts>,
    _shutdown: Shutdown,
) -> AttachOutcome {
    AttachOutcome::NotAttached
}
