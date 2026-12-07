//! The test-side oracle for the `powershell-verbatim-literals` delta (quick 261129-21p, todo
//! 2026-11-27-powershell-argument-wrapper-expands-dollar-and-backtick, 88.2 code review WR-06).
//!
//! The TS wrote the runner path and each argument of the Windows PowerShell form as a PowerShell double-quoted
//! (expandable) string, `"`"value`""`, so `$name`, `${...}`, `$(...)` and backtick escapes in a value were
//! expanded and a subexpression ran. The Rust runner writes each as a single-quoted (verbatim) string,
//! `'"value"'`, with every character PowerShell 5.1 reads as a single quote (U+0027 and U+2018 to U+201B)
//! doubled; the inner double quotes and the doubled backslashes stay, so the value Start-Process receives is
//! unchanged for every argument the TS form passed intact.
//!
//! The TS recorders were deleted in 88.2-23/24, so the recorded goldens stay as the TS wrote them and the
//! replays derive the expected text here, from the recorded text, with the rule restated independently of the
//! production code: this module calls no `gamelib_launch` function, so a replay compares two derivations of
//! the same rule rather than one against itself.
//!
//! The oracle keeps a recorded value byte for byte, which is correct only while no recorded word holds a
//! backslash or a double quote: production arguments are Windows-quoted since the delta
//! `powershell-windows-quoted-arguments` (quick 261129-adq), and the oracle does not restate that rule.
//! `golden_runner` pins that no recorded word holds either character.
#![allow(dead_code)]

/// A recorded word opens with a double quote, a backtick and a double quote.
const OPEN: &str = "\"`\"";
/// A recorded word closes with a backtick and two double quotes.
const CLOSE: &str = "`\"\"";

/// The characters Windows PowerShell 5.1 reads as a single quote (measured 2026-11-29).
const SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// The verbatim word for one recorded inner value: `'"`, the value with each single-quote character doubled,
/// then `"'`. The value is kept byte for byte otherwise (in a recorded argument its backslashes are already
/// doubled, in the recorded runner word they are not, and the new form keeps both).
fn verbatim_word(inner: &str) -> String {
    let mut word = String::from("'\"");
    for c in inner.chars() {
        word.push(c);
        if SINGLE_QUOTES.contains(&c) {
            word.push(c);
        }
    }
    word.push_str("\"'");
    word
}

/// One recorded run (words joined by `,`) at the start of `text`: each word's inner value and the text after it.
fn read_inner_run(text: &str) -> (Vec<&str>, &str) {
    let mut values = Vec::new();
    let mut rest = text;
    loop {
        let after_open = &rest[OPEN.len()..];
        let Some(tick) = after_open.find('`') else {
            panic!("an unclosed recorded PowerShell word in {text:?}");
        };
        let tail = &after_open[tick..];
        if !tail.starts_with(CLOSE) {
            panic!("a backtick inside a recorded PowerShell word cannot be read unambiguously: {text:?}");
        }
        values.push(&after_open[..tick]);
        rest = &tail[CLOSE.len()..];
        match rest.strip_prefix(',') {
            Some(next) if next.starts_with(OPEN) => rest = next,
            _ => return (values, rest),
        }
    }
}

/// One recorded run at the start of `text`: its verbatim words and the text after it.
fn read_run(text: &str) -> (Vec<String>, &str) {
    let (values, rest) = read_inner_run(text);
    (values.into_iter().map(verbatim_word).collect(), rest)
}

/// The inner value of every recorded word in `text`, between the opening and the closing, in order. Text with no
/// recorded word gives none.
pub fn recorded_inner_values(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        let (values, after) = read_inner_run(&rest[at..]);
        out.extend(values.into_iter().map(str::to_string));
        rest = after;
    }
    out
}

/// `text` with every recorded wrapped word (or `,`-joined run of them) in the verbatim form. With `in_line` the
/// text is a logged line, where `quoteIfNecessary` wraps a word that holds a space and does not start and end
/// with a double quote: the recorded word did, the verbatim one does not, so a rewritten run that holds a space
/// is wrapped in double quotes. Text with no recorded word comes back unchanged.
pub fn verbatim_recorded(text: &str, in_line: bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        let (words, after) = read_run(&rest[at..]);
        let run = words.join(",");
        if in_line && run.contains(' ') {
            out.push('"');
            out.push_str(&run);
            out.push('"');
        } else {
            out.push_str(&run);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_recorded_word_becomes_one_literal() {
        assert_eq!(
            verbatim_recorded("\"`\"/opt/legendary`\"\"", false),
            "'\"/opt/legendary\"'"
        );
    }

    #[test]
    fn a_run_keeps_its_commas_and_its_doubled_backslashes() {
        assert_eq!(
            verbatim_recorded("\"`\"launch`\"\",\"`\"C:\\\\dir`\"\"", false),
            "'\"launch\"','\"C:\\\\dir\"'"
        );
    }

    #[test]
    fn the_inner_values_come_back_in_order() {
        assert_eq!(
            recorded_inner_values("\"`\"/opt/legendary`\"\""),
            ["/opt/legendary"]
        );
        assert_eq!(
            recorded_inner_values("x \"`\"launch`\"\",\"`\"C:\\dir`\"\" y \"`\"z`\"\""),
            ["launch", "C:\\dir", "z"]
        );
        assert!(recorded_inner_values("plain '\"already\"'").is_empty());
    }

    #[test]
    fn a_line_keeps_its_env_word_and_rewrites_the_run() {
        let recorded =
            "LANG=en powershell -NoProfile Start-Process \"`\"/r`\"\" -Wait -ArgumentList \"`\"a`\"\",\"`\"b`\"\"";
        assert_eq!(
            verbatim_recorded(recorded, true),
            "LANG=en powershell -NoProfile Start-Process '\"/r\"' -Wait -ArgumentList '\"a\"','\"b\"'"
        );
    }

    #[test]
    fn a_run_with_a_space_is_wrapped_in_a_line_only() {
        let recorded = "x \"`\"a b`\"\",\"`\"c`\"\" y";
        assert_eq!(
            verbatim_recorded(recorded, true),
            "x \"'\"a b\"','\"c\"'\" y"
        );
        assert_eq!(verbatim_recorded("\"`\"a b`\"\"", false), "'\"a b\"'");
    }

    #[test]
    fn every_single_quote_character_is_doubled() {
        for quote in SINGLE_QUOTES {
            assert_eq!(
                verbatim_recorded(&format!("\"`\"a{quote}b`\"\""), false),
                format!("'\"a{quote}{quote}b\"'")
            );
        }
        assert_eq!(
            verbatim_recorded("\"`\"a\u{201c}b`\"\"", false),
            "'\"a\u{201c}b\"'"
        );
    }

    #[test]
    #[should_panic(expected = "backtick")]
    fn a_backtick_in_a_recorded_value_is_refused() {
        verbatim_recorded("\"`\"a`tb`\"\"", false);
    }

    #[test]
    fn text_with_no_recorded_word_is_unchanged() {
        for same in ["", "plain text", "'\"already\"'", "a`b", "\"quoted\""] {
            assert_eq!(verbatim_recorded(same, true), same);
            assert_eq!(verbatim_recorded(same, false), same);
        }
    }
}
