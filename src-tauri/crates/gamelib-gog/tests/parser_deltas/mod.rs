//! Which golden/parsers cases each delta in `golden/parsers/deltas.json` names (92-13, D-13 fix as you go).
//!
//! Shared by `golden_parsers` (which holds each named case to the delta's own expectation) and 92-21's install replay
//! (which compares the parser's output over the real transcripts to the goldens, and skips the cases a delta names). A
//! case is named here, not found by comparing outputs, so a delta cannot hide a difference it does not name.
//! Each test file that includes this module uses part of it.
#![allow(dead_code)]

/// Whether the delta `key` names the golden case `case`.
pub fn names(key: &str, case: &str) -> bool {
    match key {
        "gog-progress-whole-lines" => [
            "boundary--field-cut-across-pieces",
            "progress--install-capture-title--split-mid-line",
            "progress--install-interrupted--split-mid-line",
            "progress--install-resumed--split-mid-line",
            "progress--repair-capture-title--split-mid-line",
            "progress--update-capture-title--split-mid-line",
        ]
        .contains(&case),
        other => panic!("no delta is called {other}"),
    }
}

/// Every delta key, for a caller that asks "does any delta name this case".
const KEYS: &[&str] = &["gog-progress-whole-lines"];

/// Whether any delta names `case`.
pub fn any_names(case: &str) -> bool {
    KEYS.iter().any(|key| names(key, case))
}
