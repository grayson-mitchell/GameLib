//! The nile sign-in probe's classifiers over captured output (Phase 92.2-13, D-13): `classifyNileOutput` for the
//! `list-updates --json` probe and `classifyNileLibrarySync` for the clear-only observer on `library sync`
//! (`signInProbe/classify.ts`). `golden/classify` (59 cases: the TypeScript's test vectors, the cap boundary and the real
//! 92.2-03 transcripts) pins both.
//!
//! The rule is "proven failure only": `expired` comes from one evidence shape (every refresh-failure line, `<marker> <Response
//! [NNN]>`, carries a 400, 401 or 403), every network error, abort or unobserved run is `unknown`, and
//! `healthy` needs positive evidence and is checked last. The library-sync observer can only clear or leave a flag
//! alone, so it never answers `expired`.
//!
//! Both read CAPTURED output ([`OutputCapture`], bounded at [`SIGN_IN_PROBE_OUTPUT_CAP`]), never the runner result's
//! stderr: the runner replaces stderr with `Process exited with code N` on a non-zero exit, so the evidence is gone by
//! then. Output past the cap is dropped, so a 401 line after the cap classifies healthy (pinned by
//! `probe-output-over-the-capture-cap-drops-the-tail`).
//!
//! The classifiers answer a verdict and never echo the text: the output can carry tokens, so this module has no log
//! path (T-49-09).

use std::sync::OnceLock;

use gamelib_signin::SignInProbeOutcome;
use regex::Regex;

/// nile's refresh-failure line (a refresh that came back non-OK; nile carries on with the stale token).
pub const NILE_REFRESH_FAILURE_MARKER: &str = "Failed to refresh the token";
/// The statuses that prove an authentication failure: Amazon answers 400 to a dead refresh token.
pub const NILE_AUTH_FAILURE_STATUSES: [&str; 3] = ["400", "401", "403"];
/// nile 1.2.0 with zero installed games: `list-updates` prints `[]` and `ERROR [CLI]:<TAB> No games installed`, exits
/// 0 and never reaches an auth call. Substring only: the prefix and its whitespace are not pinned.
pub const NILE_NO_GAMES_INSTALLED_MARKER: &str = "No games installed";
/// nile `library api/library.py:133`. Substring only: the prefix and its whitespace are not pinned.
pub const NILE_LIBRARY_SYNC_SUCCESS_MARKER: &str = "Successfully synced the library";
/// The default bound of a sign-in probe's capture (`DEFAULT_OUTPUT_CAPTURE_LIMIT`). Characters.
pub const SIGN_IN_PROBE_OUTPUT_CAP: usize = 64_000;
/// The abort id the probe's `list-updates` run carries (`SIGN_IN_PROBE_ABORT_IDS.nile`).
pub const NILE_PROBE_ABORT_ID: &str = "signin-probe-nile";

/// JS `\s`.
const JS_SPACE: &str = r"[\t\n\x{B}\x{C}\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

/// The marker, white space and `<Response [NNN]>` (JS `\s*` and `\d{3}`), globally: the HTTP status of a failed refresh.
pub(crate) fn refresh_response_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(&format!(
            r"{NILE_REFRESH_FAILURE_MARKER}{JS_SPACE}*<Response \[([0-9]{{3}})\]>"
        ))
        .unwrap_or_else(|e| panic!("the refresh-response pattern does not compile: {e}"))
    })
}

/// What a classifier reads: the captured output and how the run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassifierInput<'a> {
    /// Everything the capture held (stdout and stderr, interleaved).
    pub output: &'a str,
    /// [`OutputCapture::observed`]: false means the capture saw zero chunks, a joined in-flight spawn (the joiner's
    /// `onOutput` never fires), so an empty capture is "we did not see this spawn", not "the spawn was clean".
    pub observed: bool,
    /// The run ended with an error (a non-zero exit, a signal).
    pub errored: bool,
    /// The run was aborted.
    pub aborted: bool,
}

/// `classifyNileOutput`: the `list-updates --json` probe's verdict.
pub fn classify_nile_output(input: ClassifierInput<'_>) -> SignInProbeOutcome {
    if input.aborted || !input.observed {
        return SignInProbeOutcome::Unknown;
    }
    let statuses: Vec<&str> = refresh_response_re()
        .captures_iter(input.output)
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str())
        .collect();
    if !statuses.is_empty() {
        // One non-auth status among the lines (a 5xx, 429, 408) means the failure may have been transient, so it is not
        // a proven authentication failure.
        return if statuses
            .iter()
            .all(|status| NILE_AUTH_FAILURE_STATUSES.contains(status))
        {
            SignInProbeOutcome::Expired
        } else {
            SignInProbeOutcome::Unknown
        };
    }
    // A refresh failure with no `<Response [` is connection-error text.
    if input.output.contains(NILE_REFRESH_FAILURE_MARKER) {
        return SignInProbeOutcome::Unknown;
    }
    // Zero installed games: nile exited before any auth call, so this spawn proves nothing about the credential.
    if input.output.contains(NILE_NO_GAMES_INSTALLED_MARKER) {
        return SignInProbeOutcome::Unknown;
    }
    if input.errored {
        return SignInProbeOutcome::Unknown;
    }
    SignInProbeOutcome::Healthy
}

/// `classifyNileLibrarySync`: the clear-only observer on `library sync`. Answers `Healthy` or `Unknown`, never
/// `Expired`: a failed-then-crashed sync must never clear a flag, and nothing here may latch one.
pub fn classify_nile_library_sync(input: ClassifierInput<'_>) -> SignInProbeOutcome {
    if input.aborted || !input.observed {
        return SignInProbeOutcome::Unknown;
    }
    if input.output.contains(NILE_REFRESH_FAILURE_MARKER) {
        return SignInProbeOutcome::Unknown;
    }
    if input.errored {
        return SignInProbeOutcome::Unknown;
    }
    if input.output.contains(NILE_LIBRARY_SYNC_SUCCESS_MARKER) {
        return SignInProbeOutcome::Healthy;
    }
    SignInProbeOutcome::Unknown
}

/// `createBoundedOutputCapture`: the output of a run held up to a bound, so a chatty child cannot grow memory.
///
/// The TypeScript counted UTF-16 code units (`string.length`); so does this. A chunk that crosses the bound is cut at
/// the bound; a cut that would fall inside a surrogate pair drops that character (a Rust string cannot hold half of
/// one).
#[derive(Debug, Clone)]
pub struct OutputCapture {
    held: String,
    units: usize,
    cap: usize,
    seen: bool,
}

impl OutputCapture {
    /// A capture bounded at [`SIGN_IN_PROBE_OUTPUT_CAP`].
    pub fn new() -> OutputCapture {
        OutputCapture::with_cap(SIGN_IN_PROBE_OUTPUT_CAP)
    }

    pub fn with_cap(cap: usize) -> OutputCapture {
        OutputCapture {
            held: String::new(),
            units: 0,
            cap,
            seen: false,
        }
    }

    /// Feed one raw chunk (stdout or stderr): `seen` is set even by an empty chunk, as in the TypeScript.
    pub fn on_output(&mut self, chunk: &str) {
        self.seen = true;
        let room = self.cap.saturating_sub(self.units);
        if room == 0 {
            return;
        }
        for c in chunk.chars() {
            let width = c.len_utf16();
            if self.units + width > self.cap {
                break;
            }
            self.held.push(c);
            self.units += width;
        }
    }

    pub fn text(&self) -> &str {
        &self.held
    }

    /// True once at least one chunk has arrived, false for a joined spawn.
    pub fn observed(&self) -> bool {
        self.seen
    }
}

impl Default for OutputCapture {
    fn default() -> OutputCapture {
        OutputCapture::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(output: &str) -> ClassifierInput<'_> {
        ClassifierInput {
            output,
            observed: true,
            errored: false,
            aborted: false,
        }
    }

    #[test]
    fn the_markers_are_the_typescripts_constants() {
        assert_eq!(NILE_AUTH_FAILURE_STATUSES, ["400", "401", "403"]);
        assert_eq!(NILE_NO_GAMES_INSTALLED_MARKER, "No games installed");
        assert_eq!(
            NILE_LIBRARY_SYNC_SUCCESS_MARKER,
            "Successfully synced the library"
        );
        assert_eq!(SIGN_IN_PROBE_OUTPUT_CAP, 64_000);
    }

    #[test]
    fn only_an_all_auth_status_refresh_failure_is_expired() {
        let line = |s: &str| format!("{NILE_REFRESH_FAILURE_MARKER} <Response [{s}]>");
        for s in ["400", "401", "403"] {
            assert_eq!(
                classify_nile_output(input(&line(s))),
                SignInProbeOutcome::Expired
            );
        }
        for s in ["408", "429", "500", "503"] {
            assert_eq!(
                classify_nile_output(input(&line(s))),
                SignInProbeOutcome::Unknown
            );
        }
        let mixed = format!("{}\n{}", line("401"), line("503"));
        assert_eq!(
            classify_nile_output(input(&mixed)),
            SignInProbeOutcome::Unknown
        );
        // `\s*` between the marker and the response reads a CRLF too.
        let crlf = format!("{NILE_REFRESH_FAILURE_MARKER}\r\n<Response [401]>");
        assert_eq!(
            classify_nile_output(input(&crlf)),
            SignInProbeOutcome::Expired
        );
    }

    #[test]
    fn nothing_proves_health_without_an_observed_clean_run() {
        assert_eq!(
            classify_nile_output(input("[]")),
            SignInProbeOutcome::Healthy
        );
        let unobserved = ClassifierInput {
            observed: false,
            ..input("")
        };
        assert_eq!(
            classify_nile_output(unobserved),
            SignInProbeOutcome::Unknown
        );
        let aborted = ClassifierInput {
            aborted: true,
            ..input("[]")
        };
        assert_eq!(classify_nile_output(aborted), SignInProbeOutcome::Unknown);
        let errored = ClassifierInput {
            errored: true,
            ..input("[]")
        };
        assert_eq!(classify_nile_output(errored), SignInProbeOutcome::Unknown);
        // The zero-installed run exits 0 before any auth call: not evidence of anything.
        assert_eq!(
            classify_nile_output(input("[]\nERROR [CLI]:\t No games installed\n")),
            SignInProbeOutcome::Unknown
        );
        // An auth failure line decides first, even beside the zero-installed text.
        assert_eq!(
            classify_nile_output(input(&format!(
                "{NILE_REFRESH_FAILURE_MARKER} <Response [401]>\nNo games installed"
            ))),
            SignInProbeOutcome::Expired
        );
    }

    #[test]
    fn a_library_sync_only_ever_clears_and_needs_its_success_marker() {
        assert_eq!(
            classify_nile_library_sync(input(
                "INFO [LIBRARY]:\t Successfully synced the library\n"
            )),
            SignInProbeOutcome::Healthy
        );
        // A sync that logs an ERROR line and exits 0, with no success marker: unknown.
        assert_eq!(
            classify_nile_library_sync(input("ERROR [LIBRARY]:\t Could not sync\n")),
            SignInProbeOutcome::Unknown
        );
        // A 401 refresh failure is `unknown` here, never `expired`: this observer cannot latch.
        assert_eq!(
            classify_nile_library_sync(input(&format!(
                "{NILE_REFRESH_FAILURE_MARKER} <Response [401]>"
            ))),
            SignInProbeOutcome::Unknown
        );
        let errored = ClassifierInput {
            errored: true,
            ..input("Successfully synced the library")
        };
        assert_eq!(
            classify_nile_library_sync(errored),
            SignInProbeOutcome::Unknown
        );
    }

    #[test]
    fn the_capture_drops_output_past_its_bound_and_counts_utf16_units() {
        let mut capture = OutputCapture::with_cap(10);
        assert!(!capture.observed());
        capture.on_output("");
        assert!(capture.observed());
        capture.on_output("12345");
        capture.on_output("6789012345");
        assert_eq!(capture.text(), "1234567890");
        capture.on_output("more");
        assert_eq!(capture.text(), "1234567890");

        // An astral character is two units: it does not fit in one unit of room.
        let mut capture = OutputCapture::with_cap(3);
        capture.on_output("ab\u{1F600}");
        assert_eq!(capture.text(), "ab");
    }
}
