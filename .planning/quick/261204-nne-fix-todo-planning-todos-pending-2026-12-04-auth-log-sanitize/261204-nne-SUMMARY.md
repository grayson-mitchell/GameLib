---
phase: quick-261204-nne
plan: 01
status: complete
subsystem: launch
tags: [rust, gamelib-launch, sanitizer, redaction, golden, logs]
requires:
  - quick 261204-l6v (auth-sanitizers-redact-at-any-depth-and-add-no-key)
provides:
  - line-by-line fallback in LogSanitizer::apply behind the whole-chunk parse
  - golden/redaction delta auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value
affects:
  - gog and nile auth log output (per-game and runner log writers)
tech-stack:
  added: []
  patterns:
    - whole-chunk parse first, then split_inclusive('\n') per line through the same one-value rule
key-files:
  created:
    - .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
    - .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md (moved from pending/)
decisions:
  - "A gog or nile chunk that is not one JSON value is answered line by line, after the whole-chunk parse (the todo's first option, chosen by the batch item)"
  - "Split at LF only; a parsed line's CR goes, an unparsed line keeps its own end, a parsed last line gains one LF"
metrics:
  duration: ~45 min
  completed: 2026-12-04
actuals:
  tokens: 12700    # chars/4 over the realized diff (50833 chars)
  tasks: 3
  commits: 3
plan_head_before: 8e09aaf014aac4441d2edaab1c484cb980fc19d2
plan_head_after: 9035220f8b6271cd04638caa75d1cff10f2d6908
---

# Phase quick-261204-nne Plan 01: Auth sanitizers answer an unparsed chunk line by line Summary

The gog and nile auth log sanitizers now parse the whole chunk first and, when it is not one JSON value, answer it
line by line. A token object next to a preamble line or a second value is now redacted instead of written in the clear.
The change is recorded as golden/redaction delta `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 | Line-by-line fallback, tests, golden delta | 751f73720 | sanitize.rs, golden_redaction.rs, deltas.json |
| 2 | Pin the delta to exactly the split vectors; guard mutations A-E | ab5866d37 | golden_redaction.rs |
| 3 | Close the todo, file the residual, refresh graphify | 9035220f8 | completed/ todo (git mv), new pending todo |

## What changed

- `LogSanitizer::apply(&self, chunk)` returns `answer_value(chunk)` when the chunk is one JSON value (the behaviour
  is unchanged). Otherwise it maps `chunk.split_inclusive('\n')` through the private `answer_value`, falling back to
  the line itself. Its signature is unchanged, and `call_runner.rs` was not edited.
- `answer_value(&self, text) -> Option<String>` returns `None` only when the text is not one value. A primitive comes
  back as it came. An object or array is redacted and printed as `JSON.stringify` plus LF.
- The module doc and `apply`'s doc state the whole-first rule, the line-end rules, the delta name and the residual.
- Tests: `a_line_that_does_not_parse_comes_back_as_it_was` was renamed to
  `a_chunk_with_no_line_that_parses_comes_back_as_it_was`. Its two-objects entry was removed and five multi-line
  entries were added. Two tests are new: `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` (8 cases) and
  `a_chunk_that_parses_whole_is_answered_whole_before_any_split` (4 cases).
- golden_redaction.rs:
  - Adds `LINE_BY_LINE_DELTA` and `LINE_BY_LINE_DELTA_VECTORS` (2 test-side literals). `wanted_output` chains the two
    delta tables.
  - The replay gains a presence loop, the deltas key list has 5 keys, and the l6v test's unchanged count is 14.
  - The oracle's checks (a)-(d) moved into `oracle_check_answer`, plus a line-by-line arm. Its closing figures: 12/12
    parsed, 2 answered line by line, 4 lines, 8 handed back.
  - The new test `the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors` computes the changed set
    from the inputs alone.
- deltas.json: one key appended last, laid out by Python `json.dumps(indent=2, ensure_ascii=False)` plus LF. The four
  older reasons are byte-identical.

## Verification

- Start (precondition met): lib `runner::` 88, `golden_redaction` 17, `golden_runner` 29, all 0 failed.
- RED (Task 1):
  - `--lib runner::sanitize`: `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` FAILED, 17 passed.
  - `--test golden_redaction`: `golden_redaction_replays_every_vector` FAILED, naming
    `sanitize-gog-two-objects-in-one-chunk` and `sanitize-nile-two-objects-in-one-chunk`. The oracle FAILED on
    `sanitize-gog-two-objects-in-one-chunk (answered)` (0 redactions where 1 was wanted). 15 passed.
- After Task 1 (751f73720):
  - `runner::sanitize` 18 passed (the 3 named tests ok), lib `runner::` 90, `golden_redaction` 17, `golden_runner` 29.
  - Whole crate: 26 binaries, 436 passed, 0 failed.
  - clippy 1.99.1 `-D warnings` exit 0, `cargo fmt --check` exit 0.
  - deltas.json python gate printed 5.
  - `git diff --quiet 8e09aaf01` over vectors.json, MANIFEST.json, golden/runner, call_runner.rs and Cargo.toml: exit 0.
  - Commit path gate 0. Prettier file-info gate 0, so cargo fmt is the formatter check.
- After Task 2 (ab5866d37):
  - The 3 named golden tests ok. `golden_redaction` 18, `golden_runner` 29, lib `runner::` 90.
  - Whole crate: 26 binaries, 437 passed, 0 failed. clippy and fmt exit 0.
  - sanitize.rs clean against HEAD. Commit path gate 0. `inferredParser null` count 1.
- Guard mutations. Each was applied from a scratch copy, run, then restored by copying back (no `git checkout`):
  - **A** (`apply` returns the chunk as it came when the whole parse fails):
    `a_chunk_that_is_not_one_value_is_sanitized_line_by_line`, `golden_redaction_replays_every_vector` and
    `every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds` FAILED.
  - **B** (no whole-chunk parse): `a_chunk_that_parses_whole_is_answered_whole_before_any_split` and
    `a_nested_token_is_redacted_and_whitespace_around_the_value_is_allowed` FAILED. The replay FAILED on
    `sanitize-gog-pretty-printed-input` and `sanitize-nile-pretty-printed-input`, and the oracle FAILED.
  - **C** (an unterminated last line is left as it came even when it parses):
    `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` FAILED. golden_redaction stays green, as expected,
    because no vector has an unterminated parsable last line.
  - **D** (`a-synth` back in the gog literal):
    `the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors`, the replay and the oracle FAILED.
  - **E** (nile entry dropped, array length 1): the new delta test (the computed set differs),
    `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` (its unchanged count moves to 15), the
    replay and the oracle FAILED.
- Task 3: `pnpm -s planning-gates` 12/12.

## Deviations from Plan

None in the plan's substance. Two mutations failed more tests than the plan listed:

- B also failed the existing `a_nested_token_is_redacted_and_whitespace_around_the_value_is_allowed`. Its input is
  `" \n{ ... }\r\n"`; split first, the leading blank line is kept.
- E also failed the l6v delta test, whose unchanged count rises.

Both are extra bite, not gaps.

## Known Stubs

None.

## Threat Flags

None. No new surface: the fallback re-parses an already-received chunk of at most 64 KiB under the same `MAX_DEPTH`
bound, with no spawn, task, timer or dependency.

## Self-Check: PASSED

All five written files exist. Commits 751f73720, ab5866d37 and 9035220f8 are in the log, and `git rev-list --count 8e09aaf01..HEAD` is 3.

Note: `git diff-tree -M` shows the todo move as a delete plus an add, not a rename. The move was made with `git mv`, but the appended Resolution leaves the two sides under git's 50% similarity threshold.
