//! The test-side oracle for the result window (quick 261128-spr). The TS `memoryLog` kept the last 50 reads
//! of each stream and `callRunner` trimmed each read; Rust now keeps the last 4 MiB of each stream raw and
//! trims a `callRunner` result once. The TS recorders were deleted in 88.2-24, so the recorded `result.json`
//! and `calls.json` stay as the TS wrote them, and the replays derive the expected text here, from the
//! recorded chunks, with rules written out independently of the production window: this module calls no
//! `gamelib_launch` function, so a replay compares two derivations of the same rule rather than one against
//! itself.
//!
//! A replay first checks that the recorded text is exactly what the recorded rule ([`recorded_trimmed`] or
//! [`recorded_raw`]) makes of the recorded chunks, and only then substitutes the byte rule's text
//! ([`trimmed`] or [`tail`]), so the substitution can replace window text and nothing else.
#![allow(dead_code)]

/// How many reads the TS window kept of each stream.
pub const RECORDED_WINDOW_READS: usize = 50;

/// How many bytes the Rust window keeps of each stream.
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

fn last_reads<'a>(reads: &[&'a str]) -> Vec<&'a str> {
    let from = reads.len().saturating_sub(RECORDED_WINDOW_READS);
    reads[from..].to_vec()
}

/// The TS `callRunner` rule: the last 50 reads, each trimmed with the JavaScript whitespace set, joined with
/// `separator`.
pub fn recorded_trimmed(reads: &[&str], separator: &str) -> String {
    last_reads(reads)
        .into_iter()
        .map(|r| r.trim_matches(gamelib_log::format::is_js_space))
        .collect::<Vec<_>>()
        .join(separator)
}

/// The TS `spawnAsync` and `runWineCommand` rule: the last 50 reads, joined with nothing.
pub fn recorded_raw(reads: &[&str]) -> String {
    last_reads(reads).concat()
}

/// The byte rule: the reads concatenated, and over [`WINDOW_BYTES`] the last [`WINDOW_BYTES`] bytes, the cut
/// moved forward to a character boundary.
pub fn tail(reads: &[&str]) -> String {
    let all = reads.concat();
    if all.len() <= WINDOW_BYTES {
        return all;
    }
    let mut cut = all.len() - WINDOW_BYTES;
    while !all.is_char_boundary(cut) {
        cut += 1;
    }
    all[cut..].to_string()
}

/// The byte rule for `callRunner`: [`tail`] trimmed once with the JavaScript whitespace set.
pub fn trimmed(reads: &[&str]) -> String {
    tail(reads)
        .trim_matches(gamelib_log::format::is_js_space)
        .to_string()
}
