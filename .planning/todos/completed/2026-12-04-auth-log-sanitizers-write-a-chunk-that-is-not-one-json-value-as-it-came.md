---
created: 2026-12-04T03:00:00.000Z
title: "The gog and nile auth sanitizers write a chunk that is not one JSON value as it came, tokens included"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (apply hands back a line that does not parse)
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (chunk_callback sanitizes per read chunk, up to RUNNER_READ_CHUNK)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json (sanitize-gog-two-objects-in-one-chunk, sanitize-nile-two-objects-in-one-chunk)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by quick 261204-l6v. A chunk whose whole text is not one JSON value is written to the log as it came, so
any token in it is in the clear. That covers a token object plus a preamble line or a second value, and a token
object cut across two reads. The recorded `two-objects-in-one-chunk` vectors show it. gogdl and nile print one flat
object to stdout, separate from stderr, so it is not live.

## Solution

Not decided. Options: fall back to sanitizing line by line when the whole chunk does not parse, keeping the
whole-chunk parse first so pretty-printed replies still redact; buffer a sanitized call's chunks to line or
end-of-stream boundaries in `chunk_callback`; or redact token-keyed string values textually in a line that does not
parse. Record the choice as a `golden/redaction` delta.

## Resolution (quick 261204-nne, 2026-12-04)

**Where it lives.** Only in `LogSanitizer::apply` (`src-tauri/crates/gamelib-launch/src/runner/sanitize.rs`). The TS
`authLogSanitizer` twins were deleted in 88.2-24 (`686537757`), the TS only names the sanitizer (`gogAuth`,
`nileAuth`), and `authLogSanitizer` is a forbidden identifier in `launchPortComplete.test.ts`, so nothing under `src/`
changed. `chunk_callback` in `call_runner.rs` still calls `sanitizer.apply(text)` per read chunk and was not edited.

**Decision.** The todo's first option, chosen by the batch item: the whole-chunk parse first, then line by line. A
chunk that is one JSON value is answered exactly as before and never split, so a pretty-printed reply still redacts.
Otherwise the chunk is split after each LF and each line is answered by the same one-value rule. A line that is one
object or array is redacted at any depth and printed as `JSON.stringify` plus one LF; a CR before its LF is JSON
whitespace and goes. Every other line (text, blank, a primitive, a fragment) comes back byte for byte with its own
line end. A last line with no LF that parses gains one LF; one that does not parse stays as it came. The split is at
LF only: gogdl and nile are Python and print LF, or CRLF on Windows, and a lone CR is not a separator. The other two
options (buffering chunks in `chunk_callback`, textual redaction of an unparsed line) were not taken because the item
chose this one; they remain open for the residual below.

**Change.** A private `answer_value` holds the one-value rule (`None` only when the text is not one JSON value), and
`apply` (its parameter renamed `chunk`, signature unchanged) returns `answer_value(chunk)` when it is `Some` and
otherwise maps `chunk.split_inclusive('\n')` through it, falling back to the line itself. The module doc and `apply`'s
doc state the rule, the delta and the residual. `a_line_that_does_not_parse_comes_back_as_it_was` was renamed
`a_chunk_with_no_line_that_parses_comes_back_as_it_was`, lost its two-objects entry and gained five multi-line ones.
New tests: `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` (eight cases, no `synth` survives) and
`a_chunk_that_parses_whole_is_answered_whole_before_any_split` (four cases, one with the token's value on its own
line).

**Golden.** `golden/redaction/deltas.json` records `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`,
appended last, the four older reasons byte-identical, and `vectors.json` and `MANIFEST.json` are byte-identical. 2 of
the 34 sanitize vectors (`two-objects-in-one-chunk`, gog and nile) compare with test-side literals in
`LINE_BY_LINE_DELTA_VECTORS`, 18 under the l6v delta, and the other 68 as recorded (88, floor 88). The serde_json
oracle checks an unparsed chunk line by line (24 parsed whole, 2 answered line by line over 4 lines, 8 handed back).
`the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors` pins the delta and proves, from the inputs
alone, that those 2 are exactly the vectors the rule changes. `golden/runner` is unchanged, because no case there
names `gogAuth` or `nileAuth`.

**Residual.** A token object cut across two reads, and an object spread over several lines in a chunk that does not
parse whole (a pretty-printed reply after a preamble line), have no line that parses and are still written as they
came, as before. Filed as `2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines`.
It is not live: gogdl and nile print one flat object to stdout, a pipe separate from stderr.

**Verified.** On the Windows host, from a start of lib `runner::` 88, `golden_redaction` 17, `golden_runner` 29. RED
first: `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` failed (17 others passed), and in `golden_redaction`
the replay (naming both `two-objects-in-one-chunk` vectors) and the oracle (on the `answered` candidate) failed. After
commit `751f73720`: `runner::sanitize` 18, lib `runner::` 90, `golden_redaction` 17, `golden_runner` 29, the whole
gamelib-launch crate 436 passed and 0 failed (26 binaries), clippy 1.99.1 `-D warnings` and `cargo fmt --check`
clean. After commit `ab5866d37`: `golden_redaction` 18, the whole crate 437 passed and 0 failed, clippy and rustfmt
clean. Guard mutations A-E were each seen red and undone: A, the old rule in `apply` (the line-by-line unit test, the
replay and the oracle failed); B, no whole-chunk parse (the whole-first unit test, the nested-whitespace unit test,
the replay on both `pretty-printed-input` vectors and the oracle failed); C, an unterminated last line left unparsed
(the line-by-line unit test failed); D, `a-synth` back in the gog literal (the new delta test, the replay and the
oracle failed); E, the nile literal dropped (the new delta test, the l6v delta test, the replay and the oracle
failed).
