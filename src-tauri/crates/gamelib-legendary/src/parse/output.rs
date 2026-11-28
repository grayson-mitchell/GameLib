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

/// `errorMatch`: the matches joined with NO separator (`?.join('') ?? ''`), which the import flow appends to the
/// result's error. Copied as the TS has it; see `legendary-import-error-lines-are-joined-with-no-separator`.
pub fn import_error_text(stderr: &str) -> String {
    import_error_lines(stderr).concat()
}

/// `toggle-sync` (library.ts): a failure is `ERROR` or `error` anywhere in stderr. A case-sensitive substring
/// test, so it also fires on a path or message that merely contains the word.
pub fn egl_sync_failed(stderr: &str) -> bool {
    stderr.contains("ERROR") || stderr.contains("error")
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
            "[cli] ERROR: first[Core] ERROR: second"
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
    fn the_substring_checks_are_case_sensitive() {
        assert!(egl_sync_failed("something error happened"));
        assert!(egl_sync_failed("ERROR: x"));
        assert!(!egl_sync_failed("Error: x"));
        assert!(is_memory_error("Traceback\nMemoryError: out"));
        assert!(!is_memory_error("MemoryError"));
        assert!(auth_login_failed("[cli] ERROR: Logging in failed"));
        assert!(!auth_login_failed("ERROR: Logging in"));
    }
}
