//! Nile's lines: the ERROR-level line, the one error line `import` reads, and the version text (Phase 92.2-13, D-13). Each is
//! the function the op itself calls (92.2 review WR-05), so the parser goldens pin the code that ships. The runner splits a
//! pipe into lines itself; there is no line accumulator here.
//!
//! nile logs `LEVEL [TAG]:<TAB> message` on stderr (`INFO [CLI]:\t Found: ...`, `ERROR [IMPORT]:\t ...`). The
//! TypeScript read exactly one of these shapes: `importGame` matched `/ERROR \[IMPORT]:\t(.*)/` on the run's stderr,
//! and nothing else looked at an ERROR line. `golden/install` pins that: an `ERROR [DOWNLOAD]` line on an install that
//! exits 0 is not a failure (`install-error-line`), and `golden/install` `import-error-line` shows the `[IMPORT]` tag
//! turning an exit-0 import into an error. So this module answers *what a line is* ([`error_line`]) and
//! [`import_error`] answers the one reading the TypeScript had; whether another flow treats an ERROR line as a failure
//! is that flow's decision (92.2-15, install), not a property of the parser. The exit status stays the failure signal
//! (T-92.2-27): a parser never turns a failed run into a success, and it never discards an ERROR line a flow asks for.

use std::sync::OnceLock;

use regex::Regex;

use super::js;

/// An ERROR-level nile line: `ERROR [<tag>]:<TAB><message>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorLine<'a> {
    /// The text between the brackets (`CLI`, `IMPORT`, `DOWNLOAD`).
    pub tag: &'a str,
    /// What follows the tab, as printed (it keeps nile's leading space).
    pub message: &'a str,
}

/// The ERROR-level reading of one line (no terminator), `None` for any other level or a traceback's text. A Python
/// traceback's own `[PYI-1234:ERROR] ...` line is not nile's logger and does not match.
pub fn error_line(line: &str) -> Option<ErrorLine<'_>> {
    let rest = line.strip_prefix("ERROR [")?;
    let (tag, after) = rest.split_once("]:\t")?;
    Some(ErrorLine {
        tag,
        message: after,
    })
}

/// Whether any line of `text` is an ERROR-level line. A flow that wants "an ERROR line is a failure" asks this; the
/// parser itself does not decide (see the module text).
pub fn has_error_line(text: &str) -> bool {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .any(|line| error_line(line).is_some())
}

/// The one import-error pattern: what [`import_error`] reads and what [`super::match_counts`] counts.
pub(crate) fn import_error_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"ERROR \[IMPORT\]:\t([^\n\r\x{2028}\x{2029}]*)")
            .unwrap_or_else(|e| panic!("the import-error pattern does not compile: {e}"))
    })
}

/// `/ERROR \[IMPORT]:\t(.*)/` over a run's stderr (`importGame`): the text after the tab of the first `[IMPORT]` error
/// line, `.` stopping at a JS line terminator, so a `\r` of a CRLF stream is not part of it.
pub fn import_error(stderr: &str) -> Option<String> {
    import_error_re()
        .captures(stderr)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// The version text `nile --version` prints, as the runner hands it to the version probe: stdout with the JS
/// whitespace trimmed off both ends (`1.2.0 Robert Speedwagon`).
pub fn version_text(stdout: &str) -> &str {
    js::trim(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_level_line_is_read_by_tag_and_message() {
        let line = error_line("ERROR [CLI]:\t No games installed").expect("an error line");
        assert_eq!(line.tag, "CLI");
        assert_eq!(line.message, " No games installed");
        assert!(error_line("INFO [CLI]:\t Found: X").is_none());
        assert!(error_line("[PYI-7577:ERROR] Failed to execute script 'cli'").is_none());
        assert!(error_line("ERROR [CLI] no tab").is_none());
        assert!(has_error_line(
            "INFO [CLI]:\t a\r\nERROR [DOWNLOAD]:\t Could not fetch a chunk\r\n"
        ));
        assert!(!has_error_line(
            "INFO [CLI]:\t a\nValueError: Padding is incorrect.\n"
        ));
    }

    #[test]
    fn the_import_error_is_the_text_after_the_tab_up_to_the_line_end() {
        assert_eq!(
            import_error("INFO [CLI]:\t x\nERROR [IMPORT]:\t Game not found in the folder\n")
                .as_deref(),
            Some(" Game not found in the folder")
        );
        // A CRLF stream: the `\r` is a line terminator and is not part of the capture.
        assert_eq!(
            import_error("ERROR [IMPORT]:\t Game not found\r\n").as_deref(),
            Some(" Game not found")
        );
        assert_eq!(import_error("ERROR [DOWNLOAD]:\t not an import line"), None);
    }

    #[test]
    fn the_version_text_is_trimmed() {
        assert_eq!(
            version_text("1.2.0 Robert Speedwagon\r\n"),
            "1.2.0 Robert Speedwagon"
        );
    }
}
