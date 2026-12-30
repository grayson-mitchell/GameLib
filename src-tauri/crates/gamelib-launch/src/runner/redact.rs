//! `getRunnerCallWithoutCredentials` and `quoteIfNecessary`: the only producer of a runner's command line
//! that is ever written to a log (88.2-07, D-02, T-88.2-10). A port of `commandRunner.ts` whose differences are recorded in
//! `golden/redaction/deltas.json` (quick 261129-21u).
//!
//! The eleven flags are the eight the TS knew, comet's two account flags, `--user-id` and `--username` (the GOG account
//! is as private as a token in a log a user sends on; quick 261227-hqf, delta `comet-account-flags-redacted`), and
//! legendary's `--save-path` (quick 261229-c3i, delta `epic-save-path-redacted`). They are
//! matched by exact array element, never by prefix, so `--code` can never swallow
//! `--code-verifier` or the other way round. On the PowerShell branch the arguments are not array
//! members but one string (the member after `-ArgumentList`), each a single-quoted verbatim literal
//! `'"value"'` (the delta `powershell-verbatim-literals`: the TS wrote `"`"value`""`, an expandable
//! string, quick 261129-21p), so that branch redacts with a pattern over the wrapped shape. 88.2-08
//! replays every `golden/redaction` vector against this module, under that delta; the runner goldens
//! replay it through every call here.
//!
//! An element `<flag>=value` is redacted on both branches, and a caller-added env variable with a credential word in
//! its name prints `NAME=<redacted>` (quick 261129-21u; the delta is in `golden/redaction/deltas.json`). A wrapped
//! value may span a line terminator and is redacted up to its closing text (quick 261204-7jf, delta
//! `powershell-value-spans-a-line-terminator`).
//!
//! The full credential-free form goes to the per-game log writers. `gamelib.log` is uploadable, so its
//! lines get the general-log form built from the reductions here (quick 261127-u6h, 88.2 prohibition 1):
//! the runner and every absolute argument of two or more segments reduced to a file name
//! ([`reduce_part`]), and the env the caller added shown as names only ([`changed_env_names`]). Only two
//! or more segments: Windows switches (`/S`, `/VERYSILENT`) have the one-segment shape and must stay
//! readable, and one segment cannot hold a profile directory.

use std::collections::BTreeMap;

/// The runner flags whose value is a credential or names the user's account: the eight in the order the TS loop visits
/// them, then comet's two account flags, then `--save-path`: an Epic save folder often ends in the account id, and a
/// reduced path keeps exactly that last segment, so the whole value is redacted.
pub const SENSITIVE_FLAGS: [&str; 11] = [
    "--code",
    "--token",
    "--code-verifier",
    "--password",
    "--serial",
    "--client-id",
    "--access-token",
    "--refresh-token",
    "--user-id",
    "--username",
    "--save-path",
];

/// The words that mark a caller-added environment variable as holding a credential: the env counterpart of
/// [`SENSITIVE_FLAGS`]. A variable is credential-named when one `_`-separated segment of its name equals one of
/// these, ASCII case-insensitively (`GOG_TOKEN`, `my_api_key`, `SSH_AUTH_SOCK`; not `TOKENIZER` or `BYPASS`). The
/// match is by name only: a credential under a name that holds none of these words still prints (recorded in
/// `golden/redaction/deltas.json`, quick 261129-21u).
pub const SENSITIVE_ENV_WORDS: [&str; 11] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIAL",
    "CREDENTIALS",
    "COOKIE",
    "SESSION",
    "AUTH",
    "APIKEY",
    "KEY",
];

/// Whether `name` has a `_`-separated segment equal, ASCII case-insensitively, to a [`SENSITIVE_ENV_WORDS`] word.
fn is_sensitive_env_name(name: &str) -> bool {
    name.split('_').any(|segment| {
        SENSITIVE_ENV_WORDS
            .iter()
            .any(|word| segment.eq_ignore_ascii_case(word))
    })
}

/// The text every credential is replaced with.
pub const REDACTED: &str = "<redacted>";

/// `quoteIfNecessary`: wraps a string that holds a space in double quotes, unless it already starts
/// and ends with one.
pub fn quote_if_necessary(text: &str) -> String {
    let already_quoted = text.starts_with('"') && text.ends_with('"');
    if !already_quoted && text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text.to_string()
    }
}

/// Where the value of a word of the verbatim `-ArgumentList` string ends: the first `"'` whose `'` is not
/// followed by another `'`. Inside a properly built literal every `'` of the value is doubled, so a `'` directly
/// after a `"` and not followed by `'` can only be the word's closing quote: exact, with no partial match on a
/// value that holds `"'`. `None` only when no closing text follows. A line terminator does not end the search
/// (delta `powershell-value-spans-a-line-terminator`, quick 261204-7jf).
fn wrapped_value_end(rest: &str) -> Option<usize> {
    rest.char_indices()
        .map(|(i, _)| i)
        .find(|&i| rest[i..].starts_with("\"'") && !rest[i + 2..].starts_with('\''))
}

/// The PowerShell branch: replaces the value of every `'"<flag>"','"<value>"'` word pair of every given flag in
/// the `-ArgumentList` string with `<redacted>` (delta `powershell-verbatim-literals`: the verbatim single-quoted
/// shape `powershell_command` writes; the TS wrote `` "`"<flag>`"","`"<value>`"" ``), and the value of every word
/// `'"<flag>=<value>"'`, keeping the flag and the `=` (delta `repeated-flag-equals-form-and-credential-env-redacted`,
/// quick 261129-21u). Each match is lazy (the first closing text wins, see [`wrapped_value_end`]). It may span a
/// line terminator (LF, CR, U+2028, U+2029), and the value is redacted up to its word's closing text; the TS
/// pattern's `.` stopped at one and left the value in the clear (delta `powershell-value-spans-a-line-terminator`,
/// quick 261204-7jf). An opening with no closing text after it matches nothing, so a member is never redacted to
/// its end. The `<flag>=` opening holds the flag whole and the `=`, so `--code=` never matches
/// `--code-verifier=` or `--codex=`.
///
/// All ranges are found on the list as passed in before any is replaced, so one replacement cannot hide another
/// opening: in the wrapped `--code --token x` the second flag stands in the first one's value slot, and both
/// values are redacted, as on the argv branch (quick 261128-v90).
fn redact_wrapped(argument_list: &str, flags: &[&str]) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for flag in flags {
        for open in [format!("'\"{flag}\"','\""), format!("'\"{flag}=")] {
            push_value_ranges(argument_list, &open, &mut ranges);
        }
    }
    ranges.sort_unstable();
    // A flag that is itself a value can hold another match; merge so the rewrite is defined.
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start < last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    let mut out = String::with_capacity(argument_list.len());
    let mut at = 0;
    for (start, end) in merged {
        out.push_str(&argument_list[at..start]);
        out.push_str(REDACTED);
        at = end;
    }
    out.push_str(&argument_list[at..]);
    out
}

/// The byte range of the text between every match of `open` and its word's closing quote (see
/// [`wrapped_value_end`]).
fn push_value_ranges(argument_list: &str, open: &str, ranges: &mut Vec<(usize, usize)>) {
    let mut from = 0;
    while let Some(found) = argument_list[from..].find(open) {
        let start = from + found;
        let value_start = start + open.len();
        if let Some(i) = wrapped_value_end(&argument_list[value_start..]) {
            ranges.push((value_start, value_start + i));
        }
        // Always on from the opening's start, so a flag that is itself the previous flag's value is
        // found. `start` is a char boundary; move one character on.
        from = start
            + argument_list[start..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
    }
}

/// The non-PowerShell redaction: an element `<flag>=value` becomes `<flag>=<redacted>`, and the element after every element equal to a credential flag, in the argv as
/// given, is replaced with [`REDACTED`] (a trailing flag grows the list, as the TS array assignment does). The
/// TS redacted only the element after the first occurrence of each flag; every occurrence is redacted here
/// (delta `repeated-flag-equals-form-and-credential-env-redacted`, quick 261129-21u). Runs on the unwrapped
/// arguments, whatever the runner is called.
pub fn redact_parts(command: &[String]) -> Vec<String> {
    let mut modified: Vec<String> = command.to_vec();
    // The `<flag>=value` form: one element, matched by the exact flag plus `=` (never a bare prefix, so
    // `--code=` never takes `--code-verifier=` or `--codex=`). Done first: a value that follows a flag is
    // replaced whole below.
    for part in modified.iter_mut() {
        if let Some(flag) = SENSITIVE_FLAGS.iter().find(|flag| {
            part.strip_prefix(**flag)
                .is_some_and(|rest| rest.starts_with('='))
        }) {
            *part = format!("{flag}={REDACTED}");
        }
    }
    // Decide from the input slice, so a redacted value is never re-tested as a flag.
    for (index, part) in command.iter().enumerate() {
        if !SENSITIVE_FLAGS.contains(&part.as_str()) {
            continue;
        }
        // JavaScript assigns past the end by growing the array.
        if index + 1 < modified.len() {
            modified[index + 1] = REDACTED.to_string();
        } else {
            modified.push(REDACTED.to_string());
        }
    }
    modified
}

fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// The last non-empty segment of a path, splitting on both `/` and `\`; a path with no non-empty segment
/// answers itself.
pub fn file_name_of(path: &str) -> &str {
    path.rsplit(is_separator)
        .find(|segment| !segment.is_empty())
        .unwrap_or(path)
}

/// Whether `token` is an absolute path of two or more segments (or a home-relative, drive or UNC path),
/// which can hold a profile directory. A one-segment token (`/S`, `/VERYSILENT`, `/games`) is left alone:
/// Windows switches have that shape and one segment cannot hold a profile directory.
pub fn is_reducible_path(token: &str) -> bool {
    if token.starts_with("~/") || token.starts_with("~\\") || token.starts_with("\\\\") {
        return true;
    }
    let mut chars = token.chars();
    if let (Some(drive), Some(':'), Some(separator)) = (chars.next(), chars.next(), chars.next()) {
        if drive.is_ascii_alphabetic() && is_separator(separator) {
            return true;
        }
    }
    if token.starts_with(is_separator) {
        let trimmed = token.trim_end_matches(is_separator);
        return trimmed.chars().skip(1).any(is_separator);
    }
    false
}

/// The general-log form of one argument: a reducible path becomes its file name, `key=<reducible path>`
/// becomes `key=<file name>`, anything else is unchanged.
pub fn reduce_part(part: &str) -> String {
    if is_reducible_path(part) {
        return file_name_of(part).to_string();
    }
    if let Some((key, value)) = part.split_once('=') {
        if is_reducible_path(value) {
            return format!("{key}={}", file_name_of(value));
        }
    }
    part.to_string()
}

/// [`reduce_part`] for a line that is written to a log: when the file name it would keep is the home folder's own name,
/// the computer account's name, it answers `~` in its place, for a bare path and for `key=<path>`. Only the last
/// non-empty segments are compared, split on both separators and ignoring case, so a mixed, doubled or trailing
/// separator needs no case of its own. A home of fewer than two segments names no folder to hide.
pub fn reduce_part_in_home(part: &str, home: &str) -> String {
    let reduced = reduce_part(part);
    let mut segments = home.rsplit(is_separator).filter(|s| !s.is_empty());
    let (Some(name), Some(_)) = (segments.next(), segments.next()) else {
        return reduced;
    };
    let name = name.to_lowercase();
    let is_home = |path: &str| file_name_of(path).to_lowercase() == name;
    if is_reducible_path(part) {
        if is_home(part) {
            return "~".to_string();
        }
    } else if let Some((key, value)) = part.split_once('=') {
        if is_reducible_path(value) && is_home(value) {
            return format!("{key}=~");
        }
    }
    reduced
}

/// `text` with every occurrence of `path` replaced by its file name. A no-op when `path` is empty or
/// already is its own file name.
pub fn reduce_in_text(text: &str, path: &str) -> String {
    if path.is_empty() || file_name_of(path) == path {
        return text.to_string();
    }
    text.replace(path, file_name_of(path))
}

/// The names of the variables the caller added whose value differs from GameLib's own, in the caller's
/// order (the same skip rule as the env words of [`get_runner_call_without_credentials`]).
pub fn changed_env_names(
    env: &[(String, String)],
    own_env: &BTreeMap<String, String>,
) -> Vec<String> {
    env.iter()
        .filter(|(key, value)| own_env.get(key) != Some(value))
        .map(|(key, _)| key.clone())
        .collect()
}

/// `getRunnerCallWithoutCredentials`.
///
/// - `command`: the runner's argv (an array, never the legendary command object: the adapter
///   converts it first).
/// - `env`: the variables the caller added, in the caller's own order. A variable whose name is credential-named
///   ([`SENSITIVE_ENV_WORDS`]) prints as `NAME=<redacted>`.
/// - `own_env`: GameLib's own environment; a variable the caller set to the very value GameLib already
///   has is not listed.
/// - `runner_path`: the runner executable as it appears on the line (`powershell` selects the
///   PowerShell branch).
pub fn get_runner_call_without_credentials(
    command: &[String],
    env: &[(String, String)],
    own_env: &BTreeMap<String, String>,
    runner_path: &str,
) -> String {
    let modified: Vec<String> = if runner_path == "powershell" {
        let mut modified: Vec<String> = command.to_vec();
        // `indexOf('-ArgumentList') + 1` is 0 when absent; a missing member is skipped.
        if let Some(position) = modified.iter().position(|part| part == "-ArgumentList") {
            if let Some(argument_list) = modified.get(position + 1) {
                modified[position + 1] = redact_wrapped(argument_list, &SENSITIVE_FLAGS);
            }
        }
        modified
    } else {
        redact_parts(command)
    };

    let mut words: Vec<String> = Vec::new();
    for (key, value) in env {
        if own_env.get(key) == Some(value) {
            continue;
        }
        if is_sensitive_env_name(key) {
            words.push(format!("{key}={REDACTED}"));
        } else {
            words.push(format!("{key}={}", quote_if_necessary(value)));
        }
    }
    words.push(quote_if_necessary(runner_path));
    words.extend(modified.iter().map(|part| quote_if_necessary(part)));
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_string()).collect()
    }

    fn line(parts: &[&str], runner: &str) -> String {
        get_runner_call_without_credentials(&argv(parts), &[], &BTreeMap::new(), runner)
    }

    #[test]
    fn quoting_wraps_a_space_and_leaves_a_quoted_string() {
        assert_eq!(quote_if_necessary("a b"), "\"a b\"");
        assert_eq!(quote_if_necessary("\"a b\""), "\"a b\"");
        assert_eq!(quote_if_necessary("ab"), "ab");
        assert_eq!(quote_if_necessary("\"a b"), "\"\"a b\"");
    }

    #[test]
    fn each_flag_redacts_the_next_element_only() {
        for flag in SENSITIVE_FLAGS {
            assert_eq!(
                line(&["auth", flag, "secret", "--keep", "v"], "runner"),
                format!("runner auth {flag} <redacted> --keep v")
            );
        }
    }

    #[test]
    fn a_flag_is_matched_exactly_so_code_never_swallows_code_verifier() {
        assert_eq!(
            line(&["--code-verifier", "v1", "--code", "c1"], "r"),
            "r --code-verifier <redacted> --code <redacted>"
        );
        assert_eq!(
            line(&["--code-verifier", "v1"], "r"),
            "r --code-verifier <redacted>"
        );
    }

    #[test]
    fn a_trailing_flag_grows_the_line_as_the_ts_array_assignment_does() {
        assert_eq!(
            line(&["login", "--token"], "r"),
            "r login --token <redacted>"
        );
    }

    #[test]
    fn the_powershell_branch_redacts_inside_the_argument_list() {
        let list = "'\"--code\"','\"abc def\"','\"--keep\"'";
        let got = line(&["-NoProfile", "-ArgumentList", list], "powershell");
        assert!(got.contains("<redacted>"), "{got}");
        assert!(!got.contains("abc"), "{got}");
        assert!(got.contains("--keep"), "{got}");
        assert_eq!(
            redact_wrapped(list, &["--code"]),
            "'\"--code\"','\"<redacted>\"','\"--keep\"'"
        );
    }

    #[test]
    fn the_powershell_pattern_replaces_the_whole_value_and_keeps_the_next_word() {
        // A value holding `"'` is doubled to `"''` inside the literal, which is not the closing text.
        let hostile = "'\"--password\"','\"p\"''q''r$(s)`t\u{2019}\u{2019}u\"','\"--keep\"'";
        assert_eq!(
            redact_wrapped(hostile, &["--password"]),
            "'\"--password\"','\"<redacted>\"','\"--keep\"'"
        );
    }

    #[test]
    fn a_value_holding_quote_marks_leaves_no_fragment() {
        for value in [
            "a\"''b",
            "x''y",
            "$(Get-Secret)",
            "a`tb",
            "caf\u{2019}\u{2019}e",
            "\"''",
            "end'''",
        ] {
            let list = format!("'\"--password\"','\"{value}\"','\"--keep\"'");
            let got = redact_wrapped(&list, &["--password"]);
            assert_eq!(
                got, "'\"--password\"','\"<redacted>\"','\"--keep\"'",
                "{value}"
            );
        }
    }

    #[test]
    fn a_flag_is_matched_by_its_whole_word_so_code_never_swallows_code_verifier() {
        let list = "'\"--code-verifier\"','\"v1\"','\"--code\"','\"c1\"'";
        assert_eq!(
            redact_wrapped(list, &["--code"]),
            "'\"--code-verifier\"','\"v1\"','\"--code\"','\"<redacted>\"'"
        );
        assert_eq!(
            redact_wrapped(list, &["--code-verifier"]),
            "'\"--code-verifier\"','\"<redacted>\"','\"--code\"','\"c1\"'"
        );
    }

    #[test]
    fn a_powershell_value_may_span_a_line_terminator_and_is_redacted_up_to_its_closing_text() {
        // The input that pinned the old rule (the value stayed in the clear) is now redacted.
        assert_eq!(
            redact_wrapped("'\"--code\"','\"abc\ndef\"'", &["--code"]),
            "'\"--code\"','\"<redacted>\"'"
        );
        for t in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
            let list = format!("'\"--code\"','\"s3cret-head{t}s3cret-tail\"','\"--keep\"'");
            assert_eq!(
                redact_wrapped(&list, &["--code"]),
                "'\"--code\"','\"<redacted>\"','\"--keep\"'",
                "{t:?}"
            );
            let list = format!("'\"--code=s3cret-head{t}s3cret-tail\"','\"--keep\"'");
            assert_eq!(
                redact_wrapped(&list, &["--code"]),
                "'\"--code=<redacted>\"','\"--keep\"'",
                "{t:?}"
            );
            // The live path: the wrapper's real output through the PowerShell branch.
            let token = format!("s3cret-head{t}s3cret-tail");
            let refresh = format!("--refresh-token=r3fresh-head{t}r3fresh-tail");
            let parts = argv(&["auth", "--token", &token, &refresh, "--keep", "v"]);
            let command =
                crate::runner::call_runner::powershell_command("C:\\tools\\legendary.exe", &parts);
            let got =
                get_runner_call_without_credentials(&command, &[], &BTreeMap::new(), "powershell");
            for half in ["s3cret-head", "s3cret-tail", "r3fresh-head", "r3fresh-tail"] {
                assert!(!got.contains(half), "{half} survived ({t:?}): {got:?}");
            }
            assert_eq!(got.matches("<redacted>").count(), 2, "{t:?}: {got:?}");
            for word in ["auth", "--keep", "--refresh-token=<redacted>"] {
                assert!(got.contains(word), "{word} missing ({t:?}): {got:?}");
            }
            assert!(
                !got.contains(['\n', '\r', '\u{2028}', '\u{2029}']),
                "a line terminator survived ({t:?}): {got:?}"
            );
            // The plain branch over the same argv.
            let plain = line(&["auth", "--token", &token, &refresh, "--keep", "v"], "r");
            for half in ["s3cret-head", "s3cret-tail", "r3fresh-head", "r3fresh-tail"] {
                assert!(!plain.contains(half), "{half} survived ({t:?}): {plain:?}");
            }
        }
    }

    #[test]
    fn an_unclosed_powershell_value_is_redacted_only_up_to_the_next_closing_text() {
        // `powershell_command` closes every word, so an unclosed value arises only on a member it did not build;
        // nothing is redacted to the end of a member.
        let unclosed = "'\"--code\"','\"abc\ndef";
        assert_eq!(redact_wrapped(unclosed, &["--code"]), unclosed);
        // A multibyte character next to a terminator: char boundaries hold.
        let multibyte = "'\"--code\"','\"caf\u{e9}\u{2028}x";
        assert_eq!(redact_wrapped(multibyte, &["--code"]), multibyte);
        // The unclosed value runs only to the next closing text, and the second value is still redacted.
        assert_eq!(
            redact_wrapped(
                "'\"--code\"','\"a\nb '\"--code\"','\"s3cret\"'",
                &["--code"]
            ),
            "'\"--code\"','\"<redacted>\"','\"<redacted>\"'"
        );
    }

    #[test]
    fn a_list_without_the_flag_is_unchanged() {
        let list = "'\"launch\"','\"app\"'";
        assert_eq!(redact_wrapped(list, &["--password"]), list);
    }

    #[test]
    fn the_powershell_branch_skips_a_missing_argument_list() {
        assert_eq!(
            line(&["-NoProfile", "--code", "x"], "powershell"),
            "powershell -NoProfile --code x"
        );
    }

    #[test]
    fn an_env_value_equal_to_the_own_env_is_not_listed() {
        let own: BTreeMap<String, String> = [("KEEP".to_string(), "same".to_string())]
            .into_iter()
            .collect();
        let env = vec![
            ("KEEP".to_string(), "same".to_string()),
            ("OPT".to_string(), "a b".to_string()),
            ("KEEP2".to_string(), "x".to_string()),
        ];
        assert_eq!(
            get_runner_call_without_credentials(&argv(&["list"]), &env, &own, "/bin/r"),
            "OPT=\"a b\" KEEP2=x /bin/r list"
        );
    }

    #[test]
    fn file_name_of_takes_the_last_non_empty_segment_on_either_separator() {
        assert_eq!(file_name_of("/a/b/gogdl"), "gogdl");
        assert_eq!(file_name_of("/a/b/prefix/"), "prefix");
        assert_eq!(file_name_of("C:\\tools\\x\\gogdl.exe"), "gogdl.exe");
        assert_eq!(file_name_of("C:/tools/gogdl.exe"), "gogdl.exe");
        assert_eq!(file_name_of("/tmp/x/gog\\gogdl"), "gogdl");
        assert_eq!(file_name_of("gogdl"), "gogdl");
        assert_eq!(file_name_of("/"), "/");
    }

    #[test]
    fn is_reducible_path_wants_two_or_more_segments() {
        for yes in [
            "/games/app-gog",
            "\\\\server\\share\\x",
            "C:\\x",
            "c:/x/y",
            "~/x",
        ] {
            assert!(is_reducible_path(yes), "{yes}");
        }
        for no in [
            "/S",
            "/VERYSILENT",
            "/v",
            "/games",
            "/games/",
            "./gogdl",
            "Game/game.exe",
            "--flag",
            "<redacted>",
            "C:",
            "",
        ] {
            assert!(!is_reducible_path(no), "{no}");
        }
    }

    #[test]
    fn reduce_part_reduces_a_path_or_the_value_after_an_equals_sign() {
        assert_eq!(reduce_part("/games/app-gog"), "app-gog");
        assert_eq!(reduce_part("--path=/Users/x/Games"), "--path=Games");
        for same in ["/S", "--flag", "app-gog", "Game/game.exe"] {
            assert_eq!(reduce_part(same), same);
        }
    }

    #[test]
    fn reduce_in_text_names_the_program_by_its_file_name() {
        assert_eq!(
            reduce_in_text(
                "spawn /a/b/wine: No such file or directory (os error 2)",
                "/a/b/wine"
            ),
            "spawn wine: No such file or directory (os error 2)"
        );
        assert_eq!(reduce_in_text("spawn x: boom", ""), "spawn x: boom");
        assert_eq!(
            reduce_in_text("spawn gogdl: boom", "gogdl"),
            "spawn gogdl: boom"
        );
    }

    #[test]
    fn changed_env_names_keeps_the_callers_order_and_skips_equal_values() {
        let own: BTreeMap<String, String> = [("KEEP".to_string(), "same".to_string())]
            .into_iter()
            .collect();
        let env = vec![
            ("KEEP".to_string(), "same".to_string()),
            ("OPT".to_string(), "a b".to_string()),
            ("KEEP2".to_string(), "x".to_string()),
        ];
        assert_eq!(changed_env_names(&env, &own), vec!["OPT", "KEEP2"]);
    }

    #[test]
    fn every_occurrence_of_a_repeated_flag_is_redacted_on_both_branches() {
        assert_eq!(
            line(
                &["auth", "--code", "s3cret-one", "--code", "s3cret-two"],
                "r"
            ),
            "r auth --code <redacted> --code <redacted>"
        );
        assert_eq!(
            redact_parts(&argv(&[
                "auth",
                "--code",
                "s3cret-one",
                "--code",
                "s3cret-two"
            ])),
            argv(&["auth", "--code", "<redacted>", "--code", "<redacted>"])
        );
        assert_eq!(
            line(&["--token", "t1", "--code", "c1", "--token", "t2"], "r"),
            "r --token <redacted> --code <redacted> --token <redacted>"
        );
        // A flag that is itself the value of a flag is still a flag in the argv as given.
        assert_eq!(
            line(&["--code", "--code", "x"], "r"),
            "r --code <redacted> <redacted>"
        );
        let list = "'\"auth\"','\"--code\"','\"s3cret-one\"','\"--code\"','\"s3cret-two\"'";
        let got = line(&["-NoProfile", "-ArgumentList", list], "powershell");
        assert!(!got.contains("s3cret"), "{got}");
        assert_eq!(got.matches("<redacted>").count(), 2, "{got}");
        assert!(got.contains("auth"), "{got}");
        assert_eq!(
            redact_wrapped(list, &["--code"]),
            "'\"auth\"','\"--code\"','\"<redacted>\"','\"--code\"','\"<redacted>\"'"
        );
    }

    #[test]
    fn a_flag_written_with_an_equals_sign_has_its_value_redacted() {
        for flag in SENSITIVE_FLAGS {
            let element = format!("{flag}=s3cret");
            assert_eq!(
                line(&["auth", &element, "--keep", "v"], "r"),
                format!("r auth {flag}=<redacted> --keep v")
            );
            assert_eq!(
                redact_parts(&argv(&["auth", &element, "--keep", "v"])),
                argv(&["auth", &format!("{flag}=<redacted>"), "--keep", "v"])
            );
            // The same flag on the PowerShell branch, as the wrapper writes it.
            let list = format!("'\"auth\"','\"{flag}=s3cret\"','\"--keep\"'");
            let got = line(&["-NoProfile", "-ArgumentList", &list], "powershell");
            assert!(!got.contains("s3cret"), "{got}");
            assert!(got.contains(&format!("{flag}=<redacted>")), "{got}");
            assert!(got.contains("--keep"), "{got}");
        }
        assert_eq!(line(&["--code="], "r"), "r --code=<redacted>");
        assert_eq!(
            line(&["--code-verifier=v1"], "r"),
            "r --code-verifier=<redacted>"
        );
        assert_eq!(line(&["--codex=1", "--codes"], "r"), "r --codex=1 --codes");
        assert_eq!(
            redact_parts(&argv(&["--codex=1", "--codes"])),
            argv(&["--codex=1", "--codes"])
        );
        let list = "'\"--password=pw\"','\"--password=pw2\"'";
        assert_eq!(
            line(&["-ArgumentList", list], "powershell"),
            "powershell -ArgumentList '\"--password=<redacted>\"','\"--password=<redacted>\"'"
        );
        // A word of the verbatim list that merely holds the text is left alone: the value of `--code=` ends at
        // the word's closing quote.
        assert_eq!(
            redact_wrapped("'\"--codex=1\"'", &["--code"]),
            "'\"--codex=1\"'"
        );
    }

    #[test]
    fn a_credential_named_env_variable_prints_with_its_value_redacted() {
        let env: Vec<(String, String)> = [
            ("GOG_TOKEN", "s3cret"),
            ("my_api_key", "k"),
            ("SSH_AUTH_SOCK", "/tmp/a"),
            ("TOKENIZER", "t"),
            ("BYPASS", "b"),
            ("WINEPREFIX", "/pfx/a b"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
        assert_eq!(
            get_runner_call_without_credentials(&argv(&["list"]), &env, &BTreeMap::new(), "r"),
            "GOG_TOKEN=<redacted> my_api_key=<redacted> SSH_AUTH_SOCK=<redacted> TOKENIZER=t BYPASS=b WINEPREFIX=\"/pfx/a b\" r list"
        );
        // A credential-named variable whose value equals GameLib's own is still skipped.
        let own: BTreeMap<String, String> = [("GOG_TOKEN".to_string(), "s3cret".to_string())]
            .into_iter()
            .collect();
        assert_eq!(
            get_runner_call_without_credentials(&argv(&["list"]), &env[..1], &own, "r"),
            "r list"
        );
    }

    #[test]
    fn the_redaction_follows_the_shape_powershell_command_emits() {
        let secrets = [
            "sec-code-1",
            "sec-token",
            "sec-verifier",
            "sec-password",
            "sec-serial",
            "sec-client",
            "sec-access",
            "sec-refresh",
            "sec-user-id",
            "sec-user-name",
            "sec-save-path",
            "sec-code-2",
            "sec-eq",
            "hu$$ter 2\\x",
        ];
        let mut parts: Vec<String> = vec!["auth".to_string()];
        for (flag, secret) in SENSITIVE_FLAGS.iter().zip(secrets) {
            parts.push((*flag).to_string());
            parts.push(secret.to_string());
        }
        parts.extend(argv(&[
            "--code",
            secrets[11],
            "--client-id=sec-eq",
            "--keep",
        ]));
        parts.extend(argv(&["C:\\games\\my game", "plain"]));
        // A value with a space and a backslash behind a flag.
        parts.extend(argv(&["--password", secrets[13]]));
        let command =
            crate::runner::call_runner::powershell_command("C:\\tools\\legendary.exe", &parts);
        let got =
            get_runner_call_without_credentials(&command, &[], &BTreeMap::new(), "powershell");
        for secret in secrets {
            assert!(!got.contains(secret), "{secret} survived: {got}");
        }
        assert!(!got.contains("hu$$ter"), "{got}");
        for word in [
            "auth",
            "--keep",
            "plain",
            "my game",
            "--client-id=<redacted>",
        ] {
            assert!(got.contains(word), "{word} missing: {got}");
        }
        let plain = get_runner_call_without_credentials(&parts, &[], &BTreeMap::new(), "r");
        for secret in secrets {
            assert!(!plain.contains(secret), "{secret} survived: {plain}");
        }
    }

    #[test]
    fn comets_account_flags_are_redacted_and_stay_readable() {
        let parts = ["--user-id", "u-synth", "--username", "n synth", "--quit"];
        assert_eq!(
            line(&parts, "comet"),
            "comet --user-id <redacted> --username <redacted> --quit"
        );
        assert_eq!(
            line(&["--user-id=u-synth", "--username=n-synth"], "comet"),
            "comet --user-id=<redacted> --username=<redacted>"
        );
        let command = crate::runner::call_runner::powershell_command("comet.exe", &argv(&parts));
        let got =
            get_runner_call_without_credentials(&command, &[], &BTreeMap::new(), "powershell");
        assert!(!got.contains("synth"), "{got}");
        assert_eq!(got.matches("<redacted>").count(), 2, "{got}");
        for flag in ["--user-id", "--username"] {
            assert!(got.contains(flag), "{flag} missing: {got}");
        }
    }

    /// Quick 261230-qo8: comet gets each value joined to its flag, because an argument of its own that begins with a
    /// dash is read as an option.
    #[test]
    fn comets_joined_values_are_redacted_when_they_begin_with_a_dash() {
        let parts = [
            "--access-token=-Tsynth-access",
            "--refresh-token=-synth-refresh",
            "--user-id=-synth-user",
            "--username=-synth name",
            "--quit",
        ];
        assert_eq!(
            line(&parts, "comet"),
            "comet --access-token=<redacted> --refresh-token=<redacted> --user-id=<redacted> \
             --username=<redacted> --quit"
        );
        let command = crate::runner::call_runner::powershell_command("comet.exe", &argv(&parts));
        let got =
            get_runner_call_without_credentials(&command, &[], &BTreeMap::new(), "powershell");
        assert!(!got.contains("synth"), "{got}");
        for flag in [
            "--access-token",
            "--refresh-token",
            "--user-id",
            "--username",
        ] {
            assert!(got.contains(&format!("{flag}=<redacted>")), "{flag}: {got}");
        }
        assert!(got.contains("--quit"), "{got}");
    }

    #[test]
    fn redact_parts_redacts_by_exact_element() {
        for flag in SENSITIVE_FLAGS {
            assert_eq!(
                redact_parts(&argv(&["auth", flag, "secret", "--keep", "v"])),
                argv(&["auth", flag, "<redacted>", "--keep", "v"])
            );
        }
        assert_eq!(
            redact_parts(&argv(&["--code-verifier", "v1", "--code", "c1"])),
            argv(&["--code-verifier", "<redacted>", "--code", "<redacted>"])
        );
        assert_eq!(
            redact_parts(&argv(&["login", "--token"])),
            argv(&["login", "--token", "<redacted>"])
        );
    }

    #[test]
    fn a_home_folder_is_compared_by_its_last_segment_whatever_the_case() {
        let home = "C:\\Users\\J\u{fc}rgen";
        assert_eq!(reduce_part_in_home("C:/Users/J\u{dc}RGEN", home), "~");
        assert_eq!(
            reduce_part_in_home("--path=/x/j\u{fc}rgen/", home),
            "--path=~"
        );
        assert_eq!(reduce_part_in_home("/x/j\u{fc}rgen/Games", home), "Games");
        assert_eq!(reduce_part_in_home("J\u{fc}rgen", home), "J\u{fc}rgen");
    }

    /// The `-ArgumentList` member of the production wrapped shape for `parts`.
    fn member(parts: &[&str]) -> String {
        crate::runner::call_runner::powershell_command("runner", &argv(parts))
            .pop()
            .expect("a non-empty argument list")
    }

    #[test]
    fn every_occurrence_a_flag_in_a_value_slot_redacts_its_own_value_too_in_the_argv() {
        for input in [
            ["--code", "--token", "x-synth"],
            ["--token", "--code", "x-synth"],
            ["--code", "--code", "x-synth"],
        ] {
            assert_eq!(
                redact_parts(&argv(&input)),
                argv(&[input[0], "<redacted>", "<redacted>"]),
                "{input:?}"
            );
        }
        assert_eq!(
            redact_parts(&argv(&["--code", "--token"])),
            argv(&["--code", "<redacted>", "<redacted>"])
        );
        assert_eq!(
            redact_parts(&argv(&["a", "--code", "--code", "--code", "y-synth"])),
            argv(&["a", "--code", "<redacted>", "<redacted>", "<redacted>"])
        );
    }

    #[test]
    fn every_occurrence_of_a_repeated_flag_is_redacted_in_the_argument_list_with_one_value_spanning_a_line_terminator(
    ) {
        let input = [
            "--token", "t1-synth", "--token", "a\nb", "--token", "t2-synth", "x", "--token",
            "t3-synth",
        ];
        assert_eq!(
            redact_wrapped(&member(&input), &SENSITIVE_FLAGS),
            member(&[
                "--token",
                "<redacted>",
                "--token",
                "<redacted>",
                "--token",
                "<redacted>",
                "x",
                "--token",
                "<redacted>"
            ])
        );
    }

    #[test]
    fn every_occurrence_a_flag_in_a_value_slot_redacts_its_own_value_too_in_the_argument_list_as_in_the_argv(
    ) {
        // Trailing-flag argv are excluded: the argv branch grows the list by one element, and the wrapped
        // shape has no following element to match. A value holding a line terminator agrees with the argv branch
        // too (quick 261204-7jf), and the word after it is kept.
        let cases: [&[&str]; 9] = [
            &["--code", "--token", "x-synth"],
            &["--token", "--code", "x-synth"],
            &["--code", "--code", "x-synth"],
            &["a", "--code", "--code", "--code", "y-synth"],
            &["auth", "--code", "first-synth", "--code", "second-synth"],
            &[
                "--code-verifier",
                "v-synth",
                "--code",
                "c-synth",
                "--password",
                "p-synth",
                "--code",
                "c2-synth",
            ],
            &["--code", "a\nb", "--keep", "next-plain"],
            &["--token", "l1\r\nl2", "--password", "p\u{2028}q", "x-plain"],
            &["--client-id=c\u{2029}d", "--keep"],
        ];
        for input in cases {
            let expected: Vec<String> = redact_parts(&argv(input));
            let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
            assert_eq!(
                redact_wrapped(&member(input), &SENSITIVE_FLAGS),
                member(&expected),
                "{input:?}"
            );
        }
    }
}
