//! The helper's stderr line grammar and the line relay, ported from `helperSpawn.ts` (D-02).
//!
//! `bridge_helper.c` announces its state on stderr as `[<ts>] <CAT>   <message>` lines (`logts` pads the
//! category to six columns, so `READY` is followed by two spaces). The backend reads three of them:
//!
//! - `LISTEN 127.0.0.1:<port> appid=<id> mode=<m>`: the loopback port to probe;
//! - `READY  init=ok|failed|dylib-missing appid=<id>`: the one terminal "now serving" marker;
//! - `INIT   InitFlat failed r=<n> err=<text> appid=<id> (is Steam running + signed in?) -- ...`: why init failed.
//!
//! A line counts only when its own `appid` equals the id THIS spawn was started with (`480` for the
//! identity-only fallback), and a LISTEN port only inside 1024..=65535 (T-51-05, T-k6o-01 carried as T-96-04).
//! The own-stream rule (a line from another helper's pipe never counts) is the spawner's (96-04).
//!
//! The patterns use `[0-9]` where the TS source has `\d` (JS `\d` is ASCII-only, Unicode `\d` is wider) and
//! search unanchored, as JS `exec` does. Everything here is pure and OS-independent.

use std::sync::OnceLock;

use regex::Regex;

pub use gamelib_core::process::Pipe;

/// The lowest port a LISTEN line may announce (the ephemeral/registered range, never a privileged port).
const MIN_EPHEMERAL_PORT: u16 = 1024;

/// What the helper's READY line says its `SteamAPI_InitFlat` came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitOutcome {
    /// `init=ok`.
    Ok,
    /// `init=failed`.
    Failed,
    /// `init=dylib-missing`: no `libsteam_api.dylib` (Steam not installed).
    DylibMissing,
}

/// The Steam-state cause behind an `InitFlat` failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitFlatCause {
    /// Mac Steam is not running.
    SteamNotRunning,
    /// Mac Steam is running with no signed-in account.
    SteamNotSignedIn,
    /// Anything else, or no INIT line at all: not transient, never retried.
    Other,
}

/// The log level a relayed helper line is written at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayLevel {
    /// The helper's stdout.
    Info,
    /// The helper's stderr.
    Warn,
}

fn listen_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"LISTEN 127\.0\.0\.1:([0-9]+) appid=([0-9]+)").expect("LISTEN pattern compiles")
    })
}

fn ready_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"READY {2}init=(ok|failed|dylib-missing) appid=([0-9]+)")
            .expect("READY pattern compiles")
    })
}

fn init_failed_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // JS `.` excludes the four line terminators; Rust's excludes only `\n`, so name the set.
        Regex::new(
            "InitFlat failed r=-?[0-9]+ err=([^\\n\\r\\u{2028}\\u{2029}]*?) appid=([0-9]+) \\(is Steam running",
        )
        .expect("INIT pattern compiles")
    })
}

/// The port of a `LISTEN 127.0.0.1:<port> appid=<id>` line, only when the id equals `expected_app_id` and
/// the port is an integer in 1024..=65535.
pub fn parse_listen(line: &str, expected_app_id: &str) -> Option<u16> {
    let caps = listen_re().captures(line)?;
    if &caps[2] != expected_app_id {
        return None;
    }
    // A capture too long for a u16 would be above 65535 in JS too.
    let port: u16 = caps[1].parse().ok()?;
    (port >= MIN_EPHEMERAL_PORT).then_some(port)
}

/// The outcome of a `READY  init=<outcome> appid=<id>` line, only when the id equals `expected_app_id`.
pub fn parse_ready(line: &str, expected_app_id: &str) -> Option<InitOutcome> {
    let caps = ready_re().captures(line)?;
    if &caps[2] != expected_app_id {
        return None;
    }
    match &caps[1] {
        "ok" => Some(InitOutcome::Ok),
        "failed" => Some(InitOutcome::Failed),
        "dylib-missing" => Some(InitOutcome::DylibMissing),
        _ => None,
    }
}

/// The `err=` text of an `InitFlat failed` line, captured lazily up to the fixed
/// ` appid=<id> (is Steam running` marker, only when the id equals `expected_app_id`.
pub fn parse_init_failed(line: &str, expected_app_id: &str) -> Option<String> {
    let caps = init_failed_re().captures(line)?;
    if &caps[2] != expected_app_id {
        return None;
    }
    Some(caps[1].to_string())
}

/// Maps the helper's `InitFlat` err text to a Steam-state cause (texts measured live, 261026-k6o). Anything
/// else, or no text, is [`InitFlatCause::Other`].
pub fn classify_init_flat_error(err: Option<&str>) -> InitFlatCause {
    match err {
        None | Some("") => InitFlatCause::Other,
        Some(e) if e.contains("Could not determine Steam client install directory") => {
            InitFlatCause::SteamNotRunning
        }
        Some(e) if e.contains("ConnectToGlobalUser failed") => InitFlatCause::SteamNotSignedIn,
        Some(_) => InitFlatCause::Other,
    }
}

/// Exactly the characters JS `String.prototype.trim` strips: WhiteSpace plus LineTerminator. U+0085 is not
/// among them (it is whitespace to Rust's `char::is_whitespace`, not to JS). Copied from `gamelib-log`'s
/// `format::is_js_space`, which this crate does not depend on.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// JS `trim`: strips the JS whitespace set from both ends.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// The most a [`LineRelay`] carries for a line whose newline has not arrived (96 IN-06).
const LINE_CARRY_MAX: usize = 64 * 1024;

/// Reassembles lines across chunks, as `createLineRelay` does: complete lines are emitted, the trailing
/// partial line is carried, and [`LineRelay::flush`] emits it when stdio closes. No timers, no handles.
///
/// The carry is capped (96 IN-06): a partial line longer than 64 KiB is emitted in pieces of at most that size,
/// each ending on a character boundary, so output with no newline cannot grow the relay and no byte is dropped.
#[derive(Debug, Default)]
pub struct LineRelay {
    carry: String,
}

impl LineRelay {
    /// An empty relay.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends `chunk`, splits on `\n` exactly as JS `split('\n')` does, and returns the complete lines, then any
    /// pieces cut from an over-long last one. What is left of the last piece is carried.
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        self.carry.push_str(chunk);
        let mut parts: Vec<&str> = self.carry.split('\n').collect();
        let mut rest = parts.pop().unwrap_or("");
        let mut lines: Vec<String> = parts.into_iter().map(str::to_string).collect();
        while rest.len() > LINE_CARRY_MAX {
            let mut at = LINE_CARRY_MAX;
            while !rest.is_char_boundary(at) {
                at -= 1;
            }
            let (piece, tail) = rest.split_at(at);
            lines.push(piece.to_string());
            rest = tail;
        }
        self.carry = rest.to_string();
        lines
    }

    /// The carried partial line, if any (an empty carry emits nothing).
    pub fn flush(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.carry);
        (!rest.is_empty()).then_some(rest)
    }
}

/// The text and level one helper line is logged at: `bridge helper [<appId>]: <trimmed>` (the D-02 census
/// contract reads it from `gamelib.log`), at Info for stdout and Warn for stderr. A line that is empty after
/// the JS trim yields nothing.
pub fn relay_line(app_id: &str, pipe: Pipe, line: &str) -> Option<(RelayLevel, String)> {
    let trimmed = js_trim(line);
    if trimmed.is_empty() {
        return None;
    }
    let level = match pipe {
        Pipe::Stdout => RelayLevel::Info,
        Pipe::Stderr => RelayLevel::Warn,
    };
    Some((level, format!("bridge helper [{app_id}]: {trimmed}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTEN: &str = "[2026-11-29T12:00:00Z] LISTEN 127.0.0.1:64321 appid=206060 mode=full";
    const INIT_FAILED: &str = "[2026-11-29T12:00:00Z] INIT   InitFlat failed r=1 err=ConnectToGlobalUser failed appid=206060 (is Steam running + signed in?) -- serving HEALTH/HELLO only until a real session is live";

    #[test]
    fn listen_needs_the_expected_app_id_and_a_port_in_range() {
        assert_eq!(parse_listen(LISTEN, "206060"), Some(64321));
        assert_eq!(parse_listen(LISTEN, "480"), None);
        let at = |port: &str| format!("[ts] LISTEN 127.0.0.1:{port} appid=206060 mode=full");
        assert_eq!(parse_listen(&at("80"), "206060"), None);
        assert_eq!(parse_listen(&at("1023"), "206060"), None);
        assert_eq!(parse_listen(&at("1024"), "206060"), Some(1024));
        assert_eq!(parse_listen(&at("65535"), "206060"), Some(65535));
        assert_eq!(parse_listen(&at("65536"), "206060"), None);
        assert_eq!(parse_listen(&at("70000"), "206060"), None);
        assert_eq!(parse_listen(&at("99999999999999999999"), "206060"), None);
        // JS Number("00080") is 80, so a zero-padded low port is refused too.
        assert_eq!(parse_listen(&at("00080"), "206060"), None);
    }

    #[test]
    fn listen_matches_ascii_digits_only() {
        // Arabic-Indic digits are `\d` in a Unicode-aware engine, never in JS.
        let line = "[ts] LISTEN 127.0.0.1:\u{0664}\u{0663}\u{0662}\u{0661}\u{0660} appid=206060";
        assert_eq!(parse_listen(line, "206060"), None);
    }

    #[test]
    fn ready_needs_two_spaces_and_the_exact_app_id() {
        assert_eq!(
            parse_ready("[ts] READY  init=ok appid=206060", "206060"),
            Some(InitOutcome::Ok)
        );
        assert_eq!(
            parse_ready("[ts] READY  init=failed appid=206060", "206060"),
            Some(InitOutcome::Failed)
        );
        assert_eq!(
            parse_ready("[ts] READY  init=dylib-missing appid=206060", "206060"),
            Some(InitOutcome::DylibMissing)
        );
        assert_eq!(
            parse_ready("[ts] READY init=ok appid=206060", "206060"),
            None
        );
        assert_eq!(
            parse_ready("[ts] READY   init=ok appid=206060", "206060"),
            None
        );
        // A longer id that merely starts with the expected one is another app.
        assert_eq!(
            parse_ready("[ts] READY  init=ok appid=2060601", "206060"),
            None
        );
        assert_eq!(parse_ready("[ts] READY  init=ok appid=206060", "480"), None);
        assert_eq!(
            parse_ready("[ts] READY  init=maybe appid=206060", "206060"),
            None
        );
    }

    #[test]
    fn ready_before_any_listen_still_parses() {
        // The parsers are independent per line: no state ties READY to a prior LISTEN.
        assert_eq!(
            parse_ready("[ts] READY  init=ok appid=206060", "206060"),
            Some(InitOutcome::Ok)
        );
        assert_eq!(
            parse_listen("[ts] READY  init=ok appid=206060", "206060"),
            None
        );
    }

    #[test]
    fn init_failed_captures_the_err_text() {
        assert_eq!(
            parse_init_failed(INIT_FAILED, "206060").as_deref(),
            Some("ConnectToGlobalUser failed")
        );
        let negative = "[ts] INIT   InitFlat failed r=-1 err=Could not determine Steam client install directory appid=206060 (is Steam running + signed in?)";
        assert_eq!(
            parse_init_failed(negative, "206060").as_deref(),
            Some("Could not determine Steam client install directory")
        );
        assert_eq!(parse_init_failed(INIT_FAILED, "480"), None);
        assert_eq!(parse_init_failed(LISTEN, "206060"), None);
    }

    #[test]
    fn init_failed_capture_is_lazy_up_to_the_first_marker() {
        let line = "InitFlat failed r=1 err=a appid=1 b appid=206060 (is Steam running + x";
        assert_eq!(
            parse_init_failed(line, "206060").as_deref(),
            Some("a appid=1 b")
        );
        // The lazy group stops at the first marker; a mismatching id there is None, as in JS.
        let line = "InitFlat failed r=1 err=x appid=1 (is Steam running";
        assert_eq!(parse_init_failed(line, "206060"), None);
    }

    #[test]
    fn classify_maps_the_measured_texts() {
        assert_eq!(
            classify_init_flat_error(Some("Could not determine Steam client install directory")),
            InitFlatCause::SteamNotRunning
        );
        assert_eq!(
            classify_init_flat_error(Some("ConnectToGlobalUser failed")),
            InitFlatCause::SteamNotSignedIn
        );
        assert_eq!(
            classify_init_flat_error(Some("something else")),
            InitFlatCause::Other
        );
        assert_eq!(classify_init_flat_error(Some("")), InitFlatCause::Other);
        assert_eq!(classify_init_flat_error(None), InitFlatCause::Other);
    }

    #[test]
    fn relay_reassembles_a_line_split_over_two_chunks() {
        let mut relay = LineRelay::new();
        assert_eq!(relay.push("abc\ndef"), vec!["abc".to_string()]);
        assert_eq!(relay.push("\n"), vec!["def".to_string()]);
        assert_eq!(relay.flush(), None);
    }

    #[test]
    fn relay_carries_a_partial_and_flush_emits_it_once() {
        let mut relay = LineRelay::new();
        assert!(relay.push("par").is_empty());
        assert!(relay.push("tial").is_empty());
        assert_eq!(relay.flush().as_deref(), Some("partial"));
        assert_eq!(relay.flush(), None);
    }

    /// 96 IN-06: output with no newline is never held past the cap, and no byte of it is lost.
    #[test]
    fn relay_carries_at_most_the_cap_of_a_line_with_no_newline() {
        const CAP: usize = 64 * 1024;
        let mut relay = LineRelay::new();
        assert!(
            relay.push(&"a".repeat(CAP)).is_empty(),
            "the cap itself is carried"
        );
        assert_eq!(relay.flush().map(|rest| rest.len()), Some(CAP));

        let pieces = relay.push(&"a".repeat(CAP + 1));
        assert_eq!(pieces.iter().map(String::len).collect::<Vec<_>>(), [CAP]);
        assert_eq!(relay.flush().as_deref(), Some("a"));

        let long: String = ('a'..='z').cycle().take(3 * CAP + 500).collect();
        let mut pieces = relay.push(&long[..10]);
        pieces.extend(relay.push(&long[10..]));
        assert!(pieces.iter().all(|piece| piece.len() <= CAP));
        let rest = relay.flush().unwrap_or_default();
        assert!(rest.len() <= CAP);
        assert_eq!(pieces.concat() + &rest, long);
    }

    #[test]
    fn relay_does_not_split_a_multibyte_character_at_the_cap() {
        const CAP: usize = 64 * 1024;
        let mut relay = LineRelay::new();
        let head = "a".repeat(CAP - 1);
        let pieces = relay.push(&format!("{head}\u{e9}b"));
        assert_eq!(pieces, [head]);
        assert_eq!(relay.flush().as_deref(), Some("\u{e9}b"));
    }

    #[test]
    fn relay_keeps_empty_lines_for_the_caller_to_skip() {
        let mut relay = LineRelay::new();
        assert_eq!(
            relay.push("a\n\nb\n"),
            vec!["a".to_string(), String::new(), "b".to_string()]
        );
        assert_eq!(relay.flush(), None);
    }

    #[test]
    fn relay_line_formats_the_census_text_and_level() {
        assert_eq!(
            relay_line("206060", Pipe::Stderr, "  HELLO  shim attached  "),
            Some((
                RelayLevel::Warn,
                "bridge helper [206060]: HELLO  shim attached".to_string()
            ))
        );
        assert_eq!(
            relay_line("206060", Pipe::Stdout, "hi"),
            Some((RelayLevel::Info, "bridge helper [206060]: hi".to_string()))
        );
    }

    #[test]
    fn relay_line_skips_empty_and_whitespace_only_lines() {
        assert_eq!(relay_line("1", Pipe::Stderr, ""), None);
        assert_eq!(relay_line("1", Pipe::Stderr, " \t\r\u{00A0}\u{FEFF}"), None);
    }

    #[test]
    fn js_trim_keeps_u0085() {
        // JS `trim` does not strip U+0085, though Rust's `trim` does.
        assert_eq!(js_trim("\u{0085}"), "\u{0085}");
        assert_eq!(
            relay_line("1", Pipe::Stderr, "\u{0085}"),
            Some((RelayLevel::Warn, "bridge helper [1]: \u{0085}".to_string()))
        );
        assert_eq!(js_trim("\u{2028}x\u{3000}"), "x");
    }
}
