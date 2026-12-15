//! Which golden/parsers cases each delta in `golden/parsers/deltas.json` names (92-13, D-13 fix as you go).
//!
//! Shared by `golden_parsers` (which holds each named case to the delta's own expectation) and 92-21's install replay
//! (which compares the parser's output over the real transcripts to the goldens, and skips the cases a delta names). A
//! case is named here, not found by comparing outputs, so a delta cannot hide a difference it does not name.
//! Each test file that includes this module uses part of it.
#![allow(dead_code)]

/// The cases whose golden loses a held zero: the zero speeds and the 0.00 percent every real download starts with, read
/// again and replaced by the next chunk (or dropped when it lacked the line).
const ZERO_CASES: &[&str] = &[
    "boundary--zero-percent-refill",
    "carry-over--cleared-between-runs",
    "carry-over--interrupted-then-resumed",
    "carry-over--two-apps",
    "progress--install-capture-title--crlf",
    "progress--install-capture-title--line",
    "progress--install-capture-title--linux--recorded",
    "progress--install-capture-title--recorded",
    "progress--install-capture-title--split-mid-line",
    "progress--install-capture-title--win32--recorded",
    "progress--install-interrupted--crlf",
    "progress--install-interrupted--line",
    "progress--install-interrupted--linux--recorded",
    "progress--install-interrupted--recorded",
    "progress--install-interrupted--split-mid-line",
    "progress--install-interrupted--win32--recorded",
    "progress--install-resumed--crlf",
    "progress--install-resumed--line",
    "progress--install-resumed--linux--recorded",
    "progress--install-resumed--recorded",
    "progress--install-resumed--split-mid-line",
    "progress--install-resumed--win32--recorded",
    "progress--repair-capture-title--line",
    "progress--repair-capture-title--split-mid-line",
    "progress--update-capture-title--line",
    "progress--update-capture-title--split-mid-line",
];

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
        "gog-progress-zero-is-a-value" => ZERO_CASES.contains(&case),
        "gog-progress-last-match-wins" => [
            "boundary--zero-percent-refill",
            "carry-over--cleared-between-runs",
            "carry-over--interrupted-then-resumed",
            "carry-over--two-apps",
            "progress--install-capture-title--crlf",
            "progress--install-capture-title--line",
            "progress--install-capture-title--linux--recorded",
            "progress--install-capture-title--recorded",
            "progress--install-capture-title--split-mid-line",
            "progress--install-capture-title--whole",
            "progress--install-capture-title--win32--recorded",
            "progress--install-interrupted--crlf",
            "progress--install-interrupted--line",
            "progress--install-interrupted--linux--recorded",
            "progress--install-interrupted--recorded",
            "progress--install-interrupted--split-mid-line",
            "progress--install-interrupted--whole",
            "progress--install-interrupted--win32--recorded",
            "progress--install-resumed--crlf",
            "progress--install-resumed--line",
            "progress--install-resumed--linux--recorded",
            "progress--install-resumed--recorded",
            "progress--install-resumed--split-mid-line",
            "progress--install-resumed--whole",
            "progress--install-resumed--win32--recorded",
            "progress--update-capture-title--line",
            "progress--update-capture-title--whole",
        ]
        .contains(&case),
        "gog-progress-fresh-state-per-run" => case == "carry-over--held-fields-across-runs",
        other => panic!("no delta is called {other}"),
    }
}

/// Every delta key, for a caller that asks "does any delta name this case".
const KEYS: &[&str] = &[
    "gog-progress-whole-lines",
    "gog-progress-zero-is-a-value",
    "gog-progress-last-match-wins",
    "gog-progress-fresh-state-per-run",
];

/// Whether any delta names `case`.
pub fn any_names(case: &str) -> bool {
    KEYS.iter().any(|key| names(key, case))
}
