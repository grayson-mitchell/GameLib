//! Which golden/progress cases each delta in `golden/progress/deltas.json` names (91.2-17, D-48 batch A).
//!
//! Shared by `golden_progress` (which holds each named case to the delta's own expectation) and `transcripts` (which
//! compares the parser's output over the real transcripts to the goldens, and skips the cases a delta names). A case
//! is named here, not found by comparing outputs, so a delta cannot hide a difference it does not name.
//! Each test file that includes this module uses part of it.
#![allow(dead_code)]

/// The cases whose percent differs from the recording once the total is exact: the real transcripts' last digit
/// (the TS rounded the manifest total to two decimals of a MiB), and the one that outgrew its total.
const PERCENT_CASES: &[&str] = &[
    "progress--boundary--no-download-size-line",
    "progress--boundary--percent-over-100",
    "progress--carry-over--aborted-then-full",
    "progress--carry-over--download-size-kept",
    "progress--carry-over--eta-persists",
    "progress--carry-over--install-then-update",
    "progress--install-aborted--line",
    "progress--install-aborted--linux",
    "progress--install-aborted--recorded",
    "progress--install-aborted--recorded-crlf",
    "progress--install-aborted--whole",
    "progress--install-aborted--windows",
    "progress--install-capture-title--line",
    "progress--install-capture-title--linux",
    "progress--install-capture-title--recorded",
    "progress--install-capture-title--recorded-crlf",
    "progress--install-capture-title--windows",
    "progress--update-progress-synthetic--line",
    "progress--update-progress-synthetic--linux",
    "progress--update-progress-synthetic--recorded",
    "progress--update-progress-synthetic--recorded-crlf",
    "progress--update-progress-synthetic--windows",
    "progress--boundary--zero-speeds",
];

/// Whether the delta `key` names the golden case `case`.
pub fn names(key: &str, case: &str) -> bool {
    match key {
        "legendary-progress-zero-speed-is-a-value" => case == "progress--boundary--zero-speeds",
        "legendary-progress-last-match-wins" => [
            "progress--boundary--eta-first-wins",
            "progress--boundary--two-reports-one-chunk",
            "progress--install-capture-title--split-mid-line",
            "progress--install-capture-title--whole",
            "progress--update-progress-synthetic--split-mid-line",
            "progress--update-progress-synthetic--whole",
        ]
        .contains(&case),
        "legendary-progress-percent-is-exact-and-clamped" => PERCENT_CASES.contains(&case),
        "legendary-progress-negative-percent-does-not-wedge" => {
            case == "progress--boundary--negative-percent"
        }
        "legendary-progress-download-size-only-across-a-resume" => {
            case == "progress--carry-over--install-then-update"
        }
        "legendary-progress-fresh-state-per-run" => case == "progress--carry-over--eta-persists",
        "legendary-progress-whole-lines" => [
            "progress--install-aborted--split-mid-line",
            "progress--install-capture-title--split-mid-line",
            "progress--install-memory-error--split-mid-line",
            "progress--update-progress-synthetic--split-mid-line",
        ]
        .contains(&case),
        "legendary-progress-no-total-is-indeterminate" => [
            "progress--boundary--zero-total",
            "progress--boundary--undefined-total",
            "progress--boundary--zero-total-zero-downloaded",
        ]
        .contains(&case),
        other => panic!("no delta is called {other}"),
    }
}

/// Every delta key, for a caller that asks "does any delta name this case".
const KEYS: &[&str] = &[
    "legendary-progress-zero-speed-is-a-value",
    "legendary-progress-last-match-wins",
    "legendary-progress-percent-is-exact-and-clamped",
    "legendary-progress-negative-percent-does-not-wedge",
    "legendary-progress-download-size-only-across-a-resume",
    "legendary-progress-fresh-state-per-run",
    "legendary-progress-whole-lines",
    "legendary-progress-no-total-is-indeterminate",
];

/// Whether any delta names `case`.
pub fn any_names(case: &str) -> bool {
    KEYS.iter().any(|key| names(key, case))
}
