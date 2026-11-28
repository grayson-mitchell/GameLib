//! `getRunnerCallWithoutCredentials` and `quoteIfNecessary`: the only producer of a runner's command line
//! that is ever written to a log (88.2-07, D-02, T-88.2-10). A port of `commandRunner.ts` whose differences are recorded in
//! `golden/redaction/deltas.json` (quick 261129-21u).
//!
//! The eight flags are matched by exact array element, never by prefix, so `--code` can never swallow
//! `--code-verifier` or the other way round. On the PowerShell branch the arguments are not array
//! members but one string (the member after `-ArgumentList`), each a single-quoted verbatim literal
//! `'"value"'` (the delta `powershell-verbatim-literals`: the TS wrote `"`"value`""`, an expandable
//! string, quick 261129-21p), so that branch redacts with a pattern over the wrapped shape. 88.2-08
//! replays every `golden/redaction` vector against this module, under that delta; the runner goldens
//! replay it through every call here.
//!
//! An element `<flag>=value` is redacted on both branches, and a caller-added env variable with a credential word in
//! its name prints `NAME=<redacted>` (quick 261129-21u; the delta is in `golden/redaction/deltas.json`).
//!
//! The full credential-free form goes to the per-game log writers. `gamelib.log` is uploadable, so its
//! lines get the general-log form built from the reductions here (quick 261127-u6h, 88.2 prohibition 1):
//! the runner and every absolute argument of two or more segments reduced to a file name
//! ([`reduce_part`]), and the env the caller added shown as names only ([`changed_env_names`]). Only two
//! or more segments: Windows switches (`/S`, `/VERYSILENT`) have the one-segment shape and must stay
//! readable, and one segment cannot hold a profile directory.

use std::collections::BTreeMap;

/// The runner flags whose value is a credential, in the order the TS loop visits them.
pub const SENSITIVE_FLAGS: [&str; 8] = [
    "--code",
    "--token",
    "--code-verifier",
    "--password",
    "--serial",
    "--client-id",
    "--access-token",
    "--refresh-token",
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

/// What `.` does not match in a JavaScript regular expression.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Where the value of a word of the verbatim `-ArgumentList` string ends: the first `"'` whose `'` is not
/// followed by another `'`. Inside a properly built literal every `'` of the value is doubled, so a `'` directly
/// after a `"` and not followed by `'` can only be the word's closing quote: exact, with no partial match on a
/// value that holds `"'`. `None` when a line terminator comes first or no closing text follows.
fn wrapped_value_end(rest: &str) -> Option<usize> {
    for (i, c) in rest.char_indices() {
        if is_line_terminator(c) {
            return None;
        }
        if rest[i..].starts_with("\"'") && !rest[i + 2..].starts_with('\'') {
            return Some(i);
        }
    }
    None
}

/// The PowerShell branch of one flag: replaces the value of every `'"<flag>"','"<value>"'` word pair in the
/// `-ArgumentList` string with `<redacted>` (delta `powershell-verbatim-literals`: the verbatim single-quoted
/// shape `powershell_command` writes; the TS wrote `` "`"<flag>`"","`"<value>`"" ``). Each match is lazy (the
/// first closing text wins, see [`wrapped_value_end`]) and does not cross a line terminator; a start that cannot
/// complete is passed over and the next occurrence of the opening text is tried. Every match is replaced, left to
/// right and without overlap, as a JavaScript `/g` replace would; the TS replaced only the first (delta
/// `repeated-flag-equals-form-and-credential-env-redacted`, quick 261129-21u).
fn redact_wrapped(argument_list: &str, flag: &str) -> String {
    redact_after(argument_list, &format!("'\"{flag}\"','\""))
}

/// The `<flag>=<value>` form of one flag on the PowerShell branch: a word `'"<flag>=<value>"'` keeps the flag and
/// the `=` and has its value replaced with `<redacted>`, by the same lazy, no-line-terminator, every-match rule as
/// [`redact_wrapped`]. The opening text holds the flag whole and the `=`, so `--code=` never matches
/// `--code-verifier=` or `--codex=` (delta `repeated-flag-equals-form-and-credential-env-redacted`).
fn redact_wrapped_equals(argument_list: &str, flag: &str) -> String {
    redact_after(argument_list, &format!("'\"{flag}="))
}

/// Every match of `open` in `argument_list`, with the text after it up to the word's closing quote (see
/// [`wrapped_value_end`]) replaced by `<redacted>`.
fn redact_after(argument_list: &str, open: &str) -> String {
    let mut out = String::with_capacity(argument_list.len());
    // `copied` is how much of the input is already in `out`; `from` is where the search resumes.
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = argument_list[from..].find(open) {
        let start = from + found;
        let value_start = start + open.len();
        if let Some(i) = wrapped_value_end(&argument_list[value_start..]) {
            let value_end = value_start + i;
            out.push_str(&argument_list[copied..value_start]);
            out.push_str(REDACTED);
            copied = value_end;
            from = value_end;
            continue;
        }
        // `start` is a char boundary; move one character on.
        from = start
            + argument_list[start..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
    }
    out.push_str(&argument_list[copied..]);
    out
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
        for flag in SENSITIVE_FLAGS {
            // `indexOf('-ArgumentList') + 1` is 0 when absent; a missing member is skipped.
            let Some(position) = modified.iter().position(|part| part == "-ArgumentList") else {
                continue;
            };
            let Some(argument_list) = modified.get(position + 1) else {
                continue;
            };
            let list = redact_wrapped(argument_list, flag);
            modified[position + 1] = redact_wrapped_equals(&list, flag);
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
            redact_wrapped(list, "--code"),
            "'\"--code\"','\"<redacted>\"','\"--keep\"'"
        );
    }

    #[test]
    fn the_powershell_pattern_replaces_the_whole_value_and_keeps_the_next_word() {
        // A value holding `"'` is doubled to `"''` inside the literal, which is not the closing text.
        let hostile = "'\"--password\"','\"p\"''q''r$(s)`t\u{2019}\u{2019}u\"','\"--keep\"'";
        assert_eq!(
            redact_wrapped(hostile, "--password"),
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
            let got = redact_wrapped(&list, "--password");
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
            redact_wrapped(list, "--code"),
            "'\"--code-verifier\"','\"v1\"','\"--code\"','\"<redacted>\"'"
        );
        assert_eq!(
            redact_wrapped(list, "--code-verifier"),
            "'\"--code-verifier\"','\"<redacted>\"','\"--code\"','\"c1\"'"
        );
    }

    #[test]
    fn the_powershell_pattern_does_not_cross_a_line_terminator() {
        let list = "'\"--code\"','\"abc\ndef\"'";
        let got = redact_wrapped(list, "--code");
        assert_eq!(got, list, "the lazy match cannot span a newline");
    }

    #[test]
    fn the_powershell_pattern_tries_the_next_opening_when_the_first_cannot_complete() {
        let first = "'\"--code\"','\"a\nb";
        let second = "'\"--code\"','\"s3cret\"'";
        let got = redact_wrapped(&format!("{first} {second}"), "--code");
        assert!(got.contains("<redacted>"), "{got}");
        assert!(!got.contains("s3cret"), "{got}");
    }

    #[test]
    fn a_list_without_the_flag_is_unchanged() {
        let list = "'\"launch\"','\"app\"'";
        assert_eq!(redact_wrapped(list, "--password"), list);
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
            redact_wrapped(list, "--code"),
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
            redact_wrapped_equals("'\"--codex=1\"'", "--code"),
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
            secrets[8],
            "--client-id=sec-eq",
            "--keep",
        ]));
        parts.extend(argv(&["C:\\games\\my game", "plain"]));
        // A value with a space and a backslash behind a flag.
        parts.extend(argv(&["--password", secrets[10]]));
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
}
