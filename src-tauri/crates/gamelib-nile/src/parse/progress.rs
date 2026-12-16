//! Nile's install and update progress, ported from `onInstallOrUpdateOutput` and `defaultTmpProgress`
//! (`nile/games.ts` 223-295), quirks included (Phase 92.2-13, D-13).
//!
//! The TypeScript read each piece of output the runner handed it, whatever a pipe read returned, with five patterns
//! over that piece alone, and kept the five fields between pieces in `tmpProgress` until all were set:
//!
//! - **Pieces, not lines.** `golden/install` pins what that means on the real 298-piece install capture: the recorded
//!   cut and the per-line cut give 166 updates, one whole piece gives 1, and a cut in the middle of each line gives
//!   none, because no piece holds a whole `Progress:` line and its `ETA:` together. [`ProgressParser::on_chunk`] takes
//!   a piece exactly as the TypeScript did: it does not accumulate lines, so the same cuts give the same updates.
//! - **A mixed first update.** The five fields are filled from different lines, so an update's first progress mixes
//!   them (percent 0.43 with bytes 0.00MB on the real capture). The goldens pin it; it is copied.
//! - **Falsy is not set.** The TypeScript tested `!progress.percent`, `!progress.downSpeed` and `!progress.diskSpeed`,
//!   so a value of 0 was read again by every later piece, and a later piece without the line overwrote it with
//!   nothing. A 0 does count as set when the five fields are checked together (`undefined` and `''` are what is
//!   missing). `bytes` and `eta` are set once (`=== ''`), by the first match of a piece.
//!
//! These are parity, not fixes: the plan's rule (D-13) is that a quirk is copied, its golden lands, and a departure is
//! its own commit with a `deltas.json` entry. None is recorded here. `gamelib-gog`'s parser reads whole lines and takes
//! the last match; that is a departure from its own TypeScript, recorded there, and is not borrowed.

use std::sync::OnceLock;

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
        pub(crate) fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| compile(&$text))
        }
    };
}

// `/Progress: (\d+\.\d+) /m`
pattern!(percent_re, String::from("Progress: ([0-9]+[.][0-9]+) "));
// `/ETA: (\d\d:\d\d:\d\d)/m`
pattern!(
    eta_re,
    String::from("ETA: ([0-9][0-9]:[0-9][0-9]:[0-9][0-9])")
);
// `/Downloaded: (\S+) MiB/m`
pattern!(bytes_re, format!("Downloaded: ({NON_SPACE}+) MiB"));
// `/Download\t- (\S+.) MiB/m`
pattern!(
    down_speed_re,
    format!("Download\\t- ({NON_SPACE}+{DOT}) MiB")
);
// `/Disk\t- (\S+.) MiB/m`
pattern!(disk_speed_re, format!("Disk\\t- ({NON_SPACE}+{DOT}) MiB"));

/// The first capture group of the first match (`String.prototype.match` without `g`).
fn first_capture<'t>(re: &Regex, chunk: &'t str) -> Option<&'t str> {
    re.captures(chunk)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

/// `!Number.isNaN(Number(text)) ? Number(text) : undefined` over an optional capture (`Number(undefined)` is NaN).
fn number_or_none(text: Option<&str>) -> Option<f64> {
    let n = js::to_number(text?);
    (!n.is_nan()).then_some(n)
}

/// JS falsy for a number field that is `undefined` or a number: `undefined` and `0` (a NaN is never held).
fn falsy(value: Option<f64>) -> bool {
    !matches!(value, Some(n) if n != 0.0)
}

/// Which command's output is being read: the status the update carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Installing,
    Updating,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Installing => "installing",
            Action::Updating => "updating",
        }
    }
}

/// One progress update: the five fields, all set.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    /// `0.43`; a value of 0 is a value here.
    pub percent: f64,
    /// `00:04:46`.
    pub eta: String,
    /// `32.37MB`: the captured text and the unit the TypeScript appended.
    pub bytes: String,
    /// MiB/s written to the TypeScript's `downSpeed`.
    pub down_speed: f64,
    /// MiB/s written to the TypeScript's `diskSpeed`.
    pub disk_speed: f64,
}

impl Progress {
    /// The `progress` object of the update as `JSON.stringify` would write it (a non-finite number is `null`).
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("bytes".into(), Value::from(self.bytes.clone()));
        map.insert("eta".into(), Value::from(self.eta.clone()));
        map.insert("percent".into(), js::json_number(self.percent));
        map.insert("diskSpeed".into(), js::json_number(self.disk_speed));
        map.insert("downSpeed".into(), js::json_number(self.down_speed));
        Value::Object(map)
    }

    /// The `GameStatus` the frontend gets: `{ appName, runner: "nile", status, progress }`.
    pub fn payload(&self, app_name: &str, action: Action) -> Value {
        json!({
            "appName": app_name,
            "runner": "nile",
            "status": action.as_str(),
            "progress": self.to_value(),
        })
    }

    /// The info log line written with the update, under the `Nile` prefix:
    /// `Progress for <title>: <percent>%/<bytes>/<eta> Down: <n>MB/s / Disk: <n>MB/s`.
    pub fn log_line(&self, title: &str) -> String {
        let middle = format!(
            "{}%/{}/{}",
            gamelib_store::json::js_number_text(self.percent),
            self.bytes,
            self.eta
        );
        format!(
            "Progress for {title}: {} Down: {}MB/s / Disk: {}MB/s",
            js::trim(&middle),
            gamelib_store::json::js_number_text(self.down_speed),
            gamelib_store::json::js_number_text(self.disk_speed)
        )
    }
}

/// `tmpProgress`: the fields found so far. `None` and `""` are the TypeScript's `undefined` and `''`.
#[derive(Debug, Clone, Default, PartialEq)]
struct Pending {
    percent: Option<f64>,
    eta: String,
    bytes: String,
    down_speed: Option<f64>,
    disk_speed: Option<f64>,
}

/// The stateful progress parser of one game object: feed it each piece of output as the runner delivers it, and it
/// answers an update when the five fields are set. The state lives as long as the parser, as `tmpProgress` lived as
/// long as the TypeScript's game object: a run stopped part way leaves its fields for the next run's first update
/// (`install-resumed` pins the 142 updates that follow).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgressParser {
    pending: Pending,
}

impl ProgressParser {
    pub fn new() -> ProgressParser {
        ProgressParser::default()
    }

    /// One piece of output, both pipes alike (the TypeScript's `onOutput(data)`). `Some` is the update to send; the
    /// fields have already been reset for the next one.
    pub fn on_chunk(&mut self, chunk: &str) -> Option<Progress> {
        let progress = &mut self.pending;

        // parse log for percent (`!progress.percent`: a 0 is read again)
        if falsy(progress.percent) {
            progress.percent = number_or_none(first_capture(percent_re(), chunk));
        }

        // parse log for eta
        if progress.eta.is_empty() {
            progress.eta = first_capture(eta_re(), chunk)
                .unwrap_or_default()
                .to_string();
        }

        // parse log for game download progress
        if progress.bytes.is_empty() {
            progress.bytes = first_capture(bytes_re(), chunk)
                .map(|bytes| format!("{bytes}MB"))
                .unwrap_or_default();
        }

        // parse log for download speed (`!progress.downSpeed`)
        if falsy(progress.down_speed) {
            progress.down_speed = number_or_none(first_capture(down_speed_re(), chunk));
        }

        // parse disk write speed (`!progress.diskSpeed`)
        if falsy(progress.disk_speed) {
            progress.disk_speed = number_or_none(first_capture(disk_speed_re(), chunk));
        }

        // only send to frontend if all values are updated
        match (progress.percent, progress.down_speed, progress.disk_speed) {
            (Some(percent), Some(down_speed), Some(disk_speed))
                if !progress.eta.is_empty() && !progress.bytes.is_empty() =>
            {
                let update = Progress {
                    percent,
                    eta: std::mem::take(&mut progress.eta),
                    bytes: std::mem::take(&mut progress.bytes),
                    down_speed,
                    disk_speed,
                };
                self.pending = Pending::default();
                Some(update)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row of [`JS_SOURCES`]: the key, the live pattern and the documented JS source.
    type JsSource = (&'static str, fn() -> &'static Regex, &'static str);

    /// The five patterns as the TypeScript wrote them (`nile/games.ts`, deleted in 92.3-18): each JS regex's source. This is code, not
    /// the comment above each `pattern!`, so `meta/__tests__/nileRedact.test.ts` pins its `PARSER_REGEXES` against it with comments
    /// stripped, and [`the_documented_js_patterns_capture_what_the_live_patterns_capture`] holds each to the live pattern
    /// (92.3 WR-13: a comment-only pin let the live pattern and its documentation drift apart).
    const JS_SOURCES: [JsSource; 5] = [
        ("percent", percent_re, r"Progress: (\d+\.\d+) "),
        ("eta", eta_re, r"ETA: (\d\d:\d\d:\d\d)"),
        ("bytes", bytes_re, r"Downloaded: (\S+) MiB"),
        ("downSpeed", down_speed_re, r"Download\t- (\S+.) MiB"),
        ("diskSpeed", disk_speed_re, r"Disk\t- (\S+.) MiB"),
    ];

    /// ASCII probes, the real line shapes and near misses. Over ASCII without `\r` the JS classes (`\d`, `\S`, `.`) and the
    /// `regex` crate's agree, so the documented source compiled here captures exactly what the JS regex did.
    const PROBES: &[&str] = &[
        "INFO [PROGRESS]:\t = Progress: 0.43 1000/9000, Running for: 00:00:01, ETA: 00:04:46",
        "INFO [PROGRESS]:\t = Progress: 100.00 9000/9000, Running for: 00:10:00, ETA: 00:00:00",
        "Progress: 12 1/2",
        "Progress: 1.5x ",
        "ETA: 1:02:03",
        "ETA: 01:02",
        "INFO [PROGRESS]:\t = Downloaded: 32.37 MiB, Written: 30.00 MiB",
        "Downloaded:  MiB",
        "Downloaded: 1.0MiB",
        "INFO [PROGRESS]:\t  + Download\t- 19.05 MiB/s",
        "INFO [PROGRESS]:\t  + Disk\t- 18.50 MiB/s",
        "Download - 19.05 MiB/s",
        "Disk\t- 7 MiB/s",
        "Disk\t- x MiB",
        "",
    ];

    /// A JS regex source in this crate's terms: JS `\d` is ASCII `[0-9]`, `\S` is [`NON_SPACE`] and an unescaped `.` is [`DOT`] (the
    /// crate is built without Unicode Perl classes); every other escape and character is the same in both.
    fn from_js(js: &str) -> String {
        let mut out = String::new();
        let mut chars = js.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('d') => out.push_str("[0-9]"),
                    Some('S') => out.push_str(NON_SPACE),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                },
                '.' => out.push_str(DOT),
                other => out.push(other),
            }
        }
        out
    }

    #[test]
    fn the_documented_js_patterns_capture_what_the_live_patterns_capture() {
        for (name, live, js) in JS_SOURCES {
            let documented = Regex::new(&from_js(js)).unwrap_or_else(|e| panic!("{name}: {e}"));
            for probe in PROBES {
                assert_eq!(
                    first_capture(live(), probe),
                    first_capture(&documented, probe),
                    "{name} on {probe:?}"
                );
            }
            // Not vacuous: every pattern captures on at least one probe.
            assert!(
                PROBES.iter().any(|p| first_capture(live(), p).is_some()),
                "{name} captures nothing"
            );
        }
    }

    const LINES: &str =
        "INFO [PROGRESS]:\t = Progress: 0.43 1000/9000, Running for: 00:00:01, ETA: 00:04:46\n\
        INFO [PROGRESS]:\t = Downloaded: 32.37 MiB, Written: 30.00 MiB\n\
        INFO [PROGRESS]:\t  + Download\t- 19.05 MiB/s\n\
        INFO [PROGRESS]:\t  + Disk\t- 18.50 MiB/s\n";

    #[test]
    fn a_piece_holding_every_line_is_one_update() {
        let mut parser = ProgressParser::new();
        let update = parser.on_chunk(LINES).expect("an update");
        assert_eq!(update.percent, 0.43);
        assert_eq!(update.eta, "00:04:46");
        assert_eq!(update.bytes, "32.37MB");
        assert_eq!(update.down_speed, 19.05);
        assert_eq!(update.disk_speed, 18.5);
        assert_eq!(
            update.log_line("Game"),
            "Progress for Game: 0.43%/32.37MB/00:04:46 Down: 19.05MB/s / Disk: 18.5MB/s"
        );
        // Reset after the update: the same piece fills it again.
        assert!(parser.on_chunk(LINES).is_some());
    }

    #[test]
    fn fields_found_in_different_pieces_make_a_mixed_update() {
        let mut parser = ProgressParser::new();
        let mut lines = LINES.split_inclusive('\n');
        assert!(parser.on_chunk(lines.next().unwrap()).is_none());
        assert!(parser.on_chunk(lines.next().unwrap()).is_none());
        assert!(parser.on_chunk(lines.next().unwrap()).is_none());
        let update = parser.on_chunk(lines.next().unwrap()).expect("an update");
        assert_eq!(update.percent, 0.43);
        assert_eq!(update.bytes, "32.37MB");
    }

    #[test]
    fn a_cut_in_the_middle_of_every_line_gives_nothing() {
        // The `split-mid-line` shape: no piece holds a whole figure with its unit.
        let mut parser = ProgressParser::new();
        for line in LINES.split_inclusive('\n') {
            let cut = line.len() / 2;
            assert!(parser.on_chunk(&line[..cut]).is_none());
            assert!(parser.on_chunk(&line[cut..]).is_none());
        }
    }

    #[test]
    fn a_zero_is_a_value_when_the_fields_are_checked_and_is_read_again_by_the_next_piece() {
        let zero = "Progress: 0.00 0/9, ETA: 00:00:00\nDownloaded: 0.00 MiB\nDownload\t- 0.00 MiB/s\nDisk\t- 0.00 MiB/s\n";
        let mut parser = ProgressParser::new();
        let update = parser.on_chunk(zero).expect("a zero update");
        assert_eq!(update.percent, 0.0);
        assert_eq!(update.down_speed, 0.0);

        // A 0 left pending is overwritten by a later piece without the line (`!progress.percent`).
        let mut parser = ProgressParser::new();
        assert!(parser.on_chunk("Progress: 0.00 0/9\n").is_none());
        assert_eq!(parser.pending.percent, Some(0.0));
        assert!(parser.on_chunk("nothing here\n").is_none());
        assert_eq!(parser.pending.percent, None);
    }

    #[test]
    fn the_speed_pattern_needs_two_characters_before_the_unit() {
        // `(\S+.) MiB`: one character cannot satisfy `\S+` and `.` both.
        let mut parser = ProgressParser::new();
        parser.on_chunk("Download\t- 5 MiB/s\n");
        assert_eq!(parser.pending.down_speed, None);
        parser.on_chunk("Download\t- 12.5 MiB/s\n");
        assert_eq!(parser.pending.down_speed, Some(12.5));
    }

    #[test]
    fn a_crlf_stream_reads_the_same() {
        let crlf = LINES.replace('\n', "\r\n");
        let mut parser = ProgressParser::new();
        assert_eq!(
            parser.on_chunk(&crlf),
            ProgressParser::new().on_chunk(LINES)
        );
    }

    #[test]
    fn the_payload_is_the_game_status_the_frontend_gets() {
        let mut parser = ProgressParser::new();
        let update = parser.on_chunk(LINES).expect("an update");
        assert_eq!(
            update.payload("app-1", Action::Updating),
            json!({
                "appName": "app-1",
                "runner": "nile",
                "status": "updating",
                "progress": {
                    "bytes": "32.37MB",
                    "eta": "00:04:46",
                    "percent": 0.43,
                    "diskSpeed": 18.5,
                    "downSpeed": 19.05,
                },
            })
        );
    }
}
