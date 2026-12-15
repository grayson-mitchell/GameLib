//! `powershell_literal` is the one PowerShell single-quote escaper (92-04, T-92-15). This file proves the public path
//! from outside the crate, and pins the vectors that `gamelib-gog`'s Windows elevation (92-16) relies on: the
//! literal is verbatim in PowerShell, so `$name`, `${..}`, `$(..)` and backtick escapes stay text, and every
//! character Windows PowerShell 5.1 reads as a single quote is doubled so no value can close the string.

use gamelib_launch::runner::call_runner::powershell_literal;

#[test]
fn a_windows_path_with_a_space_is_wrapped_and_not_otherwise_changed() {
    assert_eq!(
        powershell_literal(r"C:\Users\a b\x.exe"),
        r"'C:\Users\a b\x.exe'"
    );
}

#[test]
fn the_empty_string_is_an_empty_literal() {
    assert_eq!(powershell_literal(""), "''");
}

#[test]
fn an_ascii_single_quote_is_doubled() {
    assert_eq!(powershell_literal("it's"), "'it''s'");
}

#[test]
fn each_of_the_four_typographic_single_quotes_is_doubled() {
    for quote in ['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'] {
        let got = powershell_literal(&format!("a{quote}b"));
        assert_eq!(got, format!("'a{quote}{quote}b'"), "U+{:04X}", quote as u32);
    }
}

#[test]
fn a_typographic_double_quote_is_not_special() {
    assert_eq!(powershell_literal("a\u{201c}b"), "'a\u{201c}b'");
}

#[test]
fn a_value_that_tries_to_close_the_string_stays_inside_it() {
    assert_eq!(powershell_literal("x'; calc; '"), "'x''; calc; '''");
}

#[test]
fn expansion_syntax_is_kept_verbatim() {
    assert_eq!(
        powershell_literal("$(x) ${env:A} $HOME `n"),
        "'$(x) ${env:A} $HOME `n'"
    );
}
