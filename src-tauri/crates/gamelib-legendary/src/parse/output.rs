//! The one-shot checks the flows run over a finished command's output (not chunk-stateful): the error lines of
//! an import, the failure test of `egl-sync`, the memory-error retry trigger of an install, and the failed
//! sign-in line of `auth` (the last for 91.1, where login moves to Rust). Each is the TypeScript's test over
//! the same text, so a transcript's `parserMatchCounts` and `golden/*` agree with the Rust.

use super::js::is_js_line_terminator;

/// What `res.stderr.match(/^.*ERROR:.*$/gm)` finds (games.ts, `import`): every line that contains `ERROR:`,
/// without its terminator. With the `m` flag `^` and `$` sit at JS line terminators (`\n`, `\r`, ` `,
/// ` `), and `.` stops at them, so a match is exactly one whole line; `\r\n` is two terminators with an
/// empty line between, which never holds `ERROR:`.
pub fn import_error_lines(stderr: &str) -> Vec<&str> {
    stderr
        .split(is_js_line_terminator)
        .filter(|line| line.contains("ERROR:"))
        .collect()
}

/// `errorMatch`, the error lines of the import flow: the matches joined with a newline, where the TS joined them with
/// nothing (`?.join('')`) and two errors ran together (`legendary-import-error-lines-are-newline-joined`, 91.2-22).
pub fn import_error_text(stderr: &str) -> String {
    import_error_lines(stderr).join("\n")
}

/// `toggle-sync`: a failure is a stderr line legendary logged at error level, which is `[<logger>] ERROR: <message>` (the
/// logger is `cli`, `Core` and so on). The TS took the word `ERROR` or `error` anywhere in stderr for a failure, so a
/// sync that worked turned into `Error` whenever a line merely held the word (a path, a warning about a retried error);
/// see `legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure`.
pub fn egl_sync_failed(stderr: &str) -> bool {
    stderr.lines().any(is_error_level_line)
}

/// Whether one line is legendary's error-level record: a bracketed logger name, then `ERROR:`.
fn is_error_level_line(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('[') else {
        return false;
    };
    rest.split_once(']').is_some_and(|(logger, after)| {
        !logger.contains('[') && after.trim_start().starts_with("ERROR:")
    })
}

/// `install` retries with `--max-shared-memory 5000` when stderr holds `MemoryError:`.
pub fn is_memory_error(stderr: &str) -> bool {
    stderr.contains("MemoryError:")
}

/// `auth --code` (user.ts): stderr holds `ERROR: Logging in ` (with the trailing space), which is the failed
/// sign-in text to show.
pub fn auth_login_failed(stderr: &str) -> bool {
    stderr.contains("ERROR: Logging in ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_error_lines_are_whole_lines_with_no_terminator() {
        let stderr = "[cli] INFO: ok\n[cli] ERROR: first\r\nplain\n[Core] ERROR: second";
        assert_eq!(
            import_error_lines(stderr),
            vec!["[cli] ERROR: first", "[Core] ERROR: second"]
        );
        assert_eq!(
            import_error_text(stderr),
            "[cli] ERROR: first\n[Core] ERROR: second"
        );
        assert_eq!(import_error_text("nothing here"), "");
    }

    #[test]
    fn a_lone_carriage_return_and_the_unicode_separators_end_a_line() {
        assert_eq!(
            import_error_lines("a ERROR: x\ry ERROR: z\u{2028}b\u{2029}ERROR:"),
            vec!["a ERROR: x", "y ERROR: z", "ERROR:"]
        );
    }

    #[test]
    fn egl_sync_fails_only_on_an_error_level_line_not_on_the_word() {
        // A failure is legendary's own error record, whichever logger wrote it, wherever it falls in stderr.
        assert!(egl_sync_failed("[cli] ERROR: could not read the manifests"));
        assert!(egl_sync_failed(
            "[cli] INFO: start\n[Core] ERROR: x\n[cli] INFO: end"
        ));
        assert!(egl_sync_failed("  [api] ERROR:no space"));
        assert!(egl_sync_failed("[cli] INFO: a\r\n[cli] ERROR: x\r\n"));
        // The word alone is not one: a path, a warning about a retried error, another case, no logger.
        assert!(!egl_sync_failed("an error was printed by a helper"));
        assert!(!egl_sync_failed(
            "[cli] INFO: Terror of the Deep, ERROR_CODE 0"
        ));
        assert!(!egl_sync_failed("[cli] WARNING: retrying after an error"));
        assert!(!egl_sync_failed("[cli] INFO: wrote ERROR: x to the log"));
        assert!(!egl_sync_failed("ERROR: x"));
        assert!(!egl_sync_failed("[cli] Error: x"));
        assert!(!egl_sync_failed(""));
    }

    #[test]
    fn the_substring_checks_are_case_sensitive() {
        assert!(is_memory_error("Traceback\nMemoryError: out"));
        assert!(!is_memory_error("MemoryError"));
        assert!(auth_login_failed("[cli] ERROR: Logging in failed"));
        assert!(!auth_login_failed("ERROR: Logging in"));
    }
}
