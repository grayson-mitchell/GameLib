---
phase: quick-261205-8rk
plan: 01
status: complete
subsystem: launch
tags: [sanitizer, redaction, golden, gog, nile, logging]
requires:
  - quick 261204-nne (line-by-line fallback in LogSanitizer::apply)
provides:
  - SanitizedStream (per-pipe hold of a line cut by a read, MAX_HELD 1 MiB)
  - by-key redaction of runs of unparsed lines (redact_by_key)
  - golden/redaction delta auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses
affects:
  - chunk_callback (call_runner.rs) for sanitized calls
tech-stack:
  added: []
  patterns:
    - end-of-stream signal taken from the ChunkSink's Drop (no new API on ChunkSink)
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
    - .planning/todos/completed/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md (moved from pending/)
decisions:
  - "Both of the todo's options, each cut down: hold only the text after the last LF per pipe (whole first across reads, MAX_HELD 1 MiB, flushed when the sink drops), and redact by key only in runs of lines that do not parse"
  - "Five residuals accepted and not filed (they need output gogdl and nile never print): key and value on different lines with a read cut between them; an object/array value cut by a read in unparsed text; a line over MAX_HELD cut inside a value; escaped key names in unparsed text; held-line log timing"
metrics:
  duration: "~25 min"
  completed: 2026-12-05
estimate:
  tokens: 60000
  tasks: 3
actuals:
  tokens: 20000
  tasks: 3
  commits: 3
plan_head_before: dd425006aebbfc53a301a5518ff1efd585ac4fef
plan_head_after: ad87ec1fdcb3db8b9d02b635f5831fe5ba8d5822
---

# Phase quick-261205-8rk Plan 01: Auth sanitizers hold a cut line and redact by key Summary

The gog and nile auth log sanitizers now close both residual shapes. Each pipe of a sanitized call holds the text after its last LF until the LF arrives, so a token object cut across reads is answered whole. A run of lines with no line that parses is redacted by key (the value after a quoted token key and a colon is replaced whole, every other byte kept), so a pretty-printed reply after a preamble line no longer leaks. The change is recorded as one `golden/redaction` delta, with its 2 changed vectors pinned.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | `3527f000f` | fix(quick-261205-8rk): a sanitized call holds a line cut by a read until its LF, so a token object cut across reads reaches the log redacted |
| 2 | `5e3de8092` | fix(quick-261205-8rk): the auth sanitizers redact by key in a run of lines that do not parse, recorded as a golden delta |
| 3 | `ad87ec1fd` | docs(quick-261205-8rk): close the cut-across-reads sanitizer todo |

Each commit holds exactly its task's paths: the per-commit path gates printed 0 for all three. No file under `src/` was touched.

## What changed

- **sanitize.rs**:
  - New: `pub const MAX_HELD` (1 MiB) and `pub struct SanitizedStream` with `new`, `feed` and `finish`. `feed` answers whole first across reads; otherwise it answers through the last LF and holds the rest, up to the bound.
  - `apply` now collects consecutive unparsed lines into runs and answers each run with the new private `redact_by_key`. That pass is iterative and linear, with extents for strings, objects/arrays and other values.
  - `print_redacted` was factored out of `answer_value`.
  - The module doc and `apply`'s doc were rewritten. They cover whole first, line by line, runs by key with their extents, the held stream, the delta name and the five residuals.
- **call_runner.rs**:
  - New private `SanitizedLog`: one stream per pipe. `write` drops the targets guard before `submit`, and `submit` skips an empty text, so a wholly held read writes no empty entry and claims no rotation. Its `Drop` writes `finish` of stdout, then stderr.
  - `chunk_callback` keeps its signature. The path with no sanitizer is unchanged, and the observer and the byte window still get each read raw and at once.
- **golden_redaction.rs**:
  - New: `BY_KEY_DELTA`, `BY_KEY_DELTA_VECTORS` (2 hand-written literals), the oracle helper `oracle_key_members`, and the test `the_by_key_delta_is_recorded_and_changes_exactly_the_truncated_vectors`.
  - `wanted_output` and the replay are chained to the new table. The deltas-file test now expects six keys, and the l6v test expects 12 unchanged vectors.
  - The oracle gained a by-key arm. Its counts are now 24 parsed, 2 line by line over 4 lines, 2 by key and 6 handed back.
- **deltas.json**: one key appended last via a `python -I` script, keeping the `json.dumps(indent=2, ensure_ascii=False)` layout plus LF. The five older reasons are byte-identical; the python gate printed `6`.

## Test counts observed (Windows host)

| Point | lib `runner::` | `golden_redaction` | `golden_runner` | whole gamelib-launch crate |
| ----- | -------------- | ------------------ | --------------- | -------------------------- |
| Start (`dd425006a`) | 90 passed (`runner::sanitize` 18) | 18 | 29 | 445 passed, 0 failed |
| After Task 1 (`3527f000f`) | 95 passed | 18 | 29 | 450 passed, 0 failed |
| After Task 2 (`5e3de8092`) | 98 passed | 19 | 29 | 454 passed, 0 failed |

At each point, clippy (`cargo +1.99.1 clippy ... --all-targets -- -D warnings`) exited 0 and `cargo fmt --check` exited 0. `pnpm -s planning-gates` reported 12/12 before and after Task 3.

## RED results

- **Task 1, call_runner** (`--lib runner::call_runner`): exactly the two new tests failed (`test result: FAILED. 27 passed; 2 failed`):
  - `a_held_tail_reaches_the_log_when_the_sink_is_dropped`
  - `a_gog_token_object_cut_across_two_reads_reaches_the_log_redacted`
- **Task 1, sanitize**: compile error, 6x `error[E0433]: cannot find type SanitizedStream in this scope` and 2x `error[E0425]: cannot find value MAX_HELD in this scope`.
- **Task 2, lib**: exactly the three new tests failed:
  - `a_pretty_printed_token_object_after_a_preamble_reaches_the_log_redacted`
  - `a_run_of_lines_that_do_not_parse_is_redacted_by_key`
  - `a_token_value_of_each_form_is_redacted_whole_by_key`
- **Task 2, golden_redaction**:
  - `golden_redaction_replays_every_vector` failed with `2 vectors differ from the TS golden:`, naming `sanitize-gog-truncated-json` (got `{"access_token":"a-synt`) and `sanitize-nile-truncated-json` (got `{"url":"a-synt`).
  - `every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds` failed with `sanitize-gog-truncated-json (answered): a by-key line handed back`.
  - The new pinned-set test **passed** at RED (see Deviations).

## Guard mutations (each seen red, then restored from a scratch copy; `git diff --stat` matched before/after)

- **A** (`feed` returns `apply(chunk)` and holds nothing): all five Task 1 tests failed, which includes the two the plan expected.
- **B** (empty `Drop` body): `a_held_tail_reaches_the_log_when_the_sink_is_dropped` failed.
- **C** (`MAX_HELD` ignored): `a_held_line_longer_than_the_bound_is_answered_at_once` failed.
- **D** (no whole-first check in `feed`): `a_line_cut_across_reads_is_held_until_its_lf_and_answered_whole` failed, and so did the existing `a_gog_token_reaches_the_log_sanitized_while_the_stream_and_the_window_get_it_raw`. That test's no-LF read is now held instead of written.
- **E** (`redact_by_key` returns the run unchanged): five tests failed:
  - both by-key tables
  - `a_pretty_printed_token_object_after_a_preamble_reaches_the_log_redacted`
  - the replay
  - the oracle

  The new pinned-set test did not fail (see Deviations).
- **F** (no colon check): `a_token_value_of_each_form_is_redacted_whole_by_key` failed. It failed first on the `note: {"field": "access_token", "list": ["user_id"]}` row (got `"<redacted>": [...]` in place of `"list"`), which comes before the `is not set` row in the table.
- **G** (a string runs past its line end): the value-forms table failed on its CRLF row (got `{"access_token":"<redacted>"`, wanted `...\r\nnext\r\n`).
- **H** (`a-synt` back in the gog literal): failed the pinned-set test, the replay and the oracle.
- **I** (nile literal dropped, array length 1): failed the pinned-set test, `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors`, the replay and the oracle.
- **Diff-gate guard** (one byte of `vectors.json` changed): `git diff --quiet dd425006a` exited 1, and 0 after the restore.

## Deviations from Plan

**1. [Plan expectation] The new pinned-set test does not go red at RED or under mutation E.**
- **Found during:** Task 2 RED.
- **Why:** `the_by_key_delta_is_recorded_and_changes_exactly_the_truncated_vectors` reads only `deltas.json`, `vectors.json` and the test-side literals, and computes the set from the inputs with `oracle_key_members`. It never calls the product, so a product with no by-key pass cannot fail it. The plan's "expect the new test to FAIL" (RED) and its listing under mutation E were wrong. Mutations H and I, which change the record side, do fail it.
- **Effect:** none. The product side is covered by the replay and the oracle, which both went red.

**2. [Plan wording] The test count in the Resolution.**
The plan's Task 3 text says "the six new lib tests". Tasks 1 and 2 add eight lib tests (five, then three), and lib `runner::` went 90 -> 98, which the plan's own gates expect. The Resolution says eight and notes the discrepancy.

**3. [Formatting] rustfmt rewrapped two spots in the new sanitize.rs tests before the Task 1 commit.** This is formatting only, and `cargo fmt --check` was clean afterwards.

There were no other deviations. No package was installed, and `Cargo.toml` and `Cargo.lock` are untouched.

## Known Stubs

None.

## Threat Flags

None. The change adds no endpoint, spawn, task or timer. `SanitizedLog::drop` makes one synchronous `LaunchLogSink::submit` (a channel hand-off), as T-8rk-10 records.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (contains `pub struct SanitizedStream`)
- FOUND: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (contains `impl Drop for SanitizedLog`)
- FOUND: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs (contains the delta key)
- FOUND: src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json (contains `quick 261205-8rk:`)
- FOUND: .planning/todos/completed/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md (contains `## Resolution (quick 261205-8rk`)
- FOUND commits: 3527f000f, 5e3de8092, ad87ec1fd
