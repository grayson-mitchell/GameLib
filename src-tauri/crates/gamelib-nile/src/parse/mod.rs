//! The nile output parsers, pure and chunk-aware: no spawn, no clock, no environment, no file. Each module is replayed
//! against the goldens recorded from the TypeScript over the real transcripts (`tests/golden_parsers.rs`,
//! `tests/golden_classify.rs`).
//!
//! - [`classify`]: the sign-in probe's classifiers and the bounded capture they read;
//! - [`lines`]: the line accumulator, the ERROR-level line, the one error line `import` reads, the version text;
//! - [`progress`]: the stateful install and update progress parser (`onInstallOrUpdateOutput`);
//! - [`json`]: the login data, the `list-updates` ids and the install info;
//! - [`js`]: the JavaScript number and text semantics the parsers copy.

pub mod classify;
pub mod js;
pub mod json;
pub mod lines;
pub mod progress;

use regex::Regex;
use std::sync::OnceLock;

/// The names `meta.json`'s `parserMatchCounts` uses (`meta/nileRedact.ts`), in the order [`match_counts`] answers.
pub const MATCH_COUNT_NAMES: [&str; 11] = [
    "percent",
    "eta",
    "bytes",
    "downSpeed",
    "diskSpeed",
    "importError",
    "refreshResponse",
    "refreshFailure",
    "noGamesInstalled",
    "librarySyncSuccess",
    "traceback",
];

const TRACEBACK: &str = "Traceback (most recent call last)";

fn count_literal(text: &str, literal: &str) -> usize {
    text.matches(literal).count()
}

/// How many times each pattern and marker the nile parsers apply matches `text` (one pipe's text, as the transcript
/// recorder counts: a global match), keyed by [`MATCH_COUNT_NAMES`]. The patterns are the ones the parsers themselves
/// use, so a transcript's recorded counts pin them against the real output.
pub fn match_counts(text: &str) -> [(&'static str, usize); 11] {
    static IMPORT: OnceLock<Regex> = OnceLock::new();
    let import = IMPORT.get_or_init(|| {
        Regex::new(r"ERROR \[IMPORT\]:\t([^\n\r\x{2028}\x{2029}]*)")
            .unwrap_or_else(|e| panic!("the import-error pattern does not compile: {e}"))
    });
    let response = classify::refresh_response_re();
    [
        (
            MATCH_COUNT_NAMES[0],
            progress::percent_re().find_iter(text).count(),
        ),
        (
            MATCH_COUNT_NAMES[1],
            progress::eta_re().find_iter(text).count(),
        ),
        (
            MATCH_COUNT_NAMES[2],
            progress::bytes_re().find_iter(text).count(),
        ),
        (
            MATCH_COUNT_NAMES[3],
            progress::down_speed_re().find_iter(text).count(),
        ),
        (
            MATCH_COUNT_NAMES[4],
            progress::disk_speed_re().find_iter(text).count(),
        ),
        (MATCH_COUNT_NAMES[5], import.find_iter(text).count()),
        (MATCH_COUNT_NAMES[6], response.find_iter(text).count()),
        (
            MATCH_COUNT_NAMES[7],
            count_literal(text, classify::NILE_REFRESH_FAILURE_MARKER),
        ),
        (
            MATCH_COUNT_NAMES[8],
            count_literal(text, classify::NILE_NO_GAMES_INSTALLED_MARKER),
        ),
        (
            MATCH_COUNT_NAMES[9],
            count_literal(text, classify::NILE_LIBRARY_SYNC_SUCCESS_MARKER),
        ),
        (MATCH_COUNT_NAMES[10], count_literal(text, TRACEBACK)),
    ]
}
