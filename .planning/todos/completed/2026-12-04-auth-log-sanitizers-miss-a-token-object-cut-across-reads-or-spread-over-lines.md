---
created: 2026-12-04T05:00:00.000Z
title: "The gog and nile auth sanitizers write a token object cut across two reads, or spread over lines in a chunk that does not parse, as it came"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (apply answers each line of an unparsed chunk alone)
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (chunk_callback sanitizes per read chunk, up to RUNNER_READ_CHUNK)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by quick 261204-nne, which answers a chunk that is not one JSON value line by line. Two shapes still reach
the log as they came, tokens included, because no single line of them parses: a token object cut across two reads,
and an object spread over several lines in a chunk that does not parse whole, such as a pretty-printed reply after a
preamble line. It is not live: gogdl and nile print one flat object to stdout, a pipe separate from stderr.

## Solution

Not decided. Options: buffer a sanitized call's chunks to end of stream in `chunk_callback`, so the whole reply is
parsed once; or redact token-keyed string values textually in a line that does not parse. Record the choice as a
`golden/redaction` delta.

## Resolution (quick 261205-8rk, 2026-12-05)

**Where it lives.** `SanitizedStream` and the by-key pass (`redact_by_key`) in
`src-tauri/crates/gamelib-launch/src/runner/sanitize.rs`, and `SanitizedLog` in `chunk_callback`
(`src-tauri/crates/gamelib-launch/src/runner/call_runner.rs`). The TS `authLogSanitizer` twins were deleted in 88.2-24
(`686537757`) and the TS only names the sanitizer (`gogAuth`, `nileAuth`), so nothing under `src/` changed.

**Decision.** Both of the todo's options, each cut to what it must do. Buffering to the end of the stream alone misses
the spread shape: a reply with a preamble line still does not parse as one value, and no line of a pretty-printed
object parses alone; it would also hold every log line of the call until the call ends. Textual redaction alone misses
the cut: the second half of a token value arrives in the next read with no key in front of it. So a sanitized call
holds, per pipe, only the text after the last LF until its LF arrives. When the held text plus the new read is one
JSON value it is answered at once (whole first, across reads); otherwise everything through the last LF is answered by
`apply` and the rest is held. At most `MAX_HELD` (1 MiB) is held; past it, what is held is answered at once. What is
still held is written when the run's chunk sink is dropped (gamelib-proc's `run_spec` drops it after both pipes
drain, or on cancel, timeout or shutdown; `execute_game` drops it with `capture::tail`'s callback), stdout's before
stderr's, and a wholly held read writes nothing, so it claims no rotation. The stream the caller watches and the byte
window still get every read raw and at once. In `apply`'s line-by-line fallback, a line that is one object or array is
answered as before, and each run of consecutive other lines is answered by key: the value after each quoted token key,
optional JSON whitespace and a colon is replaced whole by `"<redacted>"`, and every other byte of the run, line ends
included, is kept. A string runs to its closing quote not escaped by a backslash, or stops at its line end (less a CR)
or at the run's end; an object or array runs to its matching bracket within the run, counting brackets outside strings,
or stops at the run's end less its final LF or CR LF; any other value runs to the next comma, closing bracket or
whitespace, and an empty one replaces nothing. A key name not followed by a colon is left. This works because a JSON
string cannot hold a raw LF and `json.dumps` never breaks a `"key": value` member across lines, so once no line is
cut, every member sits whole in one line or one run.

**Change.** `pub const MAX_HELD`; `pub struct SanitizedStream` with `new`, `feed` (whole first across reads, else
answer through the last LF and hold the rest, bounded by `MAX_HELD`) and `finish`; a private `SanitizedLog` in
`call_runner.rs` holding one stream per pipe, whose `write` never holds the targets guard across `submit` and whose
`Drop` writes both streams' `finish`. `chunk_callback` keeps its signature; with no sanitizer it writes each read as
before. `apply` now collects runs of unparsed lines for the new private `redact_by_key` (iterative, linear, no
recursion), and `print_redacted` was factored out of `answer_value`. The module doc, `apply`'s doc and
`chunk_callback`'s doc state the rule, the delta and the accepted residuals. Eight new lib tests (the plan said six; it named five in Task 1 and three in Task 2):
`a_line_cut_across_reads_is_held_until_its_lf_and_answered_whole`,
`what_is_still_held_is_answered_at_the_end_of_the_stream`, `a_held_line_longer_than_the_bound_is_answered_at_once`,
`a_run_of_lines_that_do_not_parse_is_redacted_by_key` and `a_token_value_of_each_form_is_redacted_whole_by_key` in
`sanitize.rs`, plus three through `chunk_callback` in `call_runner.rs`
(`a_gog_token_object_cut_across_two_reads_reaches_the_log_redacted`,
`a_held_tail_reaches_the_log_when_the_sink_is_dropped`,
`a_pretty_printed_token_object_after_a_preamble_reaches_the_log_redacted`). The truncated
`{"access_token":"a-synt` entry moved out of `a_chunk_with_no_line_that_parses_comes_back_as_it_was` (13 entries
remain) into the by-key table, where it is redacted.

**Golden.** `golden/redaction/deltas.json` records `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses`,
appended last, the five older reasons byte-identical, and `vectors.json`, `MANIFEST.json`, `golden/runner`, the
crate's `Cargo.toml` and `Cargo.lock` are byte-identical to `dd425006a`. 2 of the 34 sanitize vectors
(`truncated-json`, gog and nile) compare with test-side literals in `BY_KEY_DELTA_VECTORS`, 18 under the l6v delta, 2
under the nne delta, and the other 66 as recorded (88, floor 88). Holding across reads changes no vector, because each
vector is one read. The serde_json oracle checks a by-key line (its member count of `<redacted>`, an unchanged head
through the first member's colon, no `synt`): 24 parsed whole, 2 line by line over 4 lines, 2 by key, 6 handed back.
`the_by_key_delta_is_recorded_and_changes_exactly_the_truncated_vectors` pins the delta and proves, from the inputs
alone, that those 2 are exactly the vectors the rule changes. `golden/runner` is unchanged, because no case there
names `gogAuth` or `nileAuth`.

**Residual.** Accepted, and not filed: a key and its value on different lines with a read cut between them; a token's
object or array value cut by a read in text that does not parse (what follows the cut is answered by its own keys); a
single line over `MAX_HELD` cut inside a token value; a key spelled with escapes (such as `access_token`) in text
that does not parse; and a held line written later than the read that carried it (log timing only). Each needs output
gogdl and nile never print: they print one flat `json.dumps` object to stdout, which never breaks a member across lines
and is far under 1 MiB.

**Verified.** On the Windows host, from a start at `dd425006a` of lib `runner::` 90, `runner::sanitize` 18,
`golden_redaction` 18, `golden_runner` 29, and the whole gamelib-launch crate 445 passed. RED first, Task 1: the two
new `chunk_callback` tests failed (27 others in `runner::call_runner` passed), and the three stream tests failed to
compile (`cannot find type SanitizedStream`, `cannot find value MAX_HELD`). After commit `3527f000f`: lib `runner::` 95,
`golden_redaction` 18, `golden_runner` 29, the whole crate 450 passed and 0 failed, clippy 1.99.1 `-D warnings` and
`cargo fmt --check` clean. RED first, Task 2: exactly the three new lib tests failed; in `golden_redaction` the replay
(naming both `truncated-json` vectors) and the oracle (a by-key line handed back) failed, and the new pinned-set test
passed already, because it reads only the record and the inputs. After commit `5e3de8092`: lib `runner::` 98,
`golden_redaction` 19, `golden_runner` 29, the whole crate 454 passed and 0 failed, clippy and rustfmt clean. Guard
mutations A-I were each seen red and undone: A, `feed` holding nothing (all five Task 1 tests failed); B, an empty
`Drop` (the drop test failed); C, no `MAX_HELD` bound (the bound test failed); D, no whole-first check in `feed` (the
table test and the existing whole-read `chunk_callback` test failed); E, `redact_by_key` returning the run (both by-key
tables, the `chunk_callback` by-key test, the replay and the oracle failed; the pinned-set test does not call the
product); F, no colon check (the value-forms table failed, first on its `note: {"field": ...}` row); G, a string
running past its line end (the value-forms table failed on its CRLF row); H, `a-synt` back in the gog literal (the
pinned-set test, the replay and the oracle failed); I, the nile literal dropped (the pinned-set test, the l6v delta
test, the replay and the oracle failed).
