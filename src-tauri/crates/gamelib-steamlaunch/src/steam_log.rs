//! Steam's own record of a game it launched, read on macOS by the direct launch's follow (90.5-15,
//! G-90.5-2, D-11) and by the watch of a launch through Steam (quick 261230-v58).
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
//! means Steam created the process and is a claim. One without is the game attaching itself through the
//! Steam API (a game GameLib launched without Steam that then calls the Steam API shows up in the log too)
//! and is NEVER a claim: it sets neither `launched` nor `running`. It is, though, the proof the launch ran
//! when it names the pid GameLib spawned (90.5-20, G-90.5-5, D-12 case (b)): [`SteamLaunchState::attached`]
//! carries that, and the follow reads it to stop owing the offer to play to a launch that worked (a quit
//! the user made). An attach of another pid, or of another app, proves nothing. `Remove <id> from running
//! list` ends the run.
//!
//! The watch reads the same lines by another rule ([`SteamLaunchLog::run_open`]). After a launch through
//! Steam every tracked process of the app is part of that launch, so a line without a launch command opens
//! the run too (the launcher that took over from the first process). It stays no claim for the follow. A follow
//! resumed after a restart of GameLib reads by the watch's rule.
//!
//! The log also hands out the pids its tracked-process lines name ([`SteamLaunchLog::take_new_pids`], quick
//! 261231-fqv), for the record a watch keeps for the next start and for nothing else. The log keeps the pids of
//! processes that have ended, so each is stamped when its line is read, and one that has no stamp then is dropped.
//!
//! The two-signal rule, per platform: the follow's claim is the RunningAppID poller on Windows and Linux,
//! and on macOS (where Mac Steam writes no RunningAppID) this log. A launch command on the tracked-process
//! line is Steam's own launch; none is the game attaching itself. The log evidence is D-11 in
//! `90.5-CONTEXT.md`, which also records why nothing else (a timestamp, a process scan) was used.
//!
//! The probe only reads. [`begin`] marks the log's length, for a direct launch when it spawns, for a
//! launch through Steam before Steam is asked for the game (before the `steam://` URL is opened) and for a game
//! followed again at boot. [`SteamLaunchLog::poll`]
//! reads at most [`MAX_READ`] bytes appended after the mark per call, so a line from before the launch can
//! never count and no timestamp is compared. Nothing here logs a line, a launch command or a path (the log
//! carries the user's folders and launch options, T-90.5-35); [`LogEvent`] hands back only the event kind,
//! the app id and the pid.

use std::path::{Path, PathBuf};

use crate::ports::Files;

/// The most one [`SteamLaunchLog::poll`] reads (T-90.5-36): a log that grew a lot is drained over
/// several passes.
pub const MAX_READ: u64 = 256 * 1024;
/// The most of an unfinished last line kept between reads; a longer one is dropped.
pub const MAX_PARTIAL: usize = 64 * 1024;
/// The most pids of tracked processes that wait for [`SteamLaunchLog::take_new_pids`].
pub const MAX_NEW_PIDS: usize = 64;

/// Where `gameprocess_log.txt` sits under the home, on macOS.
const LOG_PATH: &str = "Library/Application Support/Steam/logs/gameprocess_log.txt";

/// One event a line of the log names. The id is the text of the line, never parsed to an integer (a
/// non-Steam shortcut's id is 20 digits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogEvent<'a> {
    /// A tracked-process line for the app that carries a launch command: Steam created the process. `pid` is
    /// `None` when it does not fit `u32`.
    Launched { app_id: &'a str, pid: Option<u32> },
    /// A tracked-process line for the app with no launch command: the game attached itself through the
    /// Steam API, naming `pid`. Never a claim (D-11); the proof the launch ran when `pid` is the one GameLib
    /// spawned (90.5-20).
    Attached { app_id: &'a str, pid: u32 },
    /// `Remove <id> from running list`: the run is over.
    Removed { app_id: &'a str },
    /// `Client version: <n>`: Steam started a new session. Every run of the earlier one is over, whether
    /// or not Steam logged its removal (a crash, a force quit or a power loss never does, 90.5 WR-04).
    ClientStarted,
}

/// The leading run of ASCII digits and what follows it, `None` when there is none.
fn digits(text: &str) -> Option<(&str, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// The event one line of `gameprocess_log.txt` names, if any. A tracked-process line with a launch command
/// is `Launched`, one without is `Attached` (its pid parsed; one that does not fit `u32` is `None`).
/// `Client version: <n>` is `ClientStarted`. Everything else (`no longer tracking`, blank and malformed
/// lines) is `None`.
pub fn parse_line(line: &str) -> Option<LogEvent<'_>> {
    let (_, rest) = line.split_once("] ")?;
    if rest.starts_with("Client version: ") {
        return Some(LogEvent::ClientStarted);
    }
    if let Some(after) = rest.strip_prefix("AppID ") {
        let (app_id, after) = digits(after)?;
        let after = after.strip_prefix(" adding PID ")?;
        let (pid, after) = digits(after)?;
        let command = after.strip_prefix(" as a tracked process")?;
        if !command.trim().is_empty() {
            return Some(LogEvent::Launched {
                app_id,
                pid: pid.parse().ok(),
            });
        }
        return pid
            .parse::<u32>()
            .ok()
            .map(|pid| LogEvent::Attached { app_id, pid });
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
    /// Steam attached to the process GameLib launched: a no-command line for this app naming the pid given
    /// to [`SteamLaunchLog::set_launch_pid`] (stays true once seen). Evidence the launch ran, never a claim:
    /// `launched` and `running` are untouched by it (90.5-20, D-11).
    pub attached: bool,
}

/// A launch's mark on Steam's game log and what it has read since.
pub struct SteamLaunchLog {
    path: PathBuf,
    /// How far into the file has been consumed.
    offset: u64,
    /// The unfinished last line, as bytes.
    partial: Vec<u8>,
    app_id: String,
    /// The pid GameLib spawned for the launch; `None` until [`SteamLaunchLog::set_launch_pid`].
    launch_pid: Option<u32>,
    state: SteamLaunchState,
    run: RunList,
    /// The pids of the app's tracked-process lines not yet handed out.
    new_pids: Vec<u32>,
}

/// Steam's running list for the app since the mark, as the watch of a launch through Steam reads it
/// (quick 261230-v58). The follow reads [`SteamLaunchState`] instead.
#[derive(Clone, Copy, Debug, Default)]
struct RunList {
    /// Steam lists the app.
    open: bool,
    /// Steam's own launch line opened the latest run and no process has attached to it.
    launched_alone: bool,
}

/// Marks Steam's game log for one launch: `Some` on macOS only (other platforms have the
/// RunningAppID poller). The mark is the file's length now, 0 when it does not exist. A launch through Steam
/// calls this before it opens the `steam://` URL, or Steam's launch line can land before the mark.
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
        launch_pid: None,
        state: SteamLaunchState::default(),
        run: RunList::default(),
        new_pids: Vec::new(),
    })
}

impl SteamLaunchLog {
    /// Tells the probe which pid GameLib spawned, so an attach line naming it counts as `attached`. Set
    /// before the log is next polled (an attach read earlier, with no pid known, is not kept).
    pub fn set_launch_pid(&mut self, pid: u32) {
        self.launch_pid = Some(pid);
    }

    /// Whether Steam has a run of the app open, as of the last [`SteamLaunchLog::poll`]: a tracked-process
    /// line of either shape opened it and nothing has closed it.
    pub fn run_open(&self) -> bool {
        self.run.open
    }

    /// Whether the run that just ended may be handing over to another process: Steam's launch line opened
    /// it, no process attached to it, and `Remove` closed it. As of the last [`SteamLaunchLog::poll`].
    pub fn may_hand_over(&self) -> bool {
        !self.run.open && self.run.launched_alone
    }

    /// The pids of the app's tracked-process lines read since the last call.
    pub fn take_new_pids(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.new_pids)
    }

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
            // A replaced log is a new Steam session's: a run the old one left open is over.
            self.state.running = false;
            self.run = RunList::default();
            self.new_pids.clear();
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
            let line = text.trim_end_matches('\r');
            apply(
                &mut self.state,
                &mut self.run,
                &self.app_id,
                self.launch_pid,
                line,
            );
            collect_pid(&mut self.new_pids, &self.app_id, line);
            start = end + 1;
        }
        self.partial.drain(..start);
        if self.partial.len() > MAX_PARTIAL {
            self.partial.clear();
        }
        self.state
    }
}

/// Applies one line's event to the state and the running list, for the app the log was begun for only.
fn apply(
    state: &mut SteamLaunchState,
    run: &mut RunList,
    app_id: &str,
    launch_pid: Option<u32>,
    line: &str,
) {
    let Some(event) = parse_line(line) else {
        return;
    };
    match event {
        LogEvent::Attached { app_id: id, pid } if id == app_id && launch_pid == Some(pid) => {
            state.attached = true;
        }
        LogEvent::Launched { app_id: id, .. } if id == app_id => {
            state.launched = true;
            state.running = true;
        }
        LogEvent::Removed { app_id: id } if id == app_id => state.running = false,
        LogEvent::ClientStarted => state.running = false,
        _ => {}
    }
    run.apply(app_id, event);
}

/// Keeps the pid of a tracked-process line of the app, for [`SteamLaunchLog::take_new_pids`]. A new Steam session drops
/// the earlier one's.
fn collect_pid(pids: &mut Vec<u32>, app_id: &str, line: &str) {
    let pid = match parse_line(line) {
        Some(LogEvent::Launched {
            app_id: id,
            pid: Some(pid),
        }) if id == app_id => pid,
        Some(LogEvent::Attached { app_id: id, pid }) if id == app_id => pid,
        Some(LogEvent::ClientStarted) => {
            pids.clear();
            return;
        }
        _ => return,
    };
    if pids.len() < MAX_NEW_PIDS && !pids.contains(&pid) {
        pids.push(pid);
    }
}

impl RunList {
    fn apply(&mut self, app_id: &str, event: LogEvent<'_>) {
        match event {
            LogEvent::Launched { app_id: id, .. } if id == app_id => {
                if !self.open {
                    *self = RunList {
                        open: true,
                        launched_alone: true,
                    };
                }
            }
            LogEvent::Attached { app_id: id, .. } if id == app_id => {
                *self = RunList {
                    open: true,
                    launched_alone: false,
                };
            }
            LogEvent::Removed { app_id: id } if id == app_id => self.open = false,
            LogEvent::ClientStarted => *self = RunList::default(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use super::*;
    use crate::ports::FileStat;

    const APP: &str = "264160";
    const HOME: &str = "/Users/test";

    /// The log in memory: `None` is a file that does not exist.
    struct MemFiles {
        path: PathBuf,
        data: Mutex<Option<Vec<u8>>>,
        fail_reads: AtomicBool,
    }

    impl MemFiles {
        fn new(initial: Option<&[u8]>) -> MemFiles {
            MemFiles {
                path: Path::new(HOME).join(LOG_PATH),
                data: Mutex::new(initial.map(<[u8]>::to_vec)),
                fail_reads: AtomicBool::new(false),
            }
        }

        fn append(&self, bytes: &[u8]) {
            self.data
                .lock()
                .unwrap()
                .get_or_insert_with(Vec::new)
                .extend_from_slice(bytes);
        }

        fn replace(&self, bytes: Option<&[u8]>) {
            *self.data.lock().unwrap() = bytes.map(<[u8]>::to_vec);
        }
    }

    impl Files for MemFiles {
        fn stat(&self, path: &Path) -> Option<FileStat> {
            if path != self.path {
                return None;
            }
            let data = self.data.lock().unwrap();
            data.as_ref().map(|d| FileStat {
                is_file: true,
                is_dir: false,
                len: d.len() as u64,
                mtime_ms: Some(1),
            })
        }
        fn read(&self, _path: &Path, _max_len: u64) -> Result<Vec<u8>, String> {
            Err("mem:read".to_string())
        }
        fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
            if path != self.path || self.fail_reads.load(Ordering::SeqCst) {
                return Err("mem:read".to_string());
            }
            let data = self.data.lock().unwrap();
            let d = data.as_ref().ok_or_else(|| "mem:missing".to_string())?;
            let from = usize::try_from(offset).unwrap_or(usize::MAX).min(d.len());
            let to = from
                .saturating_add(usize::try_from(len).unwrap_or(usize::MAX))
                .min(d.len());
            Ok(d[from..to].to_vec())
        }
        fn list_dir(&self, _path: &Path, _max_entries: usize) -> Result<Vec<String>, String> {
            Err("mem:list".to_string())
        }
    }

    fn launch_line(app_id: &str) -> String {
        format!("[2026-12-07 21:23:17] AppID {app_id} adding PID 38360 as a tracked process \"'/Users/test/Steam/Game.app'\"\n")
    }

    fn remove_line(app_id: &str) -> String {
        format!("[2026-12-07 21:23:56] Remove {app_id} from running list\n")
    }

    /// A stamped tracked-process line with no launch command: the game attaching through the Steam API.
    fn attach_line(app_id: &str, pid: u32) -> String {
        format!("[2026-12-21 19:34:23] AppID {app_id} adding PID {pid} as a tracked process\n")
    }

    fn begun(files: &MemFiles, app_id: &str) -> SteamLaunchLog {
        begin(files, Path::new(HOME), "darwin", app_id).expect("darwin arms the probe")
    }

    const RUNNING: SteamLaunchState = SteamLaunchState {
        launched: true,
        running: true,
        attached: false,
    };
    const REMOVED: SteamLaunchState = SteamLaunchState {
        launched: true,
        running: false,
        attached: false,
    };

    const ATTACHED: SteamLaunchState = SteamLaunchState {
        launched: false,
        running: false,
        attached: true,
    };

    /// Lines of `p` padding up to exactly `target` bytes.
    fn filler(target: usize) -> String {
        let mut out = String::new();
        while out.len() < target {
            let room = target - out.len();
            out.push_str(&"p".repeat(40.min(room - 1)));
            out.push('\n');
        }
        out
    }

    #[test]
    fn a_tracked_process_line_with_a_launch_command_is_a_launch() {
        let line = "[2026-12-07 21:23:17] AppID 264160 adding PID 38360 as a tracked process \"'/Users/test/Library/Application Support/Steam/steamapps/common/WazHack/WazHack.app'\"";
        assert_eq!(
            parse_line(line),
            Some(LogEvent::Launched {
                app_id: "264160",
                pid: Some(38_360)
            })
        );
        let shortcut = "[2026-11-08 15:34:29] AppID 17477521618921062400 adding PID 60059 as a tracked process \"\"/Users/test/shell\" --no-gui\"";
        assert_eq!(
            parse_line(shortcut),
            Some(LogEvent::Launched {
                app_id: "17477521618921062400",
                pid: Some(60_059)
            })
        );
    }

    #[test]
    fn a_tracked_process_line_without_a_launch_command_is_an_attach() {
        // The game attaching through the Steam API (WazHack 2026-12-21 14:15:39): never a claim, but an
        // event of its own (90.5-20).
        let attached = Some(LogEvent::Attached {
            app_id: "264160",
            pid: 72743,
        });
        assert_eq!(
            parse_line("[2026-12-21 14:15:39] AppID 264160 adding PID 72743 as a tracked process"),
            attached
        );
        assert_eq!(
            parse_line(
                "[2026-12-21 14:15:39] AppID 264160 adding PID 72743 as a tracked process  "
            ),
            attached
        );
        assert_eq!(
            parse_line(
                "[2026-12-21 14:15:39] AppID 264160 adding PID 99999999999 as a tracked process"
            ),
            None,
            "a pid that does not fit u32 is nothing"
        );
        for other in [
            "[2026-12-21 14:15:54] AppID 264160 no longer tracking PID 72743, exit code -1",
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

    #[test]
    fn a_line_split_across_two_polls_is_applied_once_whole() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        let whole = launch_line(APP);
        let (first, second) = whole.split_at(whole.len() / 2);
        files.append(first.as_bytes());
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        files.append(second.as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.append(remove_line(APP).as_bytes());
        assert_eq!(log.poll(&files), REMOVED);
        assert_eq!(log.poll(&files), REMOVED, "nothing new, nothing changes");
    }

    #[test]
    fn a_new_steam_session_ends_a_run_the_log_left_open() {
        assert_eq!(
            parse_line("[2026-10-23 17:17:53] Client version: 1792618285"),
            Some(LogEvent::ClientStarted)
        );
        let files = MemFiles::new(None);
        let mut log = begun(&files, APP);
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.append(b"[2026-10-23 17:17:53] Client version: 1792618285\n");
        assert_eq!(log.poll(&files), REMOVED, "launched stays, running ends");
    }

    #[test]
    fn a_replaced_log_ends_a_run_the_old_one_left_open() {
        let files = MemFiles::new(None);
        let mut log = begun(&files, APP);
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.replace(Some(b"x\n"));
        assert_eq!(log.poll(&files), REMOVED);
    }

    #[test]
    fn a_replaced_log_is_read_again_from_the_start() {
        let old = filler(600);
        let files = MemFiles::new(Some(old.as_bytes()));
        let mut log = begun(&files, APP);
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        let fresh = launch_line(APP);
        assert!(fresh.len() < old.len());
        files.replace(Some(fresh.as_bytes()));
        assert_eq!(log.poll(&files), RUNNING);
    }

    #[test]
    fn a_log_that_appears_after_the_mark_is_read_from_the_start() {
        let files = MemFiles::new(None);
        let mut log = begun(&files, APP);
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        files.replace(Some(launch_line(APP).as_bytes()));
        assert_eq!(log.poll(&files), RUNNING);
    }

    #[test]
    fn an_unreadable_log_keeps_the_state() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.append(remove_line(APP).as_bytes());
        files.fail_reads.store(true, Ordering::SeqCst);
        assert_eq!(log.poll(&files), RUNNING, "a failed read changes nothing");
        files.replace(None);
        assert_eq!(log.poll(&files), RUNNING, "a missing file changes nothing");
        files.replace(Some(
            format!("{}{}", launch_line(APP), remove_line(APP)).as_bytes(),
        ));
        files.fail_reads.store(false, Ordering::SeqCst);
        assert_eq!(log.poll(&files), REMOVED, "the next good read catches up");
    }

    #[test]
    fn a_log_longer_than_one_read_is_caught_up_over_several_polls() {
        let max = usize::try_from(MAX_READ).unwrap();
        // The launch line starts 10 bytes before the first read ends, so it straddles the cut.
        let mut text = filler(max - 10);
        text.push_str(&launch_line(APP));
        text.push_str(&filler(2 * max));
        text.push_str(&remove_line(APP));
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        files.append(text.as_bytes());
        assert_eq!(log.poll(&files), SteamLaunchState::default(), "first read");
        assert_eq!(
            log.poll(&files),
            RUNNING,
            "second read completes the cut line"
        );
        let mut polls = 2;
        while log.poll(&files) != REMOVED {
            polls += 1;
            assert!(polls < 10, "the removal was never reached");
        }
        assert!(polls >= 3, "the removal needed more than one more read");
    }

    #[test]
    fn a_line_past_the_partial_cap_is_dropped_and_the_next_line_still_counts() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        files.append("z".repeat(MAX_PARTIAL + 10).as_bytes());
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        assert!(log.partial.is_empty(), "the oversized fragment was dropped");
        files.append(format!("zz\n{}", launch_line(APP)).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
    }

    #[test]
    fn a_carriage_return_and_bad_utf8_do_not_lose_the_next_line() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        let mut bytes = b"\xff\xfe not text \x80\r\n".to_vec();
        bytes.extend_from_slice(launch_line(APP).trim_end().as_bytes());
        bytes.extend_from_slice(b"\r\n");
        files.append(&bytes);
        assert_eq!(log.poll(&files), RUNNING);
        files.append(remove_line(APP).trim_end().as_bytes());
        files.append(b"\r\n");
        assert_eq!(log.poll(&files), REMOVED);
    }

    #[test]
    fn a_shortcut_app_id_is_compared_as_text() {
        let shortcut = "17477521618921062400";
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, shortcut);
        files.append(launch_line("17477521618921062401").as_bytes());
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        files.append(launch_line(shortcut).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.append(remove_line(shortcut).as_bytes());
        assert_eq!(log.poll(&files), REMOVED);
    }

    #[test]
    fn another_apps_lines_are_ignored() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        for other in ["26416", "2641600", "1"] {
            files.append(launch_line(other).as_bytes());
            files.append(remove_line(other).as_bytes());
        }
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        files.append(launch_line(APP).as_bytes());
        files.append(remove_line("26416").as_bytes());
        assert_eq!(
            log.poll(&files),
            RUNNING,
            "another app's removal ends nothing"
        );
    }

    #[test]
    fn a_second_launch_after_the_removal_runs_again() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        files.append(remove_line(APP).as_bytes());
        assert_eq!(log.poll(&files), REMOVED);
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
    }

    #[test]
    fn an_attach_to_the_launched_pid_is_seen_and_is_never_a_claim() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        log.set_launch_pid(38360);
        files.append(attach_line(APP, 38360).as_bytes());
        assert_eq!(
            log.poll(&files),
            ATTACHED,
            "seen, and neither launched nor running"
        );
        files.append(remove_line(APP).as_bytes());
        assert_eq!(log.poll(&files), ATTACHED, "the removal does not unsee it");
        files.append(launch_line(APP).as_bytes());
        assert_eq!(
            log.poll(&files),
            SteamLaunchState {
                launched: true,
                running: true,
                attached: true
            },
            "a later command-bearing launch adds launched and running on top"
        );
    }

    #[test]
    fn an_attach_of_another_pid_or_app_or_before_the_pid_is_set_is_not_seen() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        files.append(attach_line(APP, 38360).as_bytes());
        assert_eq!(
            log.poll(&files),
            SteamLaunchState::default(),
            "no pid set yet: not kept"
        );
        log.set_launch_pid(38360);
        files.append(attach_line(APP, 38361).as_bytes());
        files.append(attach_line("26416", 38360).as_bytes());
        assert_eq!(
            log.poll(&files),
            SteamLaunchState::default(),
            "another pid and another app prove nothing"
        );
        files.append(attach_line(APP, 38360).as_bytes());
        assert_eq!(log.poll(&files), ATTACHED);
    }

    #[test]
    fn begin_arms_only_on_darwin() {
        let files = MemFiles::new(Some(b""));
        for platform in ["linux", "win32", "", "Darwin"] {
            assert!(
                begin(&files, Path::new(HOME), platform, APP).is_none(),
                "{platform:?}"
            );
        }
        assert!(begin(&files, Path::new(HOME), "darwin", APP).is_some());
    }

    #[test]
    fn begin_marks_the_log_length_now() {
        let before = format!("{}{}", filler(300), launch_line(APP));
        let files = MemFiles::new(Some(before.as_bytes()));
        let mut log = begun(&files, APP);
        assert_eq!(log.offset, before.len() as u64);
        assert_eq!(
            log.poll(&files),
            SteamLaunchState::default(),
            "a launch from before the mark never counts"
        );
        files.append(launch_line(APP).as_bytes());
        assert_eq!(log.poll(&files), RUNNING);
        let absent = MemFiles::new(None);
        assert_eq!(begun(&absent, APP).offset, 0, "no file marks 0");
    }

    #[test]
    fn the_probe_reads_a_real_log_that_grows() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(LOG_PATH);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, launch_line(APP)).unwrap();
        // Armed on every host OS: the platform is a parameter, the files are the production port.
        let files = crate::prod::StdFiles;
        let mut log = begin(&files, home.path(), "darwin", APP).expect("armed");
        assert_eq!(log.poll(&files), SteamLaunchState::default());
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(launch_line("1").as_bytes()).unwrap();
        file.write_all(launch_line(APP).as_bytes()).unwrap();
        file.flush().unwrap();
        assert_eq!(log.poll(&files), RUNNING);
        file.write_all(remove_line(APP).as_bytes()).unwrap();
        file.flush().unwrap();
        assert_eq!(log.poll(&files), REMOVED);
    }

    /// Appends one line, polls, and answers `(run_open, may_hand_over)`.
    fn after(files: &MemFiles, log: &mut SteamLaunchLog, line: &str) -> (bool, bool) {
        files.append(line.as_bytes());
        log.poll(files);
        (log.run_open(), log.may_hand_over())
    }

    const NEW_SESSION: &str = "[2026-10-23 17:17:53] Client version: 1792618285\n";
    const OPEN: (bool, bool) = (true, false);
    const CLOSED: (bool, bool) = (false, false);
    const HANDING_OVER: (bool, bool) = (false, true);

    #[test]
    fn either_tracked_process_line_opens_the_run() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        assert!(!log.run_open());
        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);

        // No launch pid is set, so the follow's state sees nothing; the run is open all the same.
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        assert_eq!(after(&files, &mut log, &attach_line(APP, 67868)), OPEN);
        assert_eq!(log.poll(&files), SteamLaunchState::default());
    }

    #[test]
    fn a_removal_a_new_session_or_a_replaced_log_closes_the_run() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        assert_eq!(after(&files, &mut log, &launch_line("26416")), CLOSED);
        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, &attach_line("26416", 1)), OPEN);
        assert_eq!(after(&files, &mut log, &remove_line("26416")), OPEN);
        assert!(!after(&files, &mut log, &remove_line(APP)).0);
        assert!(
            after(&files, &mut log, &attach_line(APP, 2)).0,
            "open again"
        );
        assert_eq!(after(&files, &mut log, NEW_SESSION), CLOSED);
        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        files.replace(Some(b"x\n"));
        log.poll(&files);
        assert!(!log.run_open());
    }

    #[test]
    fn only_a_run_steam_launched_and_nothing_attached_to_may_be_handing_over() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, APP);
        assert_eq!(
            after(&files, &mut log, &remove_line(APP)),
            CLOSED,
            "a stale removal"
        );
        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, &remove_line(APP)), HANDING_OVER);
        assert_eq!(after(&files, &mut log, &attach_line(APP, 2)), OPEN);
        assert_eq!(after(&files, &mut log, &remove_line(APP)), CLOSED);

        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, &attach_line(APP, 2)), OPEN);
        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(
            after(&files, &mut log, &remove_line(APP)),
            CLOSED,
            "a second launch line on an open run does not undo the attach"
        );

        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, NEW_SESSION), CLOSED);

        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, &remove_line(APP)), HANDING_OVER);
        assert_eq!(after(&files, &mut log, NEW_SESSION), CLOSED);

        assert_eq!(after(&files, &mut log, &launch_line(APP)), OPEN);
        assert_eq!(after(&files, &mut log, &remove_line(APP)), HANDING_OVER);
        files.replace(Some(b"x\n"));
        log.poll(&files);
        assert!(!log.may_hand_over());
    }

    /// Quick 261231-fqv: the pids of both line shapes, each handed out once; another Steam session's are dropped.
    #[test]
    fn the_pids_of_the_tracked_lines_are_handed_out_once() {
        let files = MemFiles::new(Some(b""));
        let mut log = begun(&files, "264160");
        files.append(launch_line("264160").as_bytes());
        files.append(attach_line("264160", 82).as_bytes());
        files.append(attach_line("264160", 82).as_bytes());
        files.append(attach_line("999", 83).as_bytes());
        log.poll(&files);
        assert_eq!(log.take_new_pids(), [38_360, 82]);
        assert_eq!(log.take_new_pids(), Vec::<u32>::new());

        files.append(attach_line("264160", 84).as_bytes());
        files.append(b"[2026-12-07 22:00:00] Client version: 1\n");
        files.append(attach_line("264160", 85).as_bytes());
        log.poll(&files);
        assert_eq!(log.take_new_pids(), [85]);

        for pid in 100..200 {
            files.append(attach_line("264160", pid).as_bytes());
        }
        log.poll(&files);
        assert_eq!(log.take_new_pids().len(), 64);
    }
}
