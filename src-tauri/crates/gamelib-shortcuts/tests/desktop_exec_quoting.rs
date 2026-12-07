//! The Linux `.desktop` `Exec=` line carries the launch URL as one double-quoted, percent-encoded
//! argument with every `%` written `%%` (todo
//! 2026-11-28-linux-desktop-exec-writes-app-name-and-runner-unencoded, quick 261128-r51). The TypeScript
//! wrote `appName` and `runner` raw and unquoted, so a name holding a space, `&`, `%` or a quote broke
//! the launch, and `$(touch pwned)` was a command substitution waiting for a launcher that expands it.
//!
//! The Desktop Entry specification's text, fetched from
//! `https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html`:
//!
//! - "If an argument contains a reserved character the argument must be quoted."
//! - "Quoting must be done by enclosing the argument between double quotes and escaping the double
//!   quote character, backtick character, dollar sign and backslash character."
//! - "Implementations must undo quoting before expanding field codes."
//! - "Literal percentage characters must be escaped as %%."
//!
//! Three checks over every distinct (appName, runner) pair of the `linux-*` text goldens plus two
//! typed extras:
//!
//! - the written file has exactly one `Exec=` line, and the spec's rules (a private parser below: string
//!   escapes, then quoting, then field codes) turn it into exactly two arguments, `xdg-open` and one URL;
//! - that URL holds no ASCII control character (the shell's `protocol_url_arg` refuses one), has scheme
//!   `gamelib` and host `launch`, and decodes with form-urlencoded rules (the algorithm
//!   `URLSearchParams.get` applies at `src/backend/protocol.ts` lines 172-173) back to the inputs;
//! - `is_gamelib_desktop_file` proves the written file GameLib's, so `remove` can delete it.
//!
//! A fourth check is one case, not every case (WR-04, 94-34): an icon path holding a control character
//! adds no key and no `Icon=` line, so a path cannot start a new line in the key file.
//!
//! This test spawns nothing: it parses the Exec line in-process, so the Rust spawn rule and the
//! two-profile rule do not apply. It writes into a `FakeHome`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_shortcuts::linux::{desktop_entry, write_desktop_file};
use gamelib_shortcuts::proof::is_gamelib_desktop_file;
use gamelib_testutil::FakeHome;
use url::Url;

/// The spec's reserved characters for an unquoted argument (the space is the separator, not listed).
const RESERVED: &[char] = &[
    '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`',
];

/// Stage 1: the spec's string escapes. `\s`, `\n`, `\t`, `\r` and `\\` become a space, LF, TAB, CR and a
/// backslash. Any other backslash pair is kept as two characters for stage 2 (lenient), or is an error
/// (strict).
fn string_unescape(value: &str, strict: bool) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) if !strict => {
                out.push('\\');
                out.push(other);
            }
            None if !strict => out.push('\\'),
            Some(other) => return Err(format!("the string escape \\{other} is not in the spec")),
            None => return Err("a lone backslash ends the value".to_string()),
        }
    }
    Ok(out)
}

/// Stage 2: split on unquoted spaces and undo the double quotes.
fn split_arguments(text: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut args = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ' ' {
            i += 1;
            continue;
        }
        let mut arg = String::new();
        if chars[i] == '"' {
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                match chars[i] {
                    '\\' => match chars.get(i + 1) {
                        Some(&c) if matches!(c, '"' | '`' | '$' | '\\') => {
                            arg.push(c);
                            i += 2;
                        }
                        Some(&c) => {
                            return Err(format!("a backslash before {c:?} inside quotes"));
                        }
                        None => return Err("a backslash ends the value inside quotes".to_string()),
                    },
                    '"' => {
                        closed = true;
                        i += 1;
                        break;
                    }
                    c => {
                        arg.push(c);
                        i += 1;
                    }
                }
            }
            if !closed {
                return Err("an unclosed quote".to_string());
            }
            if i < chars.len() && chars[i] != ' ' {
                return Err(format!("text {:?} follows the closing quote", chars[i]));
            }
        } else {
            while i < chars.len() && chars[i] != ' ' {
                if RESERVED.contains(&chars[i]) {
                    return Err(format!(
                        "the reserved character {:?} in an unquoted argument",
                        chars[i]
                    ));
                }
                arg.push(chars[i]);
                i += 1;
            }
        }
        args.push(arg);
    }
    Ok(args)
}

/// Stage 3: field codes. Only `%%` is allowed, and it is one `%`.
fn field_codes(arg: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some(other) => return Err(format!("the field code %{other}")),
            None => return Err("a lone % ends the argument".to_string()),
        }
    }
    Ok(out)
}

/// The arguments a spec-conforming launcher derives from an `Exec=` value.
fn parse_exec(value: &str) -> Result<Vec<String>, String> {
    let unescaped = string_unescape(value, false)?;
    split_arguments(&unescaped)?
        .iter()
        .map(|arg| field_codes(arg))
        .collect()
}

#[test]
fn the_exec_parser_follows_the_spec_text() {
    assert_eq!(
        parse_exec(r#"xdg-open "a b""#).expect("quoted"),
        ["xdg-open", "a b"]
    );
    assert_eq!(parse_exec(r#"x "\\\\""#).expect("backslash"), ["x", "\\"]);
    assert_eq!(parse_exec(r#"x "\\$""#).expect("dollar"), ["x", "$"]);
    assert_eq!(parse_exec(r#"x "100%%""#).expect("percent"), ["x", "100%"]);
    for (what, value) in [
        ("an unquoted reserved character", r#"x a&b"#),
        ("an unclosed quote", r#"x "open"#),
        ("a quote not around the whole argument", r#"x a"b""#),
        ("a field code", r#"x "%u""#),
        ("a lone percent", r#"x "50%""#),
        ("an escape the spec does not allow", r#"x "\q""#),
    ] {
        assert!(parse_exec(value).is_err(), "{what}: {value}");
    }
}

/// Every `linux-*` text golden's input.
fn linux_inputs() -> Vec<serde_json::Value> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join("text");
    let mut inputs = Vec::new();
    for entry in fs::read_dir(&dir).expect("the text goldens are readable") {
        let path = entry.expect("a directory entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if !name.starts_with("linux-") || !name.ends_with(".json") {
            continue;
        }
        let case: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("the golden is readable"))
                .expect("the golden is JSON");
        inputs.push(case["input"].clone());
    }
    inputs
}

/// Distinct (appName, runner) pairs of the linux goldens plus the typed extras.
fn name_pairs() -> Vec<(String, String)> {
    let mut pairs: BTreeSet<(String, String)> = linux_inputs()
        .iter()
        .map(|input| {
            (
                input["appName"].as_str().expect("appName").to_string(),
                input["runner"].as_str().expect("runner").to_string(),
            )
        })
        .collect();
    pairs.insert(("100%%u %f".to_string(), "legendary".to_string()));
    pairs.insert(("~*()!'".to_string(), "legendary".to_string()));
    pairs.into_iter().collect()
}

/// `Some((step, detail))` for the first check this written file fails.
fn exec_problem(text: &str, app_name: &str, runner: &str) -> Option<(&'static str, String)> {
    let exec_lines: Vec<&str> = text.lines().filter(|l| l.starts_with("Exec=")).collect();
    if exec_lines.len() != 1 {
        return Some(("one Exec line", format!("{} Exec lines", exec_lines.len())));
    }
    let value = &exec_lines[0]["Exec=".len()..];
    let args = match parse_exec(value) {
        Ok(args) => args,
        Err(why) => return Some(("quoting", why)),
    };
    if args.len() != 2 || args[0] != "xdg-open" {
        return Some(("argv", format!("{args:?}")));
    }
    let url_text = &args[1];
    if url_text.chars().any(|c| c.is_ascii_control()) {
        return Some(("control character", format!("{url_text:?}")));
    }
    let url = match Url::parse(url_text) {
        Ok(url) => url,
        Err(e) => return Some(("url", format!("{url_text:?}: {e}"))),
    };
    if url.scheme() != "gamelib" || url.host_str() != Some("launch") {
        return Some(("url", format!("{url_text:?} is not gamelib://launch")));
    }
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let want = vec![
        ("appName".to_string(), app_name.to_string()),
        ("runner".to_string(), runner.to_string()),
    ];
    if pairs != want {
        return Some(("decode", format!("{pairs:?}")));
    }
    None
}

#[test]
fn every_written_exec_line_parses_to_xdg_open_and_one_url_that_decodes_to_the_inputs() {
    let pairs = name_pairs();
    assert!(pairs.len() >= 40, "only {} name pairs", pairs.len());
    let home = FakeHome::new("gamelib-desktop-exec-");
    let mut failures = Vec::new();
    for (n, (app_name, runner)) in pairs.iter().enumerate() {
        let path = home.root().join(format!("case-{n}.desktop"));
        write_desktop_file(&path, "Quote Test", app_name, runner, None, None)
            .expect("the file is written");
        let text = fs::read_to_string(&path).expect("the file is readable");
        if let Some((step, detail)) = exec_problem(&text, app_name, runner) {
            failures.push(format!("{app_name:?} / {runner:?}: {step}: {detail}"));
        } else if !is_gamelib_desktop_file(&path) {
            failures.push(format!(
                "{app_name:?} / {runner:?}: proof: not proven GameLib's"
            ));
        }
    }
    println!("cases checked: {}", pairs.len());
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        pairs.len(),
        failures.join("\n")
    );
}

/// Every distinct title of the linux goldens plus `C:\new` (a backslash before a letter the spec reads as
/// an escape) and a title holding a carriage return.
fn titles() -> Vec<String> {
    let mut titles: BTreeSet<String> = linux_inputs()
        .iter()
        .map(|input| input["title"].as_str().expect("title").to_string())
        .collect();
    titles.insert("C:\\new".to_string());
    titles.insert("CR\rhere".to_string());
    titles.into_iter().collect()
}

/// `Some(why)` when the written file is anything but a header and `Key=value` lines, or its `Name=` does
/// not decode back to `title`.
fn name_problem(text: &str, title: &str) -> Option<String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.pop() != Some("") {
        return Some("the file does not end with a newline".to_string());
    }
    let mut names = Vec::new();
    for line in lines {
        if line.chars().any(|c| c.is_ascii_control()) {
            return Some(format!("the line {line:?} holds a control character"));
        }
        if line == "[Desktop Entry]" {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Some(format!(
                "the line {line:?} is neither the header nor Key=value"
            ));
        };
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Some(format!("the line {line:?} has the key {key:?}"));
        }
        if key == "Name" {
            names.push(value);
        }
    }
    if names.len() != 1 {
        return Some(format!("{} Name= lines", names.len()));
    }
    match string_unescape(names[0], true) {
        Ok(decoded) if decoded == title => None,
        Ok(decoded) => Some(format!("Name= decodes to {decoded:?}")),
        Err(why) => Some(format!("Name= {:?}: {why}", names[0])),
    }
}

#[test]
fn the_name_line_round_trips_every_title() {
    let titles = titles();
    assert!(titles.len() >= 20, "only {} titles", titles.len());
    let home = FakeHome::new("gamelib-desktop-name-");
    let mut failures = Vec::new();
    for (n, title) in titles.iter().enumerate() {
        let path = home.root().join(format!("case-{n}.desktop"));
        write_desktop_file(&path, title, "plainapp", "legendary", None, None)
            .expect("the file is written");
        let text = fs::read_to_string(&path).expect("the file is readable");
        if let Some(why) = name_problem(&text, title) {
            failures.push(format!("{title:?}: {why}"));
        }
    }
    println!("titles checked: {}", titles.len());
    assert!(
        failures.is_empty(),
        "{} of {} titles failed:\n{}",
        failures.len(),
        titles.len(),
        failures.join("\n")
    );
}

/// WR-04: an icon path is a string in a key file, so a control character in it can start a new line and add
/// a key (`Exec=touch pwned`). `desktop_entry` leaves the `Icon=` line out; an ordinary path still gets it.
#[test]
fn an_icon_path_with_a_control_character_adds_no_key_and_no_icon() {
    for bad in [
        "/i/a\nExec=touch pwned\n.jpg",
        "/i/a\r.jpg",
        "/i/a\t.jpg",
        "/i/a\u{7f}.jpg",
        "/i/a\u{85}.jpg",
    ] {
        let text = desktop_entry("T", "a", "legendary", Some(Path::new(bad)));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.iter().filter(|l| l.starts_with("Exec=")).count(),
            1,
            "{bad:?}: {text:?}"
        );
        assert!(!text.contains("Icon="), "{bad:?}: {text:?}");
        assert!(!text.contains("pwned"), "{bad:?}: {text:?}");
        let keys: Vec<&str> = lines
            .iter()
            .skip(1)
            .map(|l| l.split('=').next().expect("a key"))
            .collect();
        assert_eq!(
            keys,
            ["Name", "Exec", "Terminal", "Type", "Categories"],
            "{bad:?}: {text:?}"
        );
        assert_eq!(lines[0], "[Desktop Entry]");
    }
    let ok = desktop_entry("T", "a", "legendary", Some(Path::new("/i/a b.jpg")));
    assert!(
        ok.contains("\nIcon=/i/a b.jpg\nCategories=Game;\n"),
        "{ok:?}"
    );
}
