---
phase: quick-261204-l6v
plan: 01
status: complete
subsystem: launch
tags: [redaction, log-sanitizer, golden, gog, nile, security]
requires: []
provides:
  - "LogSanitizer::apply redacts gog/nile token keys at any depth through objects and arrays and adds no key"
  - "golden/redaction delta auth-sanitizers-redact-at-any-depth-and-add-no-key"
  - "serde_json oracle over all 34 sanitize vectors"
affects:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (chunk_callback inherits the rule; unchanged)
tech-stack:
  added: []
  patterns: ["golden delta with test-side literals (21p/21u/7jf sibling shape)", "independent serde_json oracle over a hand-written literal table"]
key-files:
  created:
    - .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
    - .planning/todos/completed/2026-11-27-auth-log-sanitizers-leave-nested-tokens-and-add-absent-keys.md
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
key-decisions:
  - "gog/nile auth sanitizers redact each token key wherever it appears as an object key, at any depth, through objects and arrays; the value of any type is replaced whole; no key is added; exact keys only"
  - "Re-printing parsed objects/arrays as JSON.stringify + LF is kept; unparseable chunks and top-level primitives still come back as they came (residual filed as a todo)"
metrics:
  duration: "~15 min"
  completed: 2026-12-04
estimate:
  tokens: 60000
  tasks: 3
actuals:
  tokens: 11900
  tasks: 3
  commits: 3
plan_head_before: 14cf913361146f2a58e2bba6368f4aec00228bfd
plan_head_after: 77b902d6c37ba41bb83fe776984f6100de1aadb4
---

# Phase quick-261204-l6v Plan 01: Auth log sanitizers redact at any depth and add no key Summary

The gog and nile `LogSanitizer::apply` now walks the parsed value and replaces every token-keyed member's value, of any type and at any depth through objects and arrays, with `<redacted>`. It adds no key a line did not hold. The change is recorded as golden delta `auth-sanitizers-redact-at-any-depth-and-add-no-key`: 18 of the 34 sanitize vectors are compared against test-side literals, and an independent serde_json oracle checks every answer.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1 | `d7749bc1f` | fix(quick-261204-l6v): the gog and nile auth sanitizers redact at any depth and add no key |
| 2 | `324b0531d` | test(quick-261204-l6v): an independent oracle over the sanitize vectors, and the type and depth bounds of the walk |
| 3 | `77b902d6c` | docs(quick-261204-l6v): close the auth sanitizer depth todo and file the unparsed-chunk residual |

The plan base was `df3545311`. HEAD was at `14cf91336` when this started, because sibling l6u's `20ac345d7` and `14cf91336` had landed. Those two commits touch only gamelib-steampoll-cli tests and l6u's todo/deferred items. Every `git diff df3545311` gate still exited 0 over the paths it names.

## Measured results (Windows host)

- **Precondition, at `14cf91336`:** lib `runner::` 84 passed, `golden_redaction` 15, `golden_runner` 29, 0 failed in each. The start was green.
- **RED, before the implementation:**
  - 10 sanitize unit tests FAILED and 4 passed (the unchanged parse/primitive/bound/wire tests).
  - `golden_redaction_replays_every_vector` FAILED with "18 vectors differ from the TS golden", naming exactly the 18.
  - `the_redaction_deltas_file_records_the_decisions` and `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` FAILED because the key was absent.
- **After Task 1 (`d7749bc1f`):**
  - V1: 4 new-rule tests ok. V2: 0 old-rule tests in the list.
  - lib `runner::` 86 passed. `golden_redaction` 16, `golden_runner` 29.
  - The whole gamelib-launch crate: 26 binaries, 431 passed, 0 failed.
  - clippy 1.99.1 `-D warnings`: exit 0. `cargo fmt --check`: exit 0.
  - The deltas python gate printed 4.
  - `git diff --quiet df3545311` over vectors/MANIFEST/golden/runner/call_runner.rs/Cargo.lock/Cargo.toml: exit 0.
  - Path gate: 0. Prettier probe: 0.
- **After Task 2 (`324b0531d`):**
  - Both new units ok. The oracle ok.
  - lib `runner::` 88. `golden_redaction` 17, `golden_runner` 29.
  - Whole crate: 26 binaries, 434 passed, 0 failed.
  - clippy and fmt: exit 0. Path gate: 0. Prettier probe: 0.
- **Task 3:** all verify checks passed:
  - V1: exit 0. V2: 1. V3: 3. V4: ok.
  - V5: 1. V6: 0.
  - `pnpm -s planning-gates`: 12/12.
- **Deepest level:** 511 arrays around the token object parses and redacts as the plan specified. No count reduction was needed.

## Guard mutations (each applied once, run, then restored from a scratch backup)

- **A** (the walk replaces only `Json::Str` values): FAILED `a_token_value_of_any_type_is_replaced_whole` and `a_token_key_is_redacted_at_any_depth_through_objects_and_arrays`.
- **B** (`MAX_DEPTH` = 256): FAILED `a_token_at_the_deepest_parsed_level_is_redacted`.
- **C** (absent keys pushed at the top level after the walk, which is the old rule): FAILED the oracle (it panicked first on (b), the redaction count), `golden_redaction_replays_every_vector`, and 10 sanitize unit tests.
- **D** (`nested-synth` back in the `sanitize-gog-nested-objects` literal): FAILED the oracle (first on (b)), `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` and `golden_redaction_replays_every_vector`.
- After each restore, sanitize 16/16 and `golden_redaction` 17/17 passed again, and `git diff --stat` matched the pre-mutation state.

## Deviations from Plan

1. **[Rule 2 - Correctness of a gate] The oracle checks the product's answer as well as `wanted_output`.** The plan's oracle read only `wanted_output(vector)`. That expectation does not change under guard mutation C, so the oracle could not have gone red on the product the way the plan claims. Each sanitize vector now checks two candidates: the replay's expectation and `answer(vector)` from the product. Mutation C was then seen red in the oracle as the plan intended. The test is no weaker; it covers more.
2. **Co-Authored-By trailer.** The plan said `Claude Opus 5.5`. The session's attribution instruction says `Claude Sonnet 5.5 <noreply@anthropic.com>`, which is the model that ran this, so the commits use that.
3. **The oracle stops at its first failed assertion.** The plan said mutations C and D would fail "on (b) and (c)" and "on (b) and (d)". The oracle stops at the first failing assertion, which was (b) in both cases, so (c) and (d) were not reached separately under those mutations.
4. **Tooling note, no effect on the outcome.** Git Bash heredocs collapsed `\\` in two test strings while the tests were being written. Those lines were rebuilt byte-exactly from HEAD's text with a Python splice before any commit. The committed text is what the plan specified.
5. **Rename detection.** The todo was moved with `git mv`. The appended Resolution is larger than the original body, so git's similarity heuristic shows the commit as a delete plus a create, even at `-M30%`. Content and history are intact. `git log --follow` may not cross the move without a low `-M` threshold.

## Known Stubs

None.

## Threat Flags

None. No new surface: pure string code, no spawn, task, timer, network or TS change. `src/` is not in any commit.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
- FOUND: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
- FOUND: src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
- FOUND: .planning/todos/completed/2026-11-27-auth-log-sanitizers-leave-nested-tokens-and-add-absent-keys.md
- FOUND: .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
- FOUND commits: d7749bc1f, 324b0531d, 77b902d6c
