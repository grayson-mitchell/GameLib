//! The test-side oracle for the spawnAsync and runWineCommand result window. The TS `memoryLog` kept the last
//! 50 reads of each stream. Quick 261128-spr made it the last 4 MiB of each stream, raw. Quick 261204-5kx
//! bounds that by the escaped length: each stream answers the longest tail whose JSON string form is at most
//! 4 MiB, so a reply fits the sidecar's 10 MiB line, and plain text keeps its last 4 MiB. The TS recorders
//! were deleted in 88.2-24, so the recorded `result.json` stays as the TS wrote it, and the replays derive the
//! expected text here, from the recorded chunks, with the rule written out independently of the production
//! window: this module calls no `gamelib_launch` function and measures the escaped length with serde_json
//! itself (never a hand-written escape table, which is what production carries and what is under test), so a
//! replay compares two derivations of the same rule rather than one against itself.
//!
//! A replay first checks that the recorded text is exactly what the recorded rule ([`recorded_raw`]) makes of
//! the recorded chunks, and only then substitutes this rule's text ([`tail`]), so the substitution can replace
//! window text and nothing else.
#![allow(dead_code)]

use std::collections::HashMap;

/// How many reads the TS window kept of each stream.
pub const RECORDED_WINDOW_READS: usize = 50;

/// The most bytes one stream's answer takes once written as a JSON string (serde_json's escaping, without
/// the quotes).
pub const WINDOW_BYTES: usize = 4 * 1024 * 1024;

/// The texts of the reads of one stream (`Some("stdout")`) or of every stream (`None`), in order, from
/// `(stream, text)` pairs.
pub fn reads<'a>(
    chunks: impl IntoIterator<Item = (&'a str, &'a str)>,
    stream: Option<&str>,
) -> Vec<&'a str> {
    chunks
        .into_iter()
        .filter(|(s, _)| stream.map_or(true, |want| *s == want))
        .map(|(_, text)| text)
        .collect()
}

/// The TS `spawnAsync` and `runWineCommand` rule: the last 50 reads, joined with nothing.
pub fn recorded_raw(reads: &[&str]) -> String {
    let from = reads.len().saturating_sub(RECORDED_WINDOW_READS);
    reads[from..].concat()
}

/// The length of `text` as serde_json writes it in a JSON string, without the two quotes.
fn escaped_len(text: &str) -> usize {
    serde_json::to_string(text).expect("a str serialises").len() - 2
}

/// The escaped-length rule (quick 261204-5kx): the longest suffix of the reads concatenated, starting on a
/// character boundary, whose JSON string form is at most [`WINDOW_BYTES`].
pub fn tail(reads: &[&str]) -> String {
    let all = reads.concat();
    if escaped_len(&all) <= WINDOW_BYTES {
        return all;
    }
    // The escaped length shrinks as the cut moves forward: walk back from the end, each character costing
    // what serde_json writes for it alone (cached, so a 5 MiB debug-build run stays fast).
    let mut cost_of: HashMap<char, usize> = HashMap::new();
    let mut total = 0;
    let mut cut = all.len();
    for (at, c) in all.char_indices().rev() {
        let cost = *cost_of
            .entry(c)
            .or_insert_with(|| escaped_len(c.encode_utf8(&mut [0; 4])));
        if total + cost > WINDOW_BYTES {
            break;
        }
        total += cost;
        cut = at;
    }
    let answer = &all[cut..];
    // The oracle proves its own answer with whole-string serde_json calls: it fits, and one more character
    // would not.
    assert!(
        escaped_len(answer) <= WINDOW_BYTES,
        "the oracle's tail does not fit"
    );
    if cut > 0 {
        let previous = (0..cut).rev().find(|i| all.is_char_boundary(*i)).unwrap();
        assert!(
            escaped_len(&all[previous..]) > WINDOW_BYTES,
            "the oracle's tail is not the longest"
        );
    }
    answer.to_string()
}
