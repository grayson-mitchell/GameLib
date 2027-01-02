//! The gogdl install and update progress parser: `GOGGame.onInstallOrUpdateOutput` (games.ts 333-427) and the resume
//! fold of `resumeProgress.ts`, ported chunk for chunk (Phase 92, D-13).
//!
//! The parser keeps state between chunks, as the TypeScript did: five pending fields (`bytes`, `eta`, `percent`,
//! `diskSpeed`, `downSpeed`, the `tmpProgress` of the game instance). Each pattern is applied to the chunk while its
//! field is unfilled, the first match filling it; an update is sent only when all five are set, and the fields then
//! reset. [`ProgressState::on_chunk`] is that rule exactly, and `golden/parsers` replays it at every recorded
//! fragmentation, with CRLF and with Windows and Linux path rewrites.
//!
//! "Unfilled" is `None`: a pattern that matches nothing, or whose figure is not a number (`Number(...)` is `NaN`),
//! leaves the field `None`, and the next chunk reads it again. The TypeScript's test was truthiness
//! (`!progress.percent`, `!progress.downSpeed`, `!progress.diskSpeed`), so a held 0 counted as unfilled too; that is
//! fixed (`gog-progress-zero-is-a-value`, below). The percent is the first
//! `Progress: <n>.<n> ` of the chunk, folded through [`ResumeBaselines`] when the strict `Progress: <n>.<n> <done>/<total>`
//! line is also present (a resumed download reports against the remaining bytes only). The baseline of a download
//! interrupted in an earlier process is taken up at gogdl's `Attempting to continue the download` line (G-93-1; the
//! TypeScript held it in memory only, so a download resumed after a restart showed 0%).
//!
//! Quirks of the TypeScript, each fixed in its own commit with a key in `golden/parsers/deltas.json` (D-13, fix as you
//! go; `tests/golden_parsers.rs` holds the cases each key names to its own expectation, every other case still equals
//! the TS recording):
//! - `gog-progress-whole-lines`: FIXED (92-13): [`ProgressState::on_pipe_chunk`] holds each pipe's unterminated tail
//!   and [`ProgressState::finish_run`] reads the rest, so every fragmentation sends what the `--line` variant sends.
//! - `gog-progress-zero-is-a-value`: FIXED (92-13): a `0.00` percent and a speed of 0 are values, kept until the update
//!   goes out. The TS tested `!progress.percent`, `!progress.downSpeed` and `!progress.diskSpeed`, so a zero was read
//!   again by the next chunk and overwritten with nothing when that chunk lacked the line: the zero speeds every
//!   download starts with kept the first update from ever going out when the four lines arrived one per chunk.
//! - `gog-progress-last-match-wins`: FIXED (92-13): the last `ETA` and `Downloaded` match of a chunk wins, and a later
//!   chunk's match replaces a pending one. The TS kept the first match of each until an update reset it, so a chunk
//!   holding two reports (or a speed that arrived a report later) sent the older figures.
//! - `gog-progress-fresh-state-per-run`: FIXED (92-13): [`ProgressState::begin_run`] clears the pending fields and the
//!   held tails when a run starts; the [`ResumeBaselines`] stay. The TS kept the five fields for the life of the game
//!   object, so a stopped run's ETA or bytes rode into the next run's first update.
//!
//! Every pattern spells its JS semantics out as explicit classes: `.` is "not a line terminator" including `\r`,
//! digits are `[0-9]`, and `\S` is the JS non-white-space set. A build's `regex` features are unified across every
//! crate in it, so a class shorthand that compiles here may compile differently in the shell's build; a stray one is
//! kept out by `golden_parsers.rs`'s source scan, which reads this file and `command.rs`. Figures use JS `Number`
//! and `Math.round` (`parse::js`), and the log line and payload print JS number text.

use std::collections::HashMap;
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

// `PROGRESS_RE = /Progress: (\d+\.\d+) (\d+)\/(\d+)/m` (resumeProgress.ts)
pattern!(
    strict_progress_re,
    String::from("Progress: ([0-9]+[.][0-9]+) ([0-9]+)/([0-9]+)")
);
// `/Progress: (\d+\.\d+) /m` (games.ts)
pattern!(
    loose_progress_re,
    String::from("Progress: ([0-9]+[.][0-9]+) ")
);
// `/ETA: (\d\d:\d\d:\d\d)/m`
pattern!(
    eta_re,
    String::from("ETA: ([0-9][0-9]:[0-9][0-9]:[0-9][0-9])")
);
// `/Downloaded: (\S+) MiB/m`
pattern!(downloaded_re, format!("Downloaded: ({NON_SPACE}+) MiB"));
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

/// How many times each progress pattern matches `text` (a global match, as the transcript recorder counts), keyed
/// like the transcript `parserMatchCounts` (`meta/gogRedact.ts`): `percent`, `eta`, `bytes`, `downSpeed`, `diskSpeed`
/// and `progressTotals` (the strict `Progress:` line).
pub fn match_counts(text: &str) -> [(&'static str, usize); 6] {
    [
        ("percent", loose_progress_re().find_iter(text).count()),
        ("eta", eta_re().find_iter(text).count()),
        ("bytes", downloaded_re().find_iter(text).count()),
        ("downSpeed", down_speed_re().find_iter(text).count()),
        ("diskSpeed", disk_speed_re().find_iter(text).count()),
        (
            "progressTotals",
            strict_progress_re().find_iter(text).count(),
        ),
    ]
}

/// What `parseGogdlProgress` found: the three numbers of gogdl's `Progress:` line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GogdlProgress {
    pub percent: f64,
    pub done: f64,
    pub total: f64,
}

/// `parseGogdlProgress(data)`: the first `Progress: <percent> <done>/<total>` of the text, `None` when there is none.
pub fn parse_gogdl_progress(data: &str) -> Option<GogdlProgress> {
    let caps = strict_progress_re().captures(data)?;
    let number = |at: usize| caps.get(at).map_or(f64::NAN, |m| js::to_number(m.as_str()));
    Some(GogdlProgress {
        percent: number(1),
        done: number(2),
        total: number(3),
    })
}

/// `Math.max(a, b)`: a NaN on either side wins.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// What gogdl 1.4.1 logs, before its first report, when it found the `.gogdl-resume` file of an interrupted download. The
/// patched gogdl (`meta/gogdl/`) also logs it for its list of half-written files alone.
const CONTINUING: &str = "Attempting to continue the download";

/// `createGogResumeBaselines()` (resumeProgress.ts): the largest download total seen per game, so a resumed
/// download's percent counts the bytes finished before the pause. One per runtime, shared by every game.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResumeBaselines {
    totals: HashMap<String, f64>,
    /// Totals an earlier process saved, not yet taken up: see [`ResumeBaselines::offer_saved_total`].
    offered: HashMap<String, f64>,
}

impl ResumeBaselines {
    pub fn new() -> ResumeBaselines {
        ResumeBaselines::default()
    }

    /// The total saved for `app`'s interrupted download, offered to the run that is starting (`None`: there is
    /// none). It counts for nothing until gogdl says the run continues that download: a fresh download's total is
    /// its own.
    pub fn offer_saved_total(&mut self, app: &str, total: Option<f64>) {
        match total {
            Some(total) => {
                self.offered.insert(app.to_string(), total);
            }
            None => {
                self.offered.remove(app);
            }
        }
    }

    /// gogdl continues an interrupted download of `app`: the offered total, when there is one, becomes the baseline
    /// unless a larger one is held.
    fn continue_run(&mut self, app: &str) {
        if let Some(saved) = self.offered.remove(app) {
            let known = self.totals.get(app).copied().unwrap_or(0.0);
            self.totals.insert(app.to_string(), js_max(known, saved));
        }
    }

    /// `resumeAdjustedPercent(appName, progress)`: percent of the whole download.
    pub fn resume_adjusted_percent(&mut self, app: &str, progress: &GogdlProgress) -> f64 {
        let known = self.totals.get(app).copied().unwrap_or(0.0);
        let baseline = js_max(known, progress.total);
        self.totals.insert(app.to_string(), baseline);
        if progress.total <= 0.0 || baseline <= progress.total {
            return progress.percent;
        }
        let offset = baseline - progress.total;
        js::round((offset + progress.done) / baseline * 10000.0) / 100.0
    }

    /// `clearResumeBaseline(appName)`.
    pub fn clear_resume_baseline(&mut self, app: &str) {
        self.totals.remove(app);
        self.offered.remove(app);
    }

    /// The baseline held for `app` (the `Map` entry).
    pub fn baseline(&self, app: &str) -> Option<f64> {
        self.totals.get(app).copied()
    }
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
    /// `<downloaded>MB`, the text of gogdl's `Downloaded:` figure with `MB` appended.
    pub bytes: String,
    pub eta: String,
    /// May be NaN (a resumed download whose baseline was infinite); the TS sent it as is.
    pub percent: f64,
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
    pub fn empty() -> Pending {
        Pending {
            bytes: String::new(),
            eta: String::new(),
            percent: None,
            disk_speed: None,
            down_speed: None,
        }
    }
}

/// `Number(text)` of an optional capture, `None` for NaN (`!Number.isNaN(n) ? n : undefined`).
fn number_or_none(text: Option<&str>) -> Option<f64> {
    let n = js::to_number(text?);
    (!n.is_nan()).then_some(n)
}

/// Per-game parser state: the pending fields, kept across chunks and across runs (nothing resets them but an emit),
/// and the unterminated tail of each pipe.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressState {
    pending: Pending,
    /// The unterminated tail of each pipe (stdout, stderr), held until its line is finished.
    tails: [String; 2],
}

/// The longest unterminated tail a pipe may hold (T-92-65): a stream with no newline cannot grow the buffer without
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
    /// All five fields were set: the update to send. The state has already been reset.
    pub emit: Option<ProgressValues>,
}

impl ChunkOutcome {
    /// The `GameStatus` object the update carries: `{ appName, runner: "gog", status, progress }`, as
    /// `JSON.stringify` would write it (a non-finite number is `null`).
    pub fn payload(&self, app_name: &str) -> Option<Value> {
        let progress = self.emit.as_ref()?;
        let mut values = Map::new();
        values.insert("bytes".into(), Value::from(progress.bytes.clone()));
        values.insert("eta".into(), Value::from(progress.eta.clone()));
        values.insert("percent".into(), js::json_number(progress.percent));
        values.insert("diskSpeed".into(), js::json_number(progress.disk_speed));
        values.insert("downSpeed".into(), js::json_number(progress.down_speed));
        Some(json!({
            "appName": app_name,
            "runner": "gog",
            "status": self.action.as_str(),
            "progress": Value::Object(values),
        }))
    }

    /// The info log line written with the update, under the `Gog` prefix:
    /// `Progress for <title>: <percent>%/<bytes>/<eta> Down: <n>MB/s / Disk: <n>MB/s`.
    pub fn log_line(&self, title: &str) -> Option<String> {
        let p = self.emit.as_ref()?;
        let middle = format!("{}%/{}/{}", js::number_text(p.percent), p.bytes, p.eta);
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
            tails: [String::new(), String::new()],
        }
    }

    /// A run (install, update or repair) is starting: the app gets a fresh parser state (`gog-progress-fresh-state-per-run`).
    /// The pending fields and the held line tails are cleared; the [`ResumeBaselines`], which belong to the runtime and
    /// carry a paused download's total into its resume, stay. The TS kept the five fields for the life of the game
    /// object, so a run stopped part way left its ETA, bytes or percent for the next run's first update.
    pub fn begin_run(&mut self, _action: Action) {
        self.pending = Pending::empty();
        self.tails = [String::new(), String::new()];
    }

    /// One piece of a pipe's output, as the runner read it. The parser reads whole lines (`gog-progress-whole-lines`):
    /// the unterminated tail is held for the next piece, so a value cut by a pipe-read boundary is read once the line
    /// is whole. What is complete goes through [`ProgressState::on_chunk`] as one chunk, in the order the pipes
    /// delivered it. The TS handed the parser whatever a pipe read returned, so a field cut in two was read as two
    /// halves and lost.
    pub fn on_pipe_chunk(
        &mut self,
        action: Action,
        pipe: Pipe,
        piece: &str,
        baselines: &mut ResumeBaselines,
        app: &str,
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
            return ChunkOutcome { action, emit: None };
        };
        let rest = self.tails[at].split_off(end + 1);
        let complete = std::mem::replace(&mut self.tails[at], rest);
        if self.tails[at].len() > MAX_TAIL_BYTES {
            self.tails[at].clear();
        }
        self.on_chunk(action, &complete, baselines, app)
    }

    /// The run is over: what each pipe still holds without a newline is a last line, read as it is.
    pub fn finish_run(
        &mut self,
        action: Action,
        baselines: &mut ResumeBaselines,
        app: &str,
    ) -> Vec<ChunkOutcome> {
        let tails = std::mem::take(&mut self.tails);
        tails
            .into_iter()
            .filter(|tail| !tail.is_empty())
            .map(|tail| self.on_chunk(action, &tail, baselines, app))
            .collect()
    }

    /// The bytes each pipe's tail holds (stdout, stderr).
    pub fn tail_lens(&self) -> [usize; 2] {
        [self.tails[0].len(), self.tails[1].len()]
    }

    /// What the parser still holds after the last chunk (`tmpProgress`).
    pub fn pending(&self) -> &Pending {
        &self.pending
    }

    /// One chunk of gogdl output, in the order it was delivered (either pipe), for the game `app`. `baselines` is the
    /// runtime's [`ResumeBaselines`].
    pub fn on_chunk(
        &mut self,
        action: Action,
        chunk: &str,
        baselines: &mut ResumeBaselines,
        app: &str,
    ) -> ChunkOutcome {
        let progress = &mut self.pending;

        // Ahead of the percent: the first report of a continued download can be in the same chunk.
        if chunk.contains(CONTINUING) {
            baselines.continue_run(app);
        }

        // parse log for percent. A percent of 0 is a value (`gog-progress-zero-is-a-value`; the TS tested
        // `!progress.percent`, so a 0 was read again by every chunk until a later one had a number, and a chunk
        // without the line overwrote it with nothing).
        if progress.percent.is_none() {
            progress.percent = number_or_none(first_capture(loose_progress_re(), chunk));
            // gogdl reports a resumed download's percent against the remaining bytes only; fold the bytes finished
            // before the pause back in.
            if let (Some(parsed), Some(_)) = (parse_gogdl_progress(chunk), progress.percent) {
                progress.percent = Some(baselines.resume_adjusted_percent(app, &parsed));
            }
        }

        // parse log for eta and for game download progress: the last match of a chunk wins, and a later chunk's match
        // replaces a pending one before the update goes out (`gog-progress-last-match-wins`; the TS kept the first
        // match of each until an update reset it, so a chunk that held two reports, or a speed that arrived a report
        // later than the ETA, sent the older figures).
        if let Some(eta) = last_capture(eta_re(), chunk) {
            progress.eta = eta.to_string();
        }
        if let Some(downloaded) = last_capture(downloaded_re(), chunk) {
            progress.bytes = format!("{downloaded}MB");
        }

        // parse log for download speed (a speed of 0 is a value, see the percent above)
        if progress.down_speed.is_none() {
            progress.down_speed = number_or_none(first_capture(down_speed_re(), chunk));
        }

        // parse disk write speed
        if progress.disk_speed.is_none() {
            progress.disk_speed = number_or_none(first_capture(disk_speed_re(), chunk));
        }

        // only send to frontend if all values are updated
        let emit = match (progress.percent, progress.disk_speed, progress.down_speed) {
            (Some(percent), Some(disk_speed), Some(down_speed))
                if !progress.bytes.is_empty() && !progress.eta.is_empty() =>
            {
                let values = ProgressValues {
                    bytes: std::mem::take(&mut progress.bytes),
                    eta: std::mem::take(&mut progress.eta),
                    percent,
                    disk_speed,
                    down_speed,
                };
                *progress = Pending::empty();
                Some(values)
            }
            _ => None,
        };
        ChunkOutcome { action, emit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRESS: &str =
        "[PROGRESS] INFO: = Progress: 12.50 125/1000, Running for: 00:00:01, ETA: 00:00:07\n";
    const BYTES: &str = "[PROGRESS] INFO: = Downloaded: 1.25 MiB, Written: 1.00 MiB\n";
    const SPEEDS: &str = "[PROGRESS] INFO:  + Download\t- 2.50 MiB/s (raw) / 2.50 MiB/s (decompressed)\n[PROGRESS] INFO:  + Disk\t- 1.50 MiB/s (write) / 0.00 MiB/s (read)\n";

    #[test]
    fn a_whole_report_emits_once_and_resets() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        let text = format!("{PROGRESS}{BYTES}{SPEEDS}");
        let outcome = state.on_chunk(Action::Installing, &text, &mut baselines, "7");
        let payload = outcome.payload("7").expect("an update");
        assert_eq!(
            payload,
            json!({
                "appName": "7", "runner": "gog", "status": "installing",
                "progress": {
                    "bytes": "1.25MB", "eta": "00:00:07", "percent": 12.5,
                    "diskSpeed": 1.5, "downSpeed": 2.5
                }
            })
        );
        assert_eq!(
            outcome.log_line("Title").as_deref(),
            Some("Progress for Title: 12.5%/1.25MB/00:00:07 Down: 2.5MB/s / Disk: 1.5MB/s")
        );
        assert_eq!(state.pending(), &Pending::empty());
    }

    #[test]
    fn the_last_eta_and_bytes_of_a_chunk_win_and_a_later_chunk_replaces_a_pending_one() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        let two = format!(
            "{BYTES}[PROGRESS] INFO: = Downloaded: 9.00 MiB, Written: 1.00 MiB\n\
             [PROGRESS] INFO: = Progress: 1.00 1/9, ETA: 00:00:01\n\
             [PROGRESS] INFO: = Progress: 2.00 2/9, ETA: 00:00:02\n"
        );
        state.on_chunk(Action::Installing, &two, &mut baselines, "7");
        assert_eq!(state.pending().bytes, "9.00MB");
        assert_eq!(state.pending().eta, "00:00:02");
        assert_eq!(
            state.pending().percent,
            Some(1.0),
            "the percent keeps its first value"
        );
        state.on_chunk(
            Action::Installing,
            "[PROGRESS] INFO: = Downloaded: 12.50 MiB\n[PROGRESS] ETA: 00:00:03\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().bytes, "12.50MB");
        assert_eq!(state.pending().eta, "00:00:03");
    }

    #[test]
    fn the_percent_and_the_speeds_keep_their_first_match_while_unfilled() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        let two = "[PROGRESS] INFO: = Progress: 3.00 3/100\n[PROGRESS] INFO: = Progress: 4.00 4/100\n\
                   [PROGRESS] INFO:  + Download\t- 1.50 MiB/s\n[PROGRESS] INFO:  + Download\t- 9.00 MiB/s\n";
        state.on_chunk(Action::Installing, two, &mut baselines, "7");
        assert_eq!(state.pending().percent, Some(3.0), "the first match wins");
        assert_eq!(state.pending().down_speed, Some(1.5));
        state.on_chunk(
            Action::Installing,
            "[PROGRESS] INFO: = Progress: 8.00 8/100\n[PROGRESS] INFO:  + Download\t- 7.00 MiB/s\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().percent, Some(3.0), "and is kept");
        assert_eq!(state.pending().down_speed, Some(1.5));
    }

    #[test]
    fn a_zero_is_a_value_kept_until_the_update_goes_out() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        state.on_chunk(
            Action::Installing,
            "[PROGRESS] INFO: = Progress: 0.00 0/1000, Running for: 00:00:00, ETA: 00:00:07\n\
             [PROGRESS] INFO:  + Download\t- 0.00 MiB/s (raw)\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().percent, Some(0.0));
        assert_eq!(state.pending().down_speed, Some(0.0));
        // A chunk without the lines, and one with newer figures, leave the zeros where they are.
        state.on_chunk(Action::Installing, "noise\n", &mut baselines, "7");
        state.on_chunk(
            Action::Installing,
            "[PROGRESS] INFO: = Progress: 5.00 50/1000, ETA: 00:00:06\n\
             [PROGRESS] INFO:  + Download\t- 2.00 MiB/s (raw)\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().percent, Some(0.0));
        assert_eq!(state.pending().down_speed, Some(0.0));
        let outcome = state.on_chunk(
            Action::Installing,
            "[PROGRESS] INFO: = Downloaded: 1.25 MiB, Written: 1.00 MiB\n\
             [PROGRESS] INFO:  + Disk\t- 0.00 MiB/s (write)\n",
            &mut baselines,
            "7",
        );
        let update = outcome.emit.expect("all five are set, zeros included");
        assert_eq!(
            (update.percent, update.down_speed, update.disk_speed),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(state.pending(), &Pending::empty());
    }

    #[test]
    fn a_figure_that_is_not_a_number_is_not_set() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        state.on_chunk(
            Action::Installing,
            "Download\t- 1,50 MiB/s\nDisk\t- ?? MiB/s\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().down_speed, None);
        assert_eq!(state.pending().disk_speed, None);
    }

    #[test]
    fn the_speed_pattern_backtracks_like_js() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        // `(\S+.) MiB` over "12.34  MiB": the group takes the double space's first blank, Number trims it.
        state.on_chunk(
            Action::Installing,
            "Download\t- 12.34  MiB/s\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().down_speed, Some(12.34));
    }

    #[test]
    fn the_resume_fold_counts_the_bytes_finished_before_the_pause() {
        let mut baselines = ResumeBaselines::new();
        let first = GogdlProgress {
            percent: 1.58,
            done: 6_741_368.0,
            total: 425_791_945.0,
        };
        assert_eq!(baselines.resume_adjusted_percent("g", &first), 1.58);
        let resumed = GogdlProgress {
            percent: 50.0,
            done: 209_525_288.0,
            total: 419_050_577.0,
        };
        assert_eq!(baselines.resume_adjusted_percent("g", &resumed), 50.79);
        assert_eq!(baselines.baseline("g"), Some(425_791_945.0));
        baselines.clear_resume_baseline("g");
        assert_eq!(baselines.baseline("g"), None);
        assert_eq!(baselines.resume_adjusted_percent("g", &resumed), 50.0);
    }

    #[test]
    fn a_value_cut_by_a_pipe_read_is_kept_and_read_once() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        let line = "[PROGRESS] INFO: = Downloaded: 123.45 MiB, Written: 18.00 MiB\n";
        let (left, right) = line.split_at(line.find("123").unwrap_or(0) + 2);
        let held = state.on_pipe_chunk(Action::Installing, Pipe::Stderr, left, &mut baselines, "7");
        assert!(held.emit.is_none());
        assert_eq!(state.pending().bytes, "", "the unterminated tail is held");
        state.on_pipe_chunk(Action::Installing, Pipe::Stderr, right, &mut baselines, "7");
        assert_eq!(state.pending().bytes, "123.45MB");
        assert_eq!(state.tail_lens(), [0, 0]);
    }

    #[test]
    fn each_pipe_holds_its_own_tail() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            "ETA: 00:00",
            &mut baselines,
            "7",
        );
        // A whole line on the other pipe does not complete the stderr tail.
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stdout,
            "noise\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().eta, "");
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            ":07\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().eta, "00:00:07");
    }

    #[test]
    fn the_tail_left_at_the_end_of_a_run_is_read_as_a_last_line() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        for chunk in [
            PROGRESS,
            BYTES,
            SPEEDS.split_inclusive('\n').next().unwrap_or(""),
        ] {
            state.on_pipe_chunk(Action::Installing, Pipe::Stderr, chunk, &mut baselines, "7");
        }
        // The Disk line never got its newline.
        let disk = SPEEDS
            .split_inclusive('\n')
            .nth(1)
            .unwrap_or("")
            .trim_end_matches('\n');
        let held = state.on_pipe_chunk(Action::Installing, Pipe::Stderr, disk, &mut baselines, "7");
        assert!(held.emit.is_none());
        let ended = state.finish_run(Action::Installing, &mut baselines, "7");
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].emit.as_ref().map(|e| e.disk_speed), Some(1.5));
        assert_eq!(state.tail_lens(), [0, 0]);
    }

    #[test]
    fn a_pipe_with_no_newline_holds_a_bounded_tail() {
        // T-92-65: an unterminated 1 MiB chunk is dropped, not kept.
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        let big = "x".repeat(1024 * 1024);
        state.on_pipe_chunk(Action::Installing, Pipe::Stdout, &big, &mut baselines, "7");
        assert!(state.tail_lens()[0] <= MAX_TAIL_BYTES);
        // The same after a newline: the tail past the last one is bounded too.
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            &format!("a\n{big}"),
            &mut baselines,
            "7",
        );
        assert!(state.tail_lens()[1] <= MAX_TAIL_BYTES);
        // And the parser still reads the next whole line.
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            "\nETA: 00:00:09\n",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().eta, "00:00:09");
    }

    #[test]
    fn a_run_start_gives_the_app_a_fresh_pending_state_and_keeps_the_baselines() {
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        state.on_chunk(
            Action::Installing,
            &format!("{PROGRESS}{BYTES}"),
            &mut baselines,
            "7",
        );
        state.on_pipe_chunk(
            Action::Installing,
            Pipe::Stderr,
            "ETA: 00:00",
            &mut baselines,
            "7",
        );
        assert_eq!(state.pending().eta, "00:00:07");
        assert_ne!(state.tail_lens(), [0, 0]);
        let baseline = baselines.baseline("7");
        assert!(baseline.is_some());
        // The run stopped part way; the next run starts clean.
        state.begin_run(Action::Installing);
        assert_eq!(state.pending(), &Pending::empty());
        assert_eq!(state.tail_lens(), [0, 0]);
        assert_eq!(
            baselines.baseline("7"),
            baseline,
            "the resume baseline is the runtime's"
        );
        // The first update of the new run carries only the new run's figures.
        let outcome = state.on_chunk(
            Action::Installing,
            &format!("{BYTES}{SPEEDS}[PROGRESS] INFO: = Progress: 40.00 400/1000, ETA: 00:00:01\n"),
            &mut baselines,
            "7",
        );
        let update = outcome.emit.expect("an update");
        assert_eq!((update.eta.as_str(), update.percent), ("00:00:01", 40.0));
    }

    #[test]
    fn the_strict_progress_line_needs_done_and_total() {
        assert_eq!(parse_gogdl_progress("Progress: 12.50 125 /1000"), None);
        assert_eq!(parse_gogdl_progress("Progress: 12 125/1000"), None);
        let parsed = parse_gogdl_progress("x Progress: 12.50 125/1000, y").expect("a match");
        assert_eq!(
            (parsed.percent, parsed.done, parsed.total),
            (12.5, 125.0, 1000.0)
        );
    }
}
