//! The install and update progress parser: `LegendaryGame.onInstallOrUpdateOutput` (games.ts 379-487), ported
//! chunk for chunk (Phase 91, D-13, Pitfall 1).
//!
//! The parser keeps state between chunks, as the TypeScript did: pending fields (`bytes`, `eta`, `percent`,
//! `diskSpeed`, `downSpeed`) and `currentDownloadSize`. Each regex is applied to a chunk; an update is sent only when
//! the fields are set, and then they reset. The chunks the parser reads are whole lines (91.2-17, D-48 A:
//! [`ProgressState::on_pipe_chunk`] holds each pipe's unterminated tail), where the TS read whatever the pipe
//! delivered. [`ProgressState::on_chunk`] itself is the TS chunk rule, and `golden/progress` replays it at every
//! recorded fragmentation, with CRLF and with Windows and Linux path rewrites, wherever a delta in
//! `golden/progress/deltas.json` does not say otherwise.
//!
//! Quirks of the TypeScript (91-07 "D-20 candidates"), each fixed in 91.2-17 (D-48 batch A; the todos are in
//! `.planning/todos/completed`):
//! - `legendary-progress-state-carries-over-between-runs`: FIXED in 91.2-17 (D-48 A): a run start hands the app a
//!   fresh state (delta `legendary-progress-fresh-state-per-run`);
//! - `legendary-progress-download-size-kept-across-runs`: FIXED in 91.2-17 (D-48 A): the download size survives only
//!   into a run of the same action, a pause and resume (delta `legendary-progress-download-size-only-across-a-resume`);
//! - `legendary-progress-percent-uses-rounded-total-and-is-not-clamped`: FIXED in 91.2-17 (D-48 A): percent is
//!   built from the exact manifest byte total and never passes 100 (delta
//!   `legendary-progress-percent-is-exact-and-clamped`);
//! - `legendary-progress-negative-percent-wedges-the-parser`: FIXED in 91.2-17 (D-48 A): a negative percent is not
//!   sent and releases the pending fields, so the next good chunk emits (delta
//!   `legendary-progress-negative-percent-does-not-wedge`);
//! - `legendary-progress-zero-total-sends-infinity-and-undefined-total-sends-nothing`: FIXED in 91.2-17 (D-48 A):
//!   a zero or unknown total sends updates with no percent, an indeterminate bar (delta
//!   `legendary-progress-no-total-is-indeterminate`);
//! - `legendary-progress-zero-speed-counts-as-unfilled`: FIXED in 91.2-17 (D-48 A): a speed of 0 is a value, kept
//!   until the update goes out (delta `legendary-progress-zero-speed-is-a-value`);
//! - `legendary-progress-first-eta-wins-until-the-next-update`: FIXED in 91.2-17 (D-48 A): the last `ETA` and
//!   `Downloaded` match wins, and a later chunk's match replaces a pending one (delta
//!   `legendary-progress-last-match-wins`);
//! - `legendary-progress-mid-line-split-loses-the-value`: FIXED in 91.2-17 (D-48 A): the unterminated tail of each
//!   pipe is held and the parser reads whole lines (delta `legendary-progress-whole-lines`).
//!
//! Every pattern spells its JS semantics out as explicit classes: `.` is "not a line terminator" including `\r`,
//! digits are `[0-9]`, and `\S` is the JS non-white-space set. A build's `regex` features are unified across every
//! crate in it, and gamelib-humble and gamelib-shortcuts turn on `unicode-gencat`, so `\d` compiles in CI's
//! multi-crate cargo test and in the shell. A stray class shorthand is kept out by the source-scan test in this
//! file, not by the build. Percent, speeds and sizes use JS `parseFloat`, `Number` and `Math.round`
//! (`parse::js`), and the log line and payload print JS number text.

use std::sync::OnceLock;

use gamelib_core::process::Pipe;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::js;

/// JS `.` (no `s` flag): anything but a line terminator.
const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";
/// JS `\S`: anything but WhiteSpace and LineTerminator.
const NON_SPACE: &str = r"[^\t\n\x{B}\x{C}\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

fn compile(pattern: &str) -> Regex {
    // The patterns are literals of this file; a bad one fails every test, not a user's install.
    Regex::new(pattern)
        .unwrap_or_else(|e| panic!("progress pattern {pattern:?} does not compile: {e}"))
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| compile(&$text))
        }
    };
}

// `/Download size: ([\d.]+) MiB/`
pattern!(
    download_size_re,
    String::from("Download size: ([0-9.]+) MiB")
);
// `/ETA: (\d\d:\d\d:\d\d)/m`
pattern!(
    eta_re,
    String::from("ETA: ([0-9][0-9]:[0-9][0-9]:[0-9][0-9])")
);
// `/Downloaded: (\S+.) MiB/m`
pattern!(
    downloaded_re,
    format!("Downloaded: ({NON_SPACE}+{DOT}) MiB")
);
// `/Download\t- (\S+.) MiB/m`
pattern!(
    down_speed_re,
    format!("Download\\t- ({NON_SPACE}+{DOT}) MiB")
);
// `/Disk\t- (\S+.) MiB/m`
pattern!(disk_speed_re, format!("Disk\\t- ({NON_SPACE}+{DOT}) MiB"));

/// The first capture group of the first match.
fn first_capture<'t>(re: &Regex, chunk: &'t str) -> Option<&'t str> {
    re.captures(chunk)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

/// The first capture group of the last match: the newest figure of a field a chunk reports more than once.
fn last_capture<'t>(re: &Regex, chunk: &'t str) -> Option<&'t str> {
    re.captures_iter(chunk)
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str())
        .last()
}

/// How many times each progress pattern matches `text` (a global match, as `matchAll` counts), keyed like the
/// transcript `parserMatchCounts`: `downloadSize`, `eta`, `downloaded`, `downSpeed`, `diskSpeed`.
pub fn match_counts(text: &str) -> [(&'static str, usize); 5] {
    [
        ("downloadSize", download_size_re().find_iter(text).count()),
        ("eta", eta_re().find_iter(text).count()),
        ("downloaded", downloaded_re().find_iter(text).count()),
        ("downSpeed", down_speed_re().find_iter(text).count()),
        ("diskSpeed", disk_speed_re().find_iter(text).count()),
    ]
}

/// What the run is doing: the `status` the update carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Installing,
    Updating,
}

impl Action {
    /// The `GameStatus` word the TypeScript sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Installing => "installing",
            Action::Updating => "updating",
        }
    }

    /// The reverse of [`Action::as_str`].
    pub fn parse(word: &str) -> Option<Action> {
        match word {
            "installing" => Some(Action::Installing),
            "updating" => Some(Action::Updating),
            _ => None,
        }
    }
}

/// The five fields of one update, all set (what `sendProgressUpdate` carried as `progress`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressValues {
    /// `<downloaded>MB`, the text of legendary's `Downloaded:` figure with `MB` appended.
    pub bytes: String,
    pub eta: String,
    /// Absent when the manifest total is zero or unknown: the update then shows an indeterminate bar
    /// (`legendary-progress-no-total-is-indeterminate`).
    pub percent: Option<f64>,
    pub disk_speed: f64,
    pub down_speed: f64,
}

/// The fields the parser holds between chunks (`tmpProgress`), each unset until a chunk fills it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub bytes: String,
    pub eta: String,
    pub percent: Option<f64>,
    pub disk_speed: Option<f64>,
    pub down_speed: Option<f64>,
}

impl Pending {
    fn empty() -> Pending {
        Pending {
            bytes: String::new(),
            eta: String::new(),
            percent: None,
            disk_speed: None,
            down_speed: None,
        }
    }
}

/// Per-game parser state: the pending fields and `current_download_size`, kept across chunks and across runs
/// (nothing resets them but an emit, which resets only the pending fields).
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressState {
    pending: Pending,
    current_download_size: Option<f64>,
    /// What the last run was doing: the download size is kept only into a run of the same action.
    last_action: Option<Action>,
    /// The unterminated tail of each pipe (stdout, stderr), held until its line is finished.
    tails: [String; 2],
}

/// The longest unterminated tail a pipe may hold (T-91.2-36): a stream with no newline cannot grow the buffer without
/// bound; the tail past this is dropped.
pub const MAX_TAIL_BYTES: usize = 64 * 1024;

impl Default for ProgressState {
    fn default() -> Self {
        ProgressState::new()
    }
}

/// What one chunk did.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkOutcome {
    pub action: Action,
    /// The chunk held a `Download size:` line, so `current_download_size` was assigned (the TS
    /// `currentDownloadSize` setter; its value is [`ProgressState::current_download_size`]).
    pub download_size_updated: bool,
    /// All five fields were set: the update to send. The state has already been reset.
    pub emit: Option<ProgressValues>,
}

impl ChunkOutcome {
    /// A piece that was only held: nothing to send, no size read.
    fn nothing(action: Action) -> ChunkOutcome {
        ChunkOutcome {
            action,
            download_size_updated: false,
            emit: None,
        }
    }

    /// The `GameStatus` object the update carries: `{ appName, runner: "legendary", status, progress }`, as
    /// `JSON.stringify` would write it (a non-finite number is `null`).
    pub fn payload(&self, app_name: &str) -> Option<Value> {
        let progress = self.emit.as_ref()?;
        let mut values = Map::new();
        values.insert("bytes".into(), Value::from(progress.bytes.clone()));
        values.insert("eta".into(), Value::from(progress.eta.clone()));
        if let Some(percent) = progress.percent {
            values.insert("percent".into(), js::json_number(percent));
        }
        values.insert("diskSpeed".into(), js::json_number(progress.disk_speed));
        values.insert("downSpeed".into(), js::json_number(progress.down_speed));
        Some(json!({
            "appName": app_name,
            "runner": "legendary",
            "status": self.action.as_str(),
            "progress": Value::Object(values),
        }))
    }

    /// The info log line written with the update, under the `Legendary` prefix:
    /// `Progress for <title>: <percent>%/<bytes>/<eta> Down: <n>MB/s / Disk: <n>MB/s`.
    pub fn log_line(&self, title: &str) -> Option<String> {
        let p = self.emit.as_ref()?;
        let middle = match p.percent {
            Some(percent) => format!("{}%/{}/{}", js::number_text(percent), p.bytes, p.eta),
            None => format!("{}/{}", p.bytes, p.eta),
        };
        Some(format!(
            "Progress for {title}: {} Down: {}MB/s / Disk: {}MB/s",
            js::trim(&middle),
            js::number_text(p.down_speed),
            js::number_text(p.disk_speed)
        ))
    }
}

impl ProgressState {
    pub fn new() -> ProgressState {
        ProgressState {
            pending: Pending::empty(),
            current_download_size: None,
            last_action: None,
            tails: [String::new(), String::new()],
        }
    }

    /// A run (install or update) is starting: the app gets a fresh parser state. The pending fields and the held line
    /// tails are cleared (`legendary-progress-fresh-state-per-run`; the TS kept them for the life of the game, so a run
    /// stopped part way left its ETA for the next run's first update), and the download size survives only into a run
    /// of the same action, a pause and resume of the same job, never into a different one
    /// (`legendary-progress-download-size-only-across-a-resume`; the TS never cleared it, so an update that printed no
    /// `Download size:` line computed its percent from the install's).
    pub fn begin_run(&mut self, action: Action) {
        self.pending = Pending::empty();
        self.tails = [String::new(), String::new()];
        if self.last_action != Some(action) {
            self.current_download_size = None;
        }
        self.last_action = Some(action);
    }

    /// One piece of a pipe's output, as the runner read it. The parser reads whole lines
    /// (`legendary-progress-whole-lines`): the unterminated tail is held for the next piece, so a value cut by a
    /// pipe-read boundary is read once the line is whole. What is complete goes through [`ProgressState::on_chunk`]
    /// as one chunk, in the order the pipes delivered it.
    pub fn on_pipe_chunk(
        &mut self,
        action: Action,
        pipe: Pipe,
        piece: &str,
        total_download_size_bytes: f64,
    ) -> ChunkOutcome {
        let at = match pipe {
            Pipe::Stdout => 0,
            Pipe::Stderr => 1,
        };
        self.tails[at].push_str(piece);
        let Some(end) = self.tails[at].rfind('\n') else {
            if self.tails[at].len() > MAX_TAIL_BYTES {
                self.tails[at].clear();
            }
            return ChunkOutcome::nothing(action);
        };
        let rest = self.tails[at].split_off(end + 1);
        let complete = std::mem::replace(&mut self.tails[at], rest);
        if self.tails[at].len() > MAX_TAIL_BYTES {
            self.tails[at].clear();
        }
        self.on_chunk(action, &complete, total_download_size_bytes)
    }

    /// The run is over: what each pipe still holds without a newline is a last line, read as it is.
    pub fn finish_run(
        &mut self,
        action: Action,
        total_download_size_bytes: f64,
    ) -> Vec<ChunkOutcome> {
        let tails = std::mem::take(&mut self.tails);
        tails
            .into_iter()
            .filter(|tail| !tail.is_empty())
            .map(|tail| self.on_chunk(action, &tail, total_download_size_bytes))
            .collect()
    }

    /// The bytes each pipe's tail holds (stdout, stderr).
    pub fn tail_lens(&self) -> [usize; 2] {
        [self.tails[0].len(), self.tails[1].len()]
    }

    /// The MiB figure of the last `Download size:` line any run printed (`getCurrentDownloadSize`).
    pub fn current_download_size(&self) -> Option<f64> {
        self.current_download_size
    }

    /// `setCurrentDownloadSize(size)`: the EOS overlay's install sets the size its probe printed before the install run,
    /// in MiB like every other value of this field (the TS set bytes here, which the run's own `Download size:` line
    /// then overwrote with a MiB figure; fixed in 91.1-22, delta `eos-install-keeps-the-size-in-mib`).
    pub fn set_current_download_size(&mut self, size: f64) {
        self.current_download_size = Some(size);
    }

    /// What the parser still holds after the last chunk (`tmpProgress`).
    pub fn pending(&self) -> &Pending {
        &self.pending
    }

    /// One chunk of legendary output, in the order it was delivered (either pipe).
    /// `total_download_size_bytes` is the manifest `download_size`; pass NaN when the manifest had none (the TS
    /// passed `undefined`, which makes every percent NaN and so never emits).
    pub fn on_chunk(
        &mut self,
        action: Action,
        chunk: &str,
        total_download_size_bytes: f64,
    ) -> ChunkOutcome {
        // Store the download size, needed for a correct percent when a download is cancelled and resumed.
        let size = first_capture(download_size_re(), chunk);
        let download_size_updated = size.is_some();
        if let Some(size) = size {
            self.current_download_size = Some(js::parse_float(size));
        }

        let progress = &mut self.pending;

        // The last `ETA` and `Downloaded` of a chunk win, and a later chunk's match replaces a pending one before the
        // update goes out (`legendary-progress-last-match-wins`; the TS kept the first match of each until an update
        // reset it, so a second report in a chunk, or a lagging speed, sent the older figures).
        if let Some(eta) = last_capture(eta_re(), chunk) {
            progress.eta = eta.to_string();
        }
        if let Some(downloaded) = last_capture(downloaded_re(), chunk) {
            progress.bytes = format!("{downloaded}MB");
        }
        // A speed of 0 is a value (a stalled download), kept until the update goes out; only an unset speed is read
        // again (`legendary-progress-zero-speed-is-a-value`; the TS tested `!progress.downSpeed`, so a 0 was re-read
        // and a chunk without the line overwrote it with nothing).
        if progress.down_speed.is_none() {
            progress.down_speed = speed(first_capture(down_speed_re(), chunk));
        }
        if progress.disk_speed.is_none() {
            progress.disk_speed = speed(first_capture(disk_speed_re(), chunk));
        }

        // The manifest total is in bytes; MiB from the exact figure, not one rounded to two decimals
        // (`legendary-progress-percent-is-exact-and-clamped`).
        let total = total_download_size_bytes / 1024.0 / 1024.0;

        // A zero or unknown manifest total has no percent: the update goes out without one, and the renderer shows an
        // indeterminate bar (`legendary-progress-no-total-is-indeterminate`; the TS sent `Infinity` for a zero total
        // with something downloaded, and nothing at all for an unknown one).
        let determinate = total.is_finite() && total > 0.0;
        if !progress.bytes.is_empty() && determinate {
            let downloaded = js::parse_float(&progress.bytes);
            let download_cache = total - self.current_download_size.unwrap_or(0.0);
            let total_downloaded = downloaded + download_cache;
            let mut new_percent = js::round(total_downloaded / total * 10000.0) / 100.0;
            if new_percent.is_finite() {
                // A percent never passes 100 (the TS sent 144.3 for a download that outgrew its manifest total).
                new_percent = new_percent.min(100.0);
            }
            if new_percent < 0.0 {
                // A negative percent is not sent, and it does not wedge the parser: the pending fields are released, so
                // nothing stale (the speeds above all) rides on the first good update, and the next good chunk fills
                // them afresh (`legendary-progress-negative-percent-does-not-wedge`; the TS kept the first match of
                // each until an update went out, and an update needed a percent).
                *progress = Pending::empty();
            } else {
                // `newPercent >= 0 ? newPercent : undefined` (NaN is not >= 0).
                progress.percent = (new_percent >= 0.0).then_some(new_percent);
            }
        }

        // Only send when every value is set (the percent is set, or the total has none to give).
        let emit = match (progress.disk_speed, progress.down_speed) {
            (Some(disk_speed), Some(down_speed))
                if !progress.bytes.is_empty()
                    && !progress.eta.is_empty()
                    && (progress.percent.is_some() || !determinate) =>
            {
                Some(ProgressValues {
                    bytes: progress.bytes.clone(),
                    eta: progress.eta.clone(),
                    percent: progress.percent.filter(|_| determinate),
                    disk_speed,
                    down_speed,
                })
            }
            _ => None,
        };
        if emit.is_some() {
            *progress = Pending::empty();
        }
        ChunkOutcome {
            action,
            download_size_updated,
            emit,
        }
    }
}

/// `!Number.isNaN(Number(text)) ? Number(text) : undefined`; an absent match is `Number(undefined)`, NaN.
fn speed(captured: Option<&str>) -> Option<f64> {
    let number = captured.map_or(f64::NAN, js::to_number);
    (!number.is_nan()).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWNLOAD_SIZE: &str =
        "[cli] INFO: Download size: 10.00 MiB (Compression savings: 33.0%)\n";
    const ETA: &str =
        "[DLManager] INFO: = Progress: 8.26% (18/218), Running for 00:00:01, ETA: 00:00:05\n";
    const DOWNLOADED: &str = "[DLManager] INFO:  - Downloaded: 5.00 MiB, Written: 18.00 MiB\n\
        [DLManager] INFO:  + Download\t- 2.00 MiB/s (raw) / 22.77 MiB/s (decompressed)\n";
    const DISK: &str = "[DLManager] INFO:  + Disk\t- 3.00 MiB/s (write) / 0.00 MiB/s (read)\n";
    const TOTAL: f64 = 10.0 * 1024.0 * 1024.0;

    #[test]
    fn emits_when_all_five_fields_are_set_across_chunks() {
        let mut state = ProgressState::new();
        for chunk in [DOWNLOAD_SIZE, ETA, DOWNLOADED] {
            assert!(state
                .on_chunk(Action::Installing, chunk, TOTAL)
                .emit
                .is_none());
        }
        let outcome = state.on_chunk(Action::Installing, DISK, TOTAL);
        let emit = outcome.emit.clone().expect("emit");
        assert_eq!(emit.bytes, "5.00MB");
        assert_eq!(emit.eta, "00:00:05");
        assert_eq!(emit.percent, Some(50.0));
        assert_eq!(emit.down_speed, 2.0);
        assert_eq!(emit.disk_speed, 3.0);
        assert_eq!(state.pending(), &Pending::empty());
        assert_eq!(state.current_download_size(), Some(10.0));
        assert_eq!(
            outcome.log_line("Title").as_deref(),
            Some("Progress for Title: 50%/5.00MB/00:00:05 Down: 2MB/s / Disk: 3MB/s")
        );
    }

    #[test]
    fn a_zero_speed_is_a_value_kept_until_the_update_goes_out() {
        let zero_down =
            "[DLManager] INFO:  + Download\t- 0.00 MiB/s (raw) / 0.00 MiB/s (decompressed)\n";
        let later_down =
            "[DLManager] INFO:  + Download\t- 1.20 MiB/s (raw) / 2.00 MiB/s (decompressed)\n";
        let mut state = ProgressState::new();
        for chunk in [DOWNLOAD_SIZE, ETA, zero_down, later_down] {
            assert!(state
                .on_chunk(Action::Installing, chunk, TOTAL)
                .emit
                .is_none());
        }
        // The 0 survives the later chunk, and a chunk with no Download line does not unset it.
        assert_eq!(state.pending().down_speed, Some(0.0));
        let outcome = state.on_chunk(Action::Installing, &format!("{DOWNLOADED}{DISK}"), TOTAL);
        let emit = outcome.emit.clone().expect("emit");
        assert_eq!(emit.down_speed, 0.0);
        let payload = outcome.payload("app").expect("payload");
        assert_eq!(payload["progress"]["downSpeed"], 0.0);
        assert_eq!(payload["progress"]["diskSpeed"], 3.0);
    }

    #[test]
    fn the_last_eta_and_downloaded_of_a_chunk_win() {
        let mut state = ProgressState::new();
        let two = "ETA: 00:00:11\nDownloaded: 5.00 MiB, Written: 1.00 MiB\nETA: 00:00:06\nDownloaded: 50.00 MiB, Written: 1.00 MiB\n";
        state.on_chunk(Action::Installing, two, TOTAL);
        assert_eq!(state.pending().eta, "00:00:06");
        assert_eq!(state.pending().bytes, "50.00MB");
    }

    #[test]
    fn a_later_chunks_eta_replaces_a_pending_one() {
        let mut state = ProgressState::new();
        state.on_chunk(Action::Installing, ETA, TOTAL);
        assert_eq!(state.pending().eta, "00:00:05");
        state.on_chunk(Action::Installing, "ETA: 00:00:04\n", TOTAL);
        assert_eq!(state.pending().eta, "00:00:04");
        // A chunk without an ETA leaves the pending one alone.
        state.on_chunk(Action::Installing, DISK, TOTAL);
        assert_eq!(state.pending().eta, "00:00:04");
    }

    #[test]
    fn a_negative_percent_sends_nothing_and_does_not_wedge() {
        // A Download size (500 MiB) far above the manifest total (10 MiB) makes the first reports negative.
        let big_size = DOWNLOAD_SIZE.replace("10.00", "500.00");
        let report = |downloaded: &str| {
            format!(
                "{ETA}[DLManager] INFO:  - Downloaded: {downloaded} MiB, Written: 1.00 MiB\n\
                 [DLManager] INFO:  + Download\t- 2.00 MiB/s (raw)\n{DISK}"
            )
        };
        let mut state = ProgressState::new();
        state.on_chunk(Action::Installing, &big_size, TOTAL);
        let first = state.on_chunk(Action::Installing, &report("1.00"), TOTAL);
        assert!(first.emit.is_none());
        assert_eq!(state.pending(), &Pending::empty(), "nothing is held stale");
        // Downloaded passes 490 MiB: the percent is positive and the next chunk sends it.
        let good = state.on_chunk(Action::Installing, &report("495.00"), TOTAL);
        let emit = good.emit.expect("the next good chunk emits");
        assert_eq!(emit.bytes, "495.00MB");
        assert_eq!(emit.down_speed, 2.0);
    }

    #[test]
    fn the_percent_comes_from_the_exact_total_and_never_passes_100() {
        // 10 MiB and 40 bytes: a total rounded to two decimals of a MiB would read 10.00.
        let total = TOTAL + 40.0;
        let mut state = ProgressState::new();
        let mut percent_of = |downloaded: &str| {
            let chunk = format!(
                "{DOWNLOAD_SIZE}{ETA}[DLManager] INFO:  - Downloaded: {downloaded} MiB, Written: 1.00 MiB\n\
                 [DLManager] INFO:  + Download\t- 2.00 MiB/s (raw)\n{DISK}"
            );
            let outcome = state.on_chunk(Action::Installing, &chunk, total);
            outcome.emit.expect("emit").percent.expect("a percent")
        };
        assert_eq!(percent_of("5.00"), 50.0);
        // The download outgrew the manifest total: 200 MiB of a 10 MiB total is 100, never 2000.
        assert_eq!(percent_of("200.00"), 100.0);
    }

    #[test]
    fn a_zero_or_unknown_total_sends_updates_with_no_percent() {
        for total in [0.0, f64::NAN] {
            let mut state = ProgressState::new();
            let mut last = None;
            for chunk in [DOWNLOAD_SIZE, ETA, DOWNLOADED, DISK] {
                last = Some(state.on_chunk(Action::Installing, chunk, total));
            }
            let outcome = last.expect("a chunk");
            let emit = outcome.emit.clone().expect("an update goes out");
            assert_eq!(emit.percent, None, "total {total}");
            let payload = outcome.payload("app").expect("payload");
            let progress = payload["progress"].as_object().expect("progress");
            assert!(!progress.contains_key("percent"), "total {total}");
            assert_eq!(progress["bytes"], "5.00MB");
            assert_eq!(
                outcome.log_line("Title").as_deref(),
                Some("Progress for Title: 5.00MB/00:00:05 Down: 2MB/s / Disk: 3MB/s")
            );
        }
    }

    #[test]
    fn a_value_cut_by_a_pipe_read_is_kept_and_read_once() {
        let mut state = ProgressState::new();
        let line = "[DLManager] INFO:  - Downloaded: 123.45 MiB, Written: 18.00 MiB\n";
        let (left, right) = line.split_at(line.find("123").unwrap_or(0) + 2);
        let held = state.on_pipe_chunk(Action::Installing, Pipe::Stderr, left, TOTAL);
        assert!(held.emit.is_none());
        assert_eq!(state.pending().bytes, "", "the unterminated tail is held");
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, right, TOTAL);
        assert_eq!(state.pending().bytes, "123.45MB");
        assert_eq!(state.tail_lens(), [0, 0]);
    }

    #[test]
    fn each_pipe_holds_its_own_tail() {
        let mut state = ProgressState::new();
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, "ETA: 00:00", TOTAL);
        // A whole line on the other pipe does not complete the stderr tail.
        state.on_pipe_chunk(Action::Installing, Pipe::Stdout, "noise\n", TOTAL);
        assert_eq!(state.pending().eta, "");
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, ":07\n", TOTAL);
        assert_eq!(state.pending().eta, "00:00:07");
    }

    #[test]
    fn the_tail_left_at_the_end_of_a_run_is_read_as_a_last_line() {
        let mut state = ProgressState::new();
        for chunk in [DOWNLOAD_SIZE, ETA, DOWNLOADED] {
            state.on_pipe_chunk(Action::Installing, Pipe::Stderr, chunk, TOTAL);
        }
        // The Disk line never got its newline.
        let unended = DISK.trim_end_matches('\n');
        let held = state.on_pipe_chunk(Action::Installing, Pipe::Stderr, unended, TOTAL);
        assert!(held.emit.is_none());
        let ended = state.finish_run(Action::Installing, TOTAL);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].emit.as_ref().map(|e| e.disk_speed), Some(3.0));
        assert_eq!(state.tail_lens(), [0, 0]);
    }

    #[test]
    fn a_pipe_with_no_newline_holds_a_bounded_tail() {
        // T-91.2-36: an unterminated 1 MiB chunk is dropped, not kept.
        let mut state = ProgressState::new();
        let big = "x".repeat(1024 * 1024);
        state.on_pipe_chunk(Action::Installing, Pipe::Stdout, &big, TOTAL);
        assert!(state.tail_lens()[0] <= MAX_TAIL_BYTES);
        // The same after a newline: the tail past the last one is bounded too.
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            &format!("a\n{big}"),
            TOTAL,
        );
        assert!(state.tail_lens()[1] <= MAX_TAIL_BYTES);
        // And the parser still reads the next whole line.
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, "\nETA: 00:00:09\n", TOTAL);
        assert_eq!(state.pending().eta, "00:00:09");
    }

    #[test]
    fn a_run_start_gives_the_app_a_fresh_pending_state() {
        let mut state = ProgressState::new();
        state.on_chunk(Action::Installing, DOWNLOAD_SIZE, TOTAL);
        state.on_chunk(Action::Installing, ETA, TOTAL);
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, "ETA: 00:00", TOTAL);
        assert_eq!(state.pending().eta, "00:00:05");
        assert_ne!(state.tail_lens(), [0, 0]);
        // The run stopped part way; the next run starts clean.
        state.begin_run(Action::Installing);
        assert_eq!(state.pending(), &Pending::empty());
        assert_eq!(state.tail_lens(), [0, 0]);
        // The first update of the new run carries only the new run's figures.
        let mut emit = None;
        for chunk in [DOWNLOADED, "ETA: 00:00:01\n", DISK] {
            emit = state
                .on_chunk(Action::Installing, chunk, TOTAL)
                .emit
                .or(emit);
        }
        assert_eq!(emit.expect("an update").eta, "00:00:01");
    }

    #[test]
    fn the_download_size_survives_only_into_a_run_of_the_same_action() {
        let mut state = ProgressState::new();
        state.begin_run(Action::Installing);
        state.on_chunk(Action::Installing, DOWNLOAD_SIZE, TOTAL);
        assert_eq!(state.current_download_size(), Some(10.0));
        // A resume of the install keeps it (the resumed run prints a smaller size, but a run that cannot yet has the old one).
        state.begin_run(Action::Installing);
        assert_eq!(state.current_download_size(), Some(10.0));
        // An update is a different job: the size is the install's, not its own.
        state.begin_run(Action::Updating);
        assert_eq!(state.current_download_size(), None);
        // And the next update is a resume of that update.
        state.on_chunk(Action::Updating, DOWNLOAD_SIZE, TOTAL);
        state.begin_run(Action::Updating);
        assert_eq!(state.current_download_size(), Some(10.0));
    }

    #[test]
    fn a_value_cut_by_a_chunk_boundary_is_lost() {
        let mut state = ProgressState::new();
        let (left, right) = ETA.split_at(ETA.find("ETA").unwrap_or(0) + 6);
        state.on_chunk(Action::Installing, left, TOTAL);
        state.on_chunk(Action::Installing, right, TOTAL);
        assert_eq!(state.pending().eta, "");
    }

    #[test]
    fn crlf_does_not_change_what_a_field_captures() {
        let mut state = ProgressState::new();
        state.on_chunk(Action::Updating, &ETA.replace('\n', "\r\n"), TOTAL);
        assert_eq!(state.pending().eta, "00:00:05");
    }

    /// The non-comment lines of `text` that hold a backslash followed by one of `d D s S w W b B`. The single-backslash
    /// match also catches the doubled form a normal string literal needs.
    fn class_shorthands_in(text: &str) -> Vec<String> {
        text.lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| {
                line.match_indices('\\').any(|(i, _)| {
                    matches!(
                        line[i + 1..].chars().next(),
                        Some('d' | 'D' | 's' | 'S' | 'w' | 'W' | 'b' | 'B')
                    )
                })
            })
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn the_shorthand_scan_flags_code_and_skips_comments() {
        let text = [
            r#"let a = r"\d+";"#,
            r#"let b = "x\\s";"#,
            r"// a comment holding \d",
            r"//! a doc line holding \s",
            r#"let c = "\t\n\x{0B}";"#,
            r#"let d = r"\bword";"#,
        ]
        .join("\n");
        assert_eq!(
            class_shorthands_in(&text),
            [
                r#"let a = r"\d+";"#,
                r#"let b = "x\\s";"#,
                r#"let d = r"\bword";"#
            ]
        );
    }

    /// The guard on the patterns of this crate and of the launch crate's mover. It reads their source, so it does not
    /// depend on which `regex` features cargo unifies into the build (`\d` compiles whenever gamelib-humble is in it).
    /// A new file with a pattern is added here.
    #[test]
    fn no_pattern_uses_a_class_shorthand() {
        for (name, source) in [
            ("parse/progress.rs", include_str!("progress.rs")),
            ("eos.rs", include_str!("../eos.rs")),
            ("auth/mod.rs", include_str!("../auth/mod.rs")),
            ("disk/metadata.rs", include_str!("../disk/metadata.rs")),
            (
                "gamelib-launch move_install.rs",
                include_str!("../../../gamelib-launch/src/move_install.rs"),
            ),
        ] {
            let code: Vec<&str> = source
                .lines()
                .take_while(|line| !line.starts_with("#[cfg(test)]"))
                .collect();
            let code = code.join("\n");
            assert!(
                code.contains("Regex::new("),
                "{name}: the scan read no pattern above the tests"
            );
            assert_eq!(class_shorthands_in(&code), Vec::<String>::new(), "{name}");
        }
    }
}
