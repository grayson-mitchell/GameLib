//! The test-side oracle for the result's window text (quick 261129-adr, the todo
//! call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space). The TS trimmed each chunk as it
//! was pushed to the window, then joined stdout with `""` and stderr with a newline, so a token a pipe cut at a
//! space lost the space on stdout and became two lines on stderr, and stdout read in more than one chunk lost the
//! line breaks between the reads. Rust now keeps the chunks raw, joins each stream with `""` and trims the joined
//! text once. The TS recorders were deleted in 88.2-24, so the recorded files stay as the TS wrote them, and the
//! replay derives the expected strings here, from each case's recorded chunks, with rules written out
//! independently of the production window: this module calls no function of the crate under test or of the log
//! crate, so a replay compares two derivations of the same rule rather than one against itself.
//!
//! A recorded string is rewritten by looking it up in the recorded forms of the case's own steps: the steps whose
//! recorded form equals the string are the ones it came from, and their new forms are its answer. A string no
//! step produced (a spawn failure, a failure message) is not window text and is returned as written. A string
//! that two steps with different new forms both produced cannot be rewritten without guessing, so it is an error.
#![allow(dead_code)]

/// The last this many texts of a stream are the window (the TS `memoryLog` kept 50).
const WINDOW: usize = 50;

/// JavaScript's `String.prototype.trim` set: WhiteSpace and LineTerminator, written out here.
fn is_js_white(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// `text` with the JS whitespace taken off both ends.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_white)
}

/// What one step's chunks make of each of the three strings a recorded run holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forms {
    pub stdout: String,
    pub stderr: String,
    pub error: String,
}

/// Which string of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Stdout,
    Stderr,
    Error,
}

fn windowed<'a>(texts: &[&'a str]) -> Vec<&'a str> {
    let from = texts.len().saturating_sub(WINDOW);
    texts[from..].to_vec()
}

/// The recorded (TS) forms from one step's chunks, given as `(is_stdout, text)` in the order read: each text
/// trimmed as it was pushed; stdout joined with nothing, stderr with a newline; the error handler's text the
/// trimmed stdout texts followed by the trimmed stderr texts, joined with nothing.
pub fn recorded_forms(chunks: &[(bool, &str)]) -> Forms {
    let out: Vec<&str> = chunks.iter().filter(|c| c.0).map(|c| c.1).collect();
    let err: Vec<&str> = chunks.iter().filter(|c| !c.0).map(|c| c.1).collect();
    let out: Vec<&str> = windowed(&out).into_iter().map(js_trim).collect();
    let err: Vec<&str> = windowed(&err).into_iter().map(js_trim).collect();
    Forms {
        stdout: out.join(""),
        stderr: err.join("\n"),
        error: format!("{}{}", out.join(""), err.join("")),
    }
}

/// The forms the `result-trimmed-once` delta alone answers (quick 261129-adr): each stream's last 50 texts
/// concatenated raw and trimmed once; the error handler's text the raw stdout concatenation followed by the raw
/// stderr one. The result now answers [`new_forms`] instead; the count pin measures it from this form.
pub fn chunk_window_forms(chunks: &[(bool, &str)]) -> Forms {
    let out: Vec<&str> = chunks.iter().filter(|c| c.0).map(|c| c.1).collect();
    let err: Vec<&str> = chunks.iter().filter(|c| !c.0).map(|c| c.1).collect();
    let out = windowed(&out).concat();
    let err = windowed(&err).concat();
    Forms {
        stdout: js_trim(&out).to_string(),
        stderr: js_trim(&err).to_string(),
        error: format!("{out}{err}"),
    }
}

/// The forms Rust now answers from the same chunks (quick 261129-adt, `result-window-bytes`): each stream as the
/// child wrote it, read boundaries gone, trimmed once; the error handler's text the raw stdout then the raw stderr.
/// No cut is made here, because the replay checks that every stream is under the byte cap first.
pub fn new_forms(chunks: &[(bool, &str)]) -> Forms {
    let out: String = chunks.iter().filter(|c| c.0).map(|c| c.1).collect();
    let err: String = chunks.iter().filter(|c| !c.0).map(|c| c.1).collect();
    Forms {
        stdout: js_trim(&out).to_string(),
        stderr: js_trim(&err).to_string(),
        error: format!("{out}{err}"),
    }
}

fn pick(forms: &Forms, kind: Kind) -> &str {
    match kind {
        Kind::Stdout => &forms.stdout,
        Kind::Stderr => &forms.stderr,
        Kind::Error => &forms.error,
    }
}

/// The new text for one recorded string of `kind`, given every step of the case as `(recorded, new)` forms.
/// A string no step recorded is returned as written. Two steps that recorded it and now answer different text
/// make it ambiguous, which is an error that names both.
pub fn rewrite(steps: &[(Forms, Forms)], kind: Kind, recorded: &str) -> Result<String, String> {
    let mut answers: Vec<&str> = Vec::new();
    for (was, now) in steps {
        if pick(was, kind) == recorded && !answers.contains(&pick(now, kind)) {
            answers.push(pick(now, kind));
        }
    }
    match answers.as_slice() {
        [] => Ok(recorded.to_string()),
        [one] => Ok((*one).to_string()),
        many => Err(format!(
            "the recorded {kind:?} text {recorded:?} came from steps that now answer {many:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_split_at_a_space_keeps_the_space_and_the_recorded_form_loses_it() {
        let chunks = [
            (true, "{\"t\": \"Alpha "),
            (true, "Game\"}\n"),
            (false, "err "),
            (false, "tail\n"),
        ];
        let was = recorded_forms(&chunks);
        assert_eq!(was.stdout, "{\"t\": \"AlphaGame\"}");
        assert_eq!(was.stderr, "err\ntail");
        let now = chunk_window_forms(&chunks);
        assert_eq!(now.stdout, "{\"t\": \"Alpha Game\"}");
        assert_eq!(now.stderr, "err tail");
        assert_eq!(now.error, "{\"t\": \"Alpha Game\"}\nerr tail\n");
    }

    #[test]
    fn the_trim_is_the_js_set_at_the_two_ends_only() {
        // U+FEFF is JS whitespace, U+0085 is not.
        let chunks = [(true, "\u{FEFF} a\n"), (true, "\n"), (true, "b \u{0085}")];
        let now = chunk_window_forms(&chunks);
        assert_eq!(now.stdout, "a\n\nb \u{0085}");
        assert_eq!(recorded_forms(&chunks).stdout, "ab \u{0085}");
    }

    #[test]
    fn the_window_keeps_the_last_fifty_texts_of_a_stream() {
        let texts: Vec<String> = (0..60).map(|i| format!("l{i}\n")).collect();
        let chunks: Vec<(bool, &str)> = texts.iter().map(|t| (true, t.as_str())).collect();
        let now = chunk_window_forms(&chunks);
        assert!(now.stdout.starts_with("l10\n"));
        assert!(now.stdout.ends_with("l59"));
        // The byte window keeps the whole stream: 60 short lines are far under the cap.
        let whole = new_forms(&chunks);
        assert!(whole.stdout.starts_with("l0\n"));
        assert!(whole.stdout.ends_with("l59"));
        assert_eq!(whole.error, texts.concat());
    }

    #[test]
    fn a_string_no_step_recorded_is_returned_as_written() {
        let steps = vec![(recorded_forms(&[(true, "a ")]), new_forms(&[(true, "a ")]))];
        assert_eq!(
            rewrite(&steps, Kind::Error, "spawn x ENOENT").as_deref(),
            Ok("spawn x ENOENT")
        );
    }

    #[test]
    fn an_ambiguous_pair_is_refused() {
        // Both recorded `ab`; one answers `a b`, the other `ab`.
        let split = [(true, "a "), (true, "b")];
        let whole = [(true, "ab")];
        let steps = vec![
            (recorded_forms(&split), new_forms(&split)),
            (recorded_forms(&whole), new_forms(&whole)),
        ];
        assert!(rewrite(&steps, Kind::Stdout, "ab").is_err());
        assert_eq!(rewrite(&steps, Kind::Stdout, "zz").as_deref(), Ok("zz"));
    }
}
