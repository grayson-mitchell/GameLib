---
created: 2026-11-27T11:00:00.000Z
title: "gog and nile authLogSanitizer redact top-level keys only, and add a redacted key for every key a line lacks"
area: launch
files:
  - src/backend/storeManagers/gog/user.ts:102 (authLogSanitizer assigns four keys on the parsed object)
  - src/backend/storeManagers/nile/user.ts:120 (authLogSanitizer assigns four keys on the parsed object)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json (sanitize-gog-nested-objects, sanitize-nile-nested-objects, sanitize-gog-some-keys-absent, sanitize-gog-no-token-keys)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-03 `redaction` golden (D-20: kept as recorded, not fixed there).
Both sanitizers parse the line and assign the redacted marker to four top-level keys. A token under a nested object
(`{"outer":{"access_token":"x"}}`) is written through unchanged. A JSON line that never carried a token key (a plain
status object, `{}`) gains all four keys set to `<redacted>`, so the logged line no longer matches what the CLI
printed. gogdl and nile print flat token objects today, so neither case is live.

## Solution

Not part of the port. The Rust sanitizers replay the golden as it is. After that, decide whether to redact at any
depth and to leave absent keys absent, in one deliberate change recorded in a delta.

## Resolution (quick 261204-l6v, 2026-12-04)

**Where it lived.** The TS `authLogSanitizer` functions this todo points at (`gog/user.ts:102`, `nile/user.ts:120`)
were deleted in 88.2-24 (`686537757`), after 88.2-22 (`c59633983`) moved the call sites to the names `gogAuth` and
`nileAuth`. The rule lives only in `LogSanitizer::apply` (`src-tauri/crates/gamelib-launch/src/runner/sanitize.rs`),
and the TS, which only names the sanitizer, is unchanged. `authLogSanitizer` is a forbidden identifier in
`launchPortComplete.test.ts`, so no twin can come back.

**Decision.** Each sanitizer redacts its four keys wherever they appear as an object key, at any depth, through
objects and arrays (a top-level array included). A matched key keeps its place; its value, of any type, is replaced
whole by the string `<redacted>` and is not entered. A key the line does not hold is not added. Matching is by exact
key, so a key name that appears as a string value is untouched. Unchanged: a chunk that is not one JSON value, and a
top-level primitive, come back as they came; a parsed object or array is still printed as `JSON.stringify` prints it
plus one LF; and nesting past 512 is still not parsed. Re-printing was kept because passing token-free lines through
verbatim would be a second behaviour change the todo did not ask for, and re-printing loses no secret.

**Change.** `apply` now runs a private recursive walk (`redact`) over the parsed object or array with the
sanitizer's keys, in place of the top-level `set` loop (`set` stays, for the parser's repeated keys). The four-tokens
test was renamed `a_gog_line_loses_the_tokens_it_holds_and_keeps_the_rest_in_order`, the nested-left test was
replaced by `a_nested_token_is_redacted_and_whitespace_around_the_value_is_allowed`, and the other re-expected tests
now assert exact output rather than a prefix. New tests: `a_token_key_is_redacted_at_any_depth_through_objects_and_arrays`,
`a_line_without_a_token_key_gains_no_key`, `a_token_value_of_any_type_is_replaced_whole` and
`a_token_at_the_deepest_parsed_level_is_redacted` (511 arrays deep, the deepest the parse accepts).

**Golden.** `golden/redaction/deltas.json` records `auth-sanitizers-redact-at-any-depth-and-add-no-key`, and
`vectors.json` and `MANIFEST.json` are byte-identical. 18 of the 34 sanitize vectors compare with test-side literals
(`SANITIZER_DELTA_VECTORS`), and the rest compare as recorded (88, floor 88).
`the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` pins the delta, and
`every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds` checks every answer, both the replay's
expectation and the product's, against a serde_json oracle (24 parsed, 10 handed back). `golden/runner` is
unchanged, because no case there names `gogAuth` or `nileAuth`.

**Residual.** A chunk holding a token object and anything else (a preamble, a second value), or a token object cut
across two reads, does not parse and is still written as it came, tokens included. It is filed as
`2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came`. It is not live: gogdl and nile
print one flat object to stdout, a pipe separate from stderr.

**Verified.** On the Windows host. RED first: 10 sanitize unit tests failed, the replay failed naming the 18 vectors,
and both deltas tests failed. After commit `d7749bc1f`: lib `runner::` 86 passed, `golden_redaction` 16,
`golden_runner` 29, the whole gamelib-launch crate 431 passed and 0 failed (26 binaries), clippy 1.99.1
`-D warnings` and `cargo fmt --check` clean. After commit `324b0531d`: lib `runner::` 88, `golden_redaction` 17,
`golden_runner` 29, the whole crate 434 passed and 0 failed, clippy and rustfmt clean. Four guard mutations were seen
red and undone: replace only string values (the any-type and any-depth tests failed), `MAX_DEPTH` 256 (the
deepest-level test failed), push absent keys after the walk (the oracle, the replay and 10 unit tests failed), and
`nested-synth` back in a delta literal (the oracle, the replay and the delta test failed).
