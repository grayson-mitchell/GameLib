//! Shared by the replay tests that read a `stem-deltas.json` (quick 261129-cn1): `golden_text.rs`,
//! `golden_add.rs` and `remove.rs`. A game whose title `sanitize_filename` reduces to nothing (`CON`, `...`)
//! names its shortcut files by its sanitized app name, where the TS wrote a stem-less `.desktop`, `.lnk` or
//! `.app` that two such games shared. `golden/paths/deltas.json` records that answer first; the recorded
//! text, windows and remove cases still carry the TS's stem-less names, so each of them replays against its
//! TS case with the stem-less file name renamed to `<appName>.<ext>`, every other byte unchanged.
//!
//! The one other delta lives here too, [`exe_quote_delta`] (94-34, WR-05): every darwin `run.sh` the Rust
//! writes holds the GameLib executable single-quoted, where the TS double-quoted it, so `golden_text.rs`,
//! `golden_add.rs` and the `addclear-*` remove replay apply it to the recorded `run.sh` text.
//!
//! `golden_paths.rs` reads its own deltas (`paths/deltas.json`, `exists/deltas.json`, which carry the new
//! answer itself) and `golden_windows.rs` replays to a fixed `a.lnk`, so neither includes this module; both
//! only skip `stem-deltas.json` when they list a slice directory.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_shortcuts::sanitize::sanitize_filename;
use serde_json::Value;

/// The file a slice keeps its stem deltas in, beside (never inside) its existing `deltas.json`, whose gates
/// read every key as their own family.
pub const STEM_DELTAS: &str = "stem-deltas.json";

/// Every reason starts with this, so a delta names the change that recorded it.
pub const STEM_DELTA_REASON: &str = "quick 261129-cn1:";

/// The keys whose string values are file paths a stem-less name appears in: a tree entry's `path` and
/// `symlinkTarget`, and the environment variable the Windows writer is handed the `.lnk` path in.
const PATH_KEYS: [&str; 3] = ["path", "symlinkTarget", "GAMELIB_LNK_PATH"];

/// The stem-less file names a path component can be exactly.
const STEMLESS: [&str; 3] = [".app", ".desktop", ".lnk"];

/// `golden/<slice>/stem-deltas.json`: case id to the reason it replays against a renamed path.
pub fn stem_deltas(slice: &str) -> BTreeMap<String, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(slice)
        .join(STEM_DELTAS);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| {
        panic!(
            "{}: not an object from case id to reason: {e}",
            path.display()
        )
    })
}

/// `text` with every component that is exactly a stem-less file name given `app_name` as its stem.
/// Components are split on `/` and `\`, and the separators are kept.
fn rename_stemless(text: &str, app_name: &str) -> String {
    let mut out = String::with_capacity(text.len() + app_name.len());
    let mut start = 0;
    let push = |component: &str, out: &mut String| {
        if STEMLESS.contains(&component) {
            out.push_str(app_name);
        }
        out.push_str(component);
    };
    for (at, c) in text.char_indices() {
        if c == '/' || c == '\\' {
            push(&text[start..at], &mut out);
            out.push(c);
            start = at + c.len_utf8();
        }
    }
    push(&text[start..], &mut out);
    out
}

/// Renames the stem-less name in every path-valued string under `value`, at any depth. Returns how many
/// strings changed.
fn rename_in(value: &mut Value, app_name: &str) -> usize {
    let mut renamed = 0;
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                match child {
                    Value::String(text) if PATH_KEYS.contains(&key.as_str()) => {
                        let new = rename_stemless(text, app_name);
                        if new != *text {
                            *text = new;
                            renamed += 1;
                        }
                    }
                    other => renamed += rename_in(other, app_name),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                renamed += rename_in(item, app_name);
            }
        }
        _ => {}
    }
    renamed
}

/// The case the Rust is expected to reproduce: the golden itself, unless `id` has a stem delta. A delta is
/// the TS case with its stem-less file names written `<appName>.<ext>`. It panics when the delta renames
/// nothing, or the case's app name is empty or not a file name.
pub fn with_stem_delta(id: &str, case: &Value, deltas: &BTreeMap<String, String>) -> Value {
    if !deltas.contains_key(id) {
        return case.clone();
    }
    let app_name = case["input"]["appName"].as_str().unwrap_or_default();
    assert!(
        !app_name.is_empty() && sanitize_filename(app_name) == app_name,
        "{id}: the stem delta needs an appName that is a file name, got {app_name:?}"
    );
    let mut out = case.clone();
    assert!(
        rename_in(&mut out, app_name) > 0,
        "{id}: the stem delta is unused"
    );
    out
}

/// The stem deltas of a slice are exactly its cases whose `input.title` sanitizes to nothing, computed
/// from the goldens' own inputs, and each reason starts with [`STEM_DELTA_REASON`]. A stem case with no
/// delta, or a delta for any other case, fails.
pub fn assert_stem_delta_set(
    slice: &str,
    cases: &BTreeMap<String, Value>,
    deltas: &BTreeMap<String, String>,
) {
    let want: BTreeSet<&String> = cases
        .iter()
        .filter(|(_, case)| {
            case["input"]["title"]
                .as_str()
                .is_some_and(|title| sanitize_filename(title).is_empty())
        })
        .map(|(id, _)| id)
        .collect();
    assert!(
        !want.is_empty(),
        "{slice}: no recorded case has a title that sanitizes to nothing"
    );
    assert_eq!(
        deltas.keys().collect::<BTreeSet<_>>(),
        want,
        "{slice}: the stem deltas are not the cases whose title sanitizes to nothing"
    );
    for (id, reason) in deltas {
        assert!(
            reason.starts_with(STEM_DELTA_REASON),
            "{slice}/{id}: the reason does not start with {STEM_DELTA_REASON}"
        );
    }
}

/// Names the change that recorded the executable-quote delta.
pub const EXE_QUOTE_DELTA_REASON: &str =
    "94-34 WR-05: run.sh single-quotes the GameLib executable path (the TS double-quoted it, where $, backtick and \\ still expand)";

/// The recorded `run.sh` text with its one double-quoted `<SHELL_EXE>` fill token before ` --no-gui` written
/// single-quoted, every other byte unchanged (the Rust's `sh_single_quote` of the filled path, given
/// [`assert_exe_quote_fill_is_literal`]). It panics when that form is not found exactly once, so an unused or
/// ambiguous delta fails rather than passes.
pub fn exe_quote_delta(id: &str, run_sh_utf8: &str) -> String {
    let anchor = "\"<SHELL_EXE>\" --no-gui";
    assert_eq!(
        run_sh_utf8.matches(anchor).count(),
        1,
        "{id}: {EXE_QUOTE_DELTA_REASON}: the recorded run.sh does not hold {anchor} exactly once"
    );
    run_sh_utf8.replacen(anchor, "'<SHELL_EXE>' --no-gui", 1)
}

/// The delta assumes the filled executable path holds no `'`, so the single-quoted form is the path between
/// two quotes. Panics when a profile's executable path breaks that.
pub fn assert_exe_quote_fill_is_literal(shell_exe: &Path) {
    assert!(
        !shell_exe.to_string_lossy().contains('\''),
        "{}: the profile's executable path holds a quote, so the exe-quote delta would not apply",
        shell_exe.display()
    );
}
