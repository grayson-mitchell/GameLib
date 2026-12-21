//! Steam's own record of a game it launched, read by the direct launch's follow on macOS (90.5-15,
//! G-90.5-2, D-11).
//!
//! Why it exists. The follow decides "Steam took the launch over" from the RunningAppID poller, and Mac
//! Steam writes no RunningAppID, so on macOS that claim never fired. `gameprocess_log.txt` in Steam's
//! log folder is the record that does exist. Three line shapes matter, each after a `[YYYY-MM-DD HH:MM:SS] `
//! stamp:
//!
//! - `AppID <id> adding PID <pid> as a tracked process`, with an OPTIONAL trailing launch command;
//! - `AppID <id> no longer tracking PID <pid>, exit code <n>` (not used: the removal below ends a run);
//! - `Remove <id> from running list`.
//!
//! The rule (D-11, measured against the real logs): a tracked-process line that carries a launch command
//! means Steam created the process; one without is the game attaching itself through the Steam API (a game
//! GameLib launched without Steam that then calls the Steam API shows up in the log too) and is never a
//! claim. `Remove <id> from running list` ends the run.
//!
//! The probe only reads. [`begin`] marks the log's length when the launch spawns, [`SteamLaunchLog::poll`]
//! reads at most [`MAX_READ`] bytes appended after the mark per call, so a line from before the launch can
//! never count and no timestamp is compared. Nothing here logs a line, a launch command or a path (the log
//! carries the user's folders and launch options, T-90.5-35); [`LogEvent`] hands back only the event kind
//! and the app id.

use std::path::{Path, PathBuf};

use crate::ports::Files;

/// The most one [`SteamLaunchLog::poll`] reads (T-90.5-36): a log that grew a lot is drained over
/// several passes.
pub const MAX_READ: u64 = 256 * 1024;
/// The most of an unfinished last line kept between reads; a longer one is dropped.
pub const MAX_PARTIAL: usize = 64 * 1024;

/// Where `gameprocess_log.txt` sits under the home, on macOS.
const LOG_PATH: &str = "Library/Application Support/Steam/logs/gameprocess_log.txt";

/// One event a line of the log names. The id is the text of the line, never parsed to an integer (a
/// non-Steam shortcut's id is 20 digits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogEvent<'a> {
    /// A tracked-process line for the app that carries a launch command: Steam created the process.
    Launched { app_id: &'a str },
    /// `Remove <id> from running list`: the run is over.
    Removed { app_id: &'a str },
}

/// The leading run of ASCII digits and what follows it, `None` when there is none.
fn digits(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// The event one line of `gameprocess_log.txt` names, if any. Everything else (`no longer tracking`,
/// `Client version`, blank and malformed lines, a tracked-process line with no launch command) is `None`.
pub fn parse_line(line: &str) -> Option<LogEvent<'_>> {
    let (_, rest) = line.split_once("] ")?;
    if let Some(after) = rest.strip_prefix("AppID ") {
        let (app_id, after) = digits(after)?;
        let after = after.strip_prefix(" adding PID ")?;
        let (_, after) = digits(after)?;
        let command = after.strip_prefix(" as a tracked process")?;
        return (!command.trim().is_empty()).then_some(LogEvent::Launched { app_id });
    }
    let after = rest.strip_prefix("Remove ")?;
    let (app_id, after) = digits(after)?;
    after
        .strip_prefix(" from running list")
        .map(|_| LogEvent::Removed { app_id })
}

/// What the log has shown about one app since the mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SteamLaunchState {
    /// A Steam launch of the app was seen (stays true once seen).
    pub launched: bool,
    /// The app was launched and Steam has not yet logged its removal from the running list.
    pub running: bool,
}

/// A launch's mark on Steam's game log and what it has read since.
pub struct SteamLaunchLog {
    path: PathBuf,
    /// How far into the file has been consumed.
    offset: u64,
    /// The unfinished last line, as bytes.
    partial: Vec<u8>,
    app_id: String,
    state: SteamLaunchState,
}

/// Marks Steam's game log at the launch's spawn: `Some` on macOS only (other platforms have the
/// RunningAppID poller). The mark is the file's length now, 0 when it does not exist.
pub fn begin(
    files: &dyn Files,
    home: &Path,
    platform: &str,
    app_id: &str,
) -> Option<SteamLaunchLog> {
    if platform != "darwin" {
        return None;
    }
    let path = home.join(LOG_PATH);
    let offset = files.stat(&path).map_or(0, |s| s.len);
    Some(SteamLaunchLog {
        path,
        offset,
        partial: Vec::new(),
        app_id: app_id.to_string(),
        state: SteamLaunchState::default(),
    })
}

impl SteamLaunchLog {
    /// Reads what was appended since the last look (at most [`MAX_READ`] bytes) and returns the state. An
    /// absent file or a read error changes nothing; a file shorter than the consumed offset was replaced,
    /// so it is read from its start.
    pub fn poll(&mut self, files: &dyn Files) -> SteamLaunchState {
        let Some(stat) = files.stat(&self.path) else {
            return self.state;
        };
        if stat.len < self.offset {
            self.offset = 0;
            self.partial.clear();
        }
        let want = (stat.len - self.offset).min(MAX_READ);
        if want == 0 {
            return self.state;
        }
        let Ok(bytes) = files.read_range(&self.path, self.offset, want) else {
            return self.state;
        };
        if bytes.is_empty() {
            return self.state;
        }
        self.offset += bytes.len() as u64;
        self.partial.extend_from_slice(&bytes);
        let mut start = 0usize;
        while let Some(at) = self.partial[start..].iter().position(|b| *b == b'\n') {
            let end = start + at;
            let text = String::from_utf8_lossy(&self.partial[start..end]);
            apply(&mut self.state, &self.app_id, text.trim_end_matches('\r'));
            start = end + 1;
        }
        self.partial.drain(..start);
        if self.partial.len() > MAX_PARTIAL {
            self.partial.clear();
        }
        self.state
    }
}

/// Applies one line's event to the state, for the app the log was begun for only.
fn apply(state: &mut SteamLaunchState, app_id: &str, line: &str) {
    match parse_line(line) {
        Some(LogEvent::Launched { app_id: id }) if id == app_id => {
            state.launched = true;
            state.running = true;
        }
        Some(LogEvent::Removed { app_id: id }) if id == app_id => state.running = false,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tracked_process_line_with_a_launch_command_is_a_launch() {
        let line = "[2026-12-07 21:23:17] AppID 264160 adding PID 38360 as a tracked process \"'/Users/test/Library/Application Support/Steam/steamapps/common/WazHack/WazHack.app'\"";
        assert_eq!(
            parse_line(line),
            Some(LogEvent::Launched { app_id: "264160" })
        );
        let shortcut = "[2026-11-08 15:34:29] AppID 17477521618921062400 adding PID 60059 as a tracked process \"\"/Users/test/shell\" --no-gui\"";
        assert_eq!(
            parse_line(shortcut),
            Some(LogEvent::Launched {
                app_id: "17477521618921062400"
            })
        );
    }

    #[test]
    fn a_tracked_process_line_without_one_is_ignored() {
        // The game attaching through the Steam API (WazHack 2026-12-21 14:15:39): not a claim.
        assert_eq!(
            parse_line("[2026-12-21 14:15:39] AppID 264160 adding PID 72743 as a tracked process"),
            None
        );
        assert_eq!(
            parse_line(
                "[2026-12-21 14:15:39] AppID 264160 adding PID 72743 as a tracked process  "
            ),
            None
        );
        for other in [
            "[2026-12-21 14:15:54] AppID 264160 no longer tracking PID 72743, exit code -1",
            "[2026-10-22 18:57:45] Client version: 1792618285",
            "[2026-10-22 20:08:08] SSGL: InternalUpdateClientGame indicates change to games list",
            "",
            "AppID 264160 adding PID 1 as a tracked process \"x\"",
            "[stamp] AppID adding PID 1 as a tracked process \"x\"",
        ] {
            assert_eq!(parse_line(other), None, "{other}");
        }
    }

    #[test]
    fn a_removed_line_ends_the_run() {
        assert_eq!(
            parse_line("[2026-12-21 14:15:54] Remove 264160 from running list"),
            Some(LogEvent::Removed { app_id: "264160" })
        );
        assert_eq!(
            parse_line("[2026-12-21 14:15:54] Remove from running list"),
            None
        );
    }
}
