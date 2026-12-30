//! The bottled monitor's waiting-for-Steam state, in Rust (96.3-06, STM-04; the TypeScript is `bottleLaunchSignals.ts`
//! and the waiting block of `runPollLoop` in `bottleProcessMonitor.ts`, D-51-16).
//!
//! A bottled Play hands the game to the Windows Steam client in the shared bottle. When that client is blocked the game's
//! process never appears, and the player sees only `launching`. After [`WAITING_FOR_STEAM_GRACE_MS`] with no match the
//! monitor reads the bottle's own Steam logs and names the one of three causes they show ([`WaitingCause`]), re-checking at
//! most every [`WAITING_RECHECK_MS`]. The classifier ([`classify`]) is pure: log tails in, a cause out.
//!
//! **Bounded reads (T-96.3-15).** [`read_tail`] reads at most [`MAX_TAIL_BYTES`] from the END of a file, answers an empty
//! string for a file that is missing, is not a regular file or cannot be read, and is never a whole-file read. The monitor
//! runs it on a blocking thread, never on the poll's runtime worker.
//!
//! **The cutoff.** A line counts only when its `[YYYY-MM-DD HH:MM:SS]` stamp, read as LOCAL time, is at or after
//! `launch_started_ms - 5000` (the slack absorbs the tick between the launch and the Steam client's own line: a line
//! exactly 5,000 ms before counts, one ms earlier does not). The local-time offset is a port ([`LocalZone`]) because the
//! stamp carries no zone. The login state is the exception: the LAST `SetLoginState:` of the login log decides with no
//! cutoff (the TypeScript's known limit).
//!
//! **Order.** `other-session` beats `self-update` beats `login`. The appId is matched as plain text, never built into a
//! pattern (T-96.3-16).
//!
//! Secret hygiene (T-28-04): nothing here logs a path or a log line; the one log line names an appId and a cause word.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::drm::trace::open_regular_nofollow;

/// No "Waiting for Steam" state before this much time with no matched game process (`WAITING_FOR_STEAM_GRACE_MS`). LD-4
/// forbids a deadline on the first match; this only says when the waiting state may first appear.
pub const WAITING_FOR_STEAM_GRACE_MS: u64 = 20_000;

/// Once the grace has passed with no match, the logs are re-read and re-classified at most this often
/// (`WAITING_RECHECK_MS`).
pub const WAITING_RECHECK_MS: u64 = 15_000;

/// The most one log read takes from the end of a file (`DEFAULT_MAX_TAIL_BYTES`, T-51-18).
pub const MAX_TAIL_BYTES: u64 = 65_536;

/// How far before the launch a log line may be stamped and still count.
pub(super) const CUTOFF_SLACK_MS: i64 = 5_000;

/// The channel of the waiting frame.
pub const WAITING_CHANNEL: &str = "steamBottleLaunchWaiting";

/// Which of the three measured causes the bottle's logs show (`SteamBottleLaunchWaitingCause`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitingCause {
    /// Windows Steam is updating itself (`bootstrap_log.txt`).
    SelfUpdate,
    /// Steam waits for the player to answer "kick the other session" (`console_log.txt`).
    OtherSession,
    /// Steam is at its sign-in screen, or its logon failed (`steamui_login.txt`, `console_log.txt`).
    Login,
}

impl WaitingCause {
    /// The TypeScript word of the cause, as the frame carries it.
    pub fn as_str(self) -> &'static str {
        match self {
            WaitingCause::SelfUpdate => "self-update",
            WaitingCause::OtherSession => "other-session",
            WaitingCause::Login => "login",
        }
    }
}

/// The local-time offset of a wall-clock stamp, in seconds east of UTC, for a Unix time (what `localtime_r` answers as
/// `tm_gmtoff`). The shell fills it; the default is UTC.
pub trait LocalZone: Send + Sync + 'static {
    /// The offset in seconds east of UTC at `unix_secs`.
    fn offset_secs(&self, unix_secs: i64) -> i64;
}

/// The zone of a context nobody filled: UTC.
pub(crate) struct NoLocalZone;

impl LocalZone for NoLocalZone {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// What a monitor needs to run the waiting check: when the launch started and which zone the log stamps are in. `None`
/// on a monitor of a bridged session, which never reads a log.
#[derive(Clone)]
pub struct WaitingSpec {
    /// When the launch started, in Unix milliseconds (the TypeScript's `Date.now()` at the monitor's start).
    pub launch_started_ms: i64,
    /// The zone the Steam client's log stamps are written in.
    pub zone: std::sync::Arc<dyn LocalZone>,
}

/// The three Steam logs of the bottle, joined from the bottle's directory.
pub struct LogPaths {
    pub bootstrap: PathBuf,
    pub console: PathBuf,
    pub login: PathBuf,
}

/// The three logs under `bottle_dir/drive_c/Program Files (x86)/Steam/logs` (`bottledSteamLogPaths`): the
/// `Program Files (x86)` root only, as the TypeScript. A missing file reads as empty.
pub fn log_paths(bottle_dir: &Path) -> LogPaths {
    let logs = bottle_dir
        .join("drive_c")
        .join("Program Files (x86)")
        .join("Steam")
        .join("logs");
    LogPaths {
        bootstrap: logs.join("bootstrap_log.txt"),
        console: logs.join("console_log.txt"),
        login: logs.join("steamui_login.txt"),
    }
}

/// At most `max` bytes from the END of the file at `path` (`readBoundedTail`), as text (invalid UTF-8 becomes U+FFFD, as
/// Node's `toString('utf8')`). An empty string for a file that is missing, is a link, is not a regular file, or fails at any
/// step: an unreadable log is "no signal", never an error.
///
/// The file is opened once, `O_NONBLOCK|O_NOFOLLOW`, and checked on the opened descriptor ([`open_regular_nofollow`]): a FIFO
/// swapped in for the log can never block the open (the attach watch's read is on a blocking thread the quit cannot join) and
/// there is no window between a check by name and the open (97.2 IN-04).
pub fn read_tail(path: &Path, max: u64) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = open_regular_nofollow(path)?;
        let size = file.metadata()?.len();
        let start = size.saturating_sub(max);
        let length = size - start;
        if length == 0 {
            return Ok(Vec::new());
        }
        file.seek(SeekFrom::Start(start))?;
        let mut buffer = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
        // `take` keeps the read at the length measured, even if the file grows while it is read.
        file.take(length).read_to_end(&mut buffer)?;
        Ok(buffer)
    };
    match read() {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

/// The days from 1970-01-01 to the civil date (the proleptic Gregorian calendar).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// One `[YYYY-MM-DD HH:MM:SS]`-prefixed line (`parseTimestampedLine`): the stamp as Unix milliseconds, read as the wall
/// time `offset_secs` east of UTC (`0`: the stamp is UTC), and the text after the prefix. A trailing `\r` is dropped. `None`
/// for a line with no such prefix, or whose date or time is out of range (the TypeScript's `Date` would have rolled it
/// over; a Steam log never writes one).
pub fn parse_stamped(line: &str, offset_secs: i64) -> Option<(i64, &str)> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let bytes = line.as_bytes();
    // `[` + 4-2-2 digits, a space, 2:2:2 digits, `]`: 21 bytes, all ASCII.
    const SHAPE: &[u8; 21] = b"[dddd-dd-dd dd:dd:dd]";
    if bytes.len() < SHAPE.len() {
        return None;
    }
    for (b, want) in bytes.iter().zip(SHAPE) {
        let ok = if *want == b'd' {
            b.is_ascii_digit()
        } else {
            b == want
        };
        if !ok {
            return None;
        }
    }
    let num = |from: usize, to: usize| -> i64 {
        bytes[from..to]
            .iter()
            .fold(0i64, |n, d| n * 10 + i64::from(d - b'0'))
    };
    let (year, month, day) = (num(1, 5), num(6, 8), num(9, 11));
    let (hour, minute, second) = (num(12, 14), num(15, 17), num(18, 20));
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    if second > 59 {
        return None;
    }
    let secs = days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(((secs - offset_secs) * 1_000, &line[SHAPE.len()..]))
}

/// The three log tails a classification reads.
pub struct LogTails {
    pub bootstrap: String,
    pub console: String,
    pub login: String,
}

/// The stamp of `line` as Unix milliseconds in the zone, `None` for a line with no stamp. The offset is looked up at the
/// wall time read as UTC and once more at the instant that gives, so a stamp near a daylight-saving change is not an
/// hour out.
pub(crate) fn stamped_ms<'a>(line: &'a str, zone: &dyn LocalZone) -> Option<(i64, &'a str)> {
    let (wall_ms, rest) = parse_stamped(line, 0)?;
    let first = zone.offset_secs(wall_ms / 1_000);
    let offset = zone.offset_secs(wall_ms / 1_000 - first);
    Some((wall_ms - offset * 1_000, rest))
}

/// The text of every stamped line of `tail` at or after `cutoff_ms`. An unstamped line never counts.
pub(super) fn lines_at_or_after<'a>(
    tail: &'a str,
    cutoff_ms: i64,
    zone: &dyn LocalZone,
) -> Vec<&'a str> {
    tail.split('\n')
        .filter_map(|line| stamped_ms(line, zone))
        .filter(|(ms, _)| *ms >= cutoff_ms)
        .map(|(_, rest)| rest)
        .collect()
}

const OTHER_SESSION_TAIL: &str = "LaunchApp waiting for user response to KickingOtherSession";

/// `GameAction [AppID <app_id>,<anything but ]>] : LaunchApp waiting for user response to KickingOtherSession` anywhere in
/// `text`, with the appId matched as plain text (no pattern is built from it).
fn is_other_session_line(text: &str, app_id: &str) -> bool {
    let head = format!("GameAction [AppID {app_id},");
    text.match_indices(&head).any(|(at, _)| {
        let after = &text[at + head.len()..];
        let Some(close) = after.find(']') else {
            return false;
        };
        let rest = after[close + 1..].trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            return false;
        };
        rest.trim_start().starts_with(OTHER_SESSION_TAIL)
    })
}

/// The state word of the LAST `SetLoginState: <word>` of `tail`, `None` with none.
pub(super) fn latest_login_state(tail: &str) -> Option<&str> {
    const KEY: &str = "SetLoginState: ";
    let mut latest = None;
    let mut consumed = 0usize;
    for (at, _) in tail.match_indices(KEY) {
        if at < consumed {
            continue;
        }
        let start = at + KEY.len();
        let word_len = tail[start..]
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if word_len == 0 {
            continue;
        }
        consumed = start + word_len;
        latest = Some(&tail[start..start + word_len]);
    }
    latest
}

/// Which, if any, of the three causes the bottle's log tails show for THIS launch (`classifyBottledSteamBlock`).
///
/// A line counts only at or after `launch_started_ms - 5000`. Precedence: other-session, then self-update, then login.
pub fn classify(
    tails: &LogTails,
    app_id: &str,
    launch_started_ms: i64,
    zone: &dyn LocalZone,
) -> Option<WaitingCause> {
    let cutoff = launch_started_ms - CUTOFF_SLACK_MS;
    let console = lines_at_or_after(&tails.console, cutoff, zone);
    let bootstrap = lines_at_or_after(&tails.bootstrap, cutoff, zone);

    if console
        .iter()
        .any(|text| is_other_session_line(text, app_id))
    {
        return Some(WaitingCause::OtherSession);
    }
    if bootstrap
        .iter()
        .any(|text| text.contains("Installing update...") || text.contains("Downloading update"))
    {
        return Some(WaitingCause::SelfUpdate);
    }
    if latest_login_state(&tails.login) == Some("WaitingForCredentials") {
        return Some(WaitingCause::Login);
    }
    if console
        .iter()
        .any(|text| text.contains("LogonFailure") && !text.contains("LogonFailure No Connection"))
    {
        return Some(WaitingCause::Login);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Utc;

    impl LocalZone for Utc {
        fn offset_secs(&self, _unix_secs: i64) -> i64 {
            0
        }
    }

    /// A fixed zone: `secs` east of UTC.
    struct Fixed(i64);

    impl LocalZone for Fixed {
        fn offset_secs(&self, _unix_secs: i64) -> i64 {
            self.0
        }
    }

    /// 2026-11-29 12:00:00 UTC, the golden harness's pinned launch time.
    const LAUNCH: i64 = 1_795_953_600_000;

    fn tails(bootstrap: &str, console: &str, login: &str) -> LogTails {
        LogTails {
            bootstrap: bootstrap.to_string(),
            console: console.to_string(),
            login: login.to_string(),
        }
    }

    fn kicking(stamp: &str, app: &str) -> String {
        format!(
            "[{stamp}] GameAction [AppID {app}, ActionID 1] : LaunchApp waiting for user response to KickingOtherSession \"Game\"\n"
        )
    }

    #[test]
    fn the_constants_are_the_typescript_ones() {
        assert_eq!(WAITING_FOR_STEAM_GRACE_MS, 20_000);
        assert_eq!(WAITING_RECHECK_MS, 15_000);
        assert_eq!(MAX_TAIL_BYTES, 65_536);
        assert_eq!(WaitingCause::SelfUpdate.as_str(), "self-update");
        assert_eq!(WaitingCause::OtherSession.as_str(), "other-session");
        assert_eq!(WaitingCause::Login.as_str(), "login");
    }

    #[test]
    fn the_log_paths_are_the_three_files_under_the_x86_steam_logs_directory() {
        let paths = log_paths(Path::new("/b/GameLibSteam"));
        let logs = "/b/GameLibSteam/drive_c/Program Files (x86)/Steam/logs";
        assert_eq!(paths.bootstrap, Path::new(logs).join("bootstrap_log.txt"));
        assert_eq!(paths.console, Path::new(logs).join("console_log.txt"));
        assert_eq!(paths.login, Path::new(logs).join("steamui_login.txt"));
    }

    #[test]
    fn a_stamped_line_parses_as_the_wall_time_at_the_given_offset() {
        let (ms, rest) = parse_stamped("[2026-12-11 10:00:00] x", 0).expect("stamped");
        assert_eq!(ms, 1_796_983_200_000);
        assert_eq!(rest, " x");
        // 10:00 at UTC+1 is 09:00 UTC.
        assert_eq!(
            parse_stamped("[2026-12-11 10:00:00] x", 3_600).map(|(ms, _)| ms),
            Some(1_796_983_200_000 - 3_600_000)
        );
        // A trailing carriage return is dropped from the rest.
        assert_eq!(
            parse_stamped("[2026-12-11 10:00:00] x\r", 0).map(|(_, rest)| rest),
            Some(" x")
        );
        // The epoch and a leap day.
        assert_eq!(parse_stamped("[1970-01-01 00:00:00]", 0), Some((0, "")));
        assert_eq!(
            parse_stamped("[2024-02-29 00:00:00]", 0).map(|(ms, _)| ms),
            Some(1_709_164_800_000)
        );
    }

    #[test]
    fn a_line_with_no_stamp_or_an_impossible_one_does_not_parse() {
        for line in [
            "",
            "no stamp",
            "[2026-12-11 10:00:00",
            "[2026-12-11T10:00:00] x",
            " [2026-12-11 10:00:00] x",
            "[2026-13-11 10:00:00] x",
            "[2026-12-32 10:00:00] x",
            "[2026-12-11 24:00:00] x",
            "[2026-12-11 10:60:00] x",
            "[2026-12-11 10:00:60] x",
            "[2026-12-11 1a:00:00] x",
        ] {
            assert_eq!(parse_stamped(line, 0), None, "{line:?}");
        }
    }

    #[test]
    fn other_session_wins_over_self_update_which_wins_over_login() {
        let kick = kicking("2026-11-29 12:00:00", "200510");
        let update = "[2026-11-29 12:00:00] Installing update...\n";
        let state = "[2026-11-29 12:00:00] SetLoginState: WaitingForCredentials\n";
        let zone = Utc;
        assert_eq!(
            classify(&tails(update, &kick, state), "200510", LAUNCH, &zone),
            Some(WaitingCause::OtherSession)
        );
        assert_eq!(
            classify(&tails(update, "", state), "200510", LAUNCH, &zone),
            Some(WaitingCause::SelfUpdate)
        );
        assert_eq!(
            classify(&tails("", "", state), "200510", LAUNCH, &zone),
            Some(WaitingCause::Login)
        );
        assert_eq!(classify(&tails("", "", ""), "200510", LAUNCH, &zone), None);
    }

    #[test]
    fn an_other_session_line_for_another_app_is_ignored_and_the_app_id_is_plain_text() {
        let zone = Utc;
        let other = kicking("2026-11-29 12:00:00", "200511");
        assert_eq!(
            classify(&tails("", &other, ""), "200510", LAUNCH, &zone),
            None
        );
        // A prefix of the appId is not the appId (the comma is part of the match).
        let longer = kicking("2026-11-29 12:00:00", "2005101");
        assert_eq!(
            classify(&tails("", &longer, ""), "200510", LAUNCH, &zone),
            None
        );
        // Pattern characters in an appId mean nothing: a dot is not "any character".
        let dotted = kicking("2026-11-29 12:00:00", "2005x0");
        assert_eq!(
            classify(&tails("", &dotted, ""), "2005.0", LAUNCH, &zone),
            None
        );
    }

    #[test]
    fn verifying_installation_never_counts_as_an_update() {
        let boot = "[2026-11-29 12:00:00] Verifying installation...\n[2026-11-29 12:00:01] Verification complete\n";
        assert_eq!(classify(&tails(boot, "", ""), "200510", LAUNCH, &Utc), None);
        for line in ["Downloading update (3 of 9 KB)...", "Installing update..."] {
            let boot = format!("[2026-11-29 12:00:00] {line}\n");
            assert_eq!(
                classify(&tails(&boot, "", ""), "200510", LAUNCH, &Utc),
                Some(WaitingCause::SelfUpdate),
                "{line}"
            );
        }
    }

    #[test]
    fn a_logon_failure_is_a_login_cause_unless_it_is_no_connection() {
        let failure = "[2026-11-29 12:00:00] LogonFailure Invalid Password\n";
        assert_eq!(
            classify(&tails("", failure, ""), "200510", LAUNCH, &Utc),
            Some(WaitingCause::Login)
        );
        let no_connection = "[2026-11-29 12:00:00] LogonFailure No Connection\n";
        assert_eq!(
            classify(&tails("", no_connection, ""), "200510", LAUNCH, &Utc),
            None
        );
    }

    #[test]
    fn the_latest_login_state_decides_with_no_cutoff() {
        // A stamp years before the launch still counts: the login rule has no cutoff.
        let old = "[2001-01-01 00:00:00] SetLoginState: WaitingForCredentials\n";
        assert_eq!(
            classify(&tails("", "", old), "200510", LAUNCH, &Utc),
            Some(WaitingCause::Login)
        );
        // A later state that is not the sign-in screen overrides it.
        let later = format!("{old}[2001-01-01 00:00:05] SetLoginState: LoggedIn\n");
        assert_eq!(
            classify(&tails("", "", &later), "200510", LAUNCH, &Utc),
            None
        );
        assert_eq!(
            latest_login_state("SetLoginState: A_1 SetLoginState: B"),
            Some("B")
        );
        // A state word that is itself the key text consumes it (the TypeScript's global match did not overlap).
        assert_eq!(
            latest_login_state("SetLoginState: SetLoginState: X"),
            Some("SetLoginState")
        );
        assert_eq!(latest_login_state("SetLoginState: "), None);
    }

    #[test]
    fn a_line_exactly_five_seconds_before_the_launch_counts_and_one_ms_earlier_does_not() {
        let at = "[2026-11-29 11:59:55] Installing update...\n";
        let before = "[2026-11-29 11:59:54] Installing update...\n";
        assert_eq!(
            classify(&tails(at, "", ""), "200510", LAUNCH, &Utc),
            Some(WaitingCause::SelfUpdate)
        );
        assert_eq!(
            classify(&tails(before, "", ""), "200510", LAUNCH, &Utc),
            None
        );
        // The stamps have whole-second resolution, so the millisecond edge is the launch time itself.
        assert_eq!(
            classify(&tails(at, "", ""), "200510", LAUNCH + 1, &Utc),
            None,
            "5,001 ms before the launch"
        );
        assert_eq!(
            classify(&tails(at, "", ""), "200510", LAUNCH - 1, &Utc),
            Some(WaitingCause::SelfUpdate)
        );
    }

    #[test]
    fn a_line_without_a_stamp_never_counts() {
        let update = "Installing update...\n";
        assert_eq!(
            classify(&tails(update, "", ""), "200510", LAUNCH, &Utc),
            None
        );
    }

    #[test]
    fn the_stamps_are_read_in_the_zone() {
        // 12:00:00 at UTC+2 is 10:00 UTC, two hours before a 12:00 UTC launch: outside the slack.
        let update = "[2026-11-29 12:00:00] Installing update...\n";
        assert_eq!(
            classify(&tails(update, "", ""), "200510", LAUNCH, &Fixed(7_200)),
            None
        );
        assert_eq!(
            classify(
                &tails(update, "", ""),
                "200510",
                LAUNCH - 7_200_000,
                &Fixed(7_200)
            ),
            Some(WaitingCause::SelfUpdate)
        );
    }

    #[test]
    fn a_tail_read_takes_the_last_bytes_of_a_big_file_and_nothing_of_a_missing_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let big = dir.path().join("big.txt");
        // 200 KB of a repeating digit sequence: the tail is identifiable by position.
        let text: String = (0..200_000)
            .map(|i| char::from(b'0' + (i % 10) as u8))
            .collect();
        std::fs::write(&big, &text).expect("write");
        let tail = read_tail(&big, MAX_TAIL_BYTES);
        assert_eq!(tail.len(), 65_536);
        assert_eq!(tail, text[text.len() - 65_536..]);
        // A file smaller than the cap is read whole; an empty file and a missing one answer empty.
        let small = dir.path().join("small.txt");
        std::fs::write(&small, "abc").expect("write");
        assert_eq!(read_tail(&small, MAX_TAIL_BYTES), "abc");
        let empty = dir.path().join("empty.txt");
        std::fs::write(&empty, "").expect("write");
        assert_eq!(read_tail(&empty, MAX_TAIL_BYTES), "");
        assert_eq!(
            read_tail(&dir.path().join("missing.txt"), MAX_TAIL_BYTES),
            ""
        );
        // A directory is not a log.
        assert_eq!(read_tail(dir.path(), MAX_TAIL_BYTES), "");
    }

    /// 97.2 IN-04: a FIFO swapped in for the log never blocks the open, and a link is refused at the final component.
    #[cfg(unix)]
    #[test]
    fn a_tail_read_of_a_fifo_returns_without_blocking_and_a_link_is_refused() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let fifo = dir.path().join("console_log.txt");
        let c_path = std::ffi::CString::new(fifo.as_os_str().as_bytes()).expect("a path");
        // SAFETY: `c_path` is a valid NUL-terminated path that outlives the call.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        let (sender, receiver) = std::sync::mpsc::channel();
        let path = fifo.clone();
        std::thread::spawn(move || {
            let _ = sender.send(read_tail(&path, MAX_TAIL_BYTES));
        });
        let answer = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the read of a FIFO blocked");
        assert_eq!(answer, "");

        let real = dir.path().join("real.txt");
        std::fs::write(&real, "line").expect("write");
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        assert_eq!(read_tail(&link, MAX_TAIL_BYTES), "");
        assert_eq!(read_tail(&real, MAX_TAIL_BYTES), "line");
    }
}
