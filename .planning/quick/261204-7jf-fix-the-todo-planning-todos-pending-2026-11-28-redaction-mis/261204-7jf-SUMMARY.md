---
phase: quick-261204-7jf
plan: 01
subsystem: gamelib-launch runner redaction
tags: [redaction, powershell, security, golden, rust]
status: complete
requires: []
provides:
  - "PowerShell-wrapped credential values that hold a line terminator are redacted up to their closing text"
affects:
  - src-tauri/crates/gamelib-launch/src/runner/redact.rs (get_runner_call_without_credentials, PowerShell branch)
tech-stack:
  added: []
  patterns: ["golden delta recorded as a new deltas.json key; the earlier reason stays byte-identical"]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/redact.rs
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
    - .planning/todos/completed/2026-11-28-redaction-misses-flag-equals-value-env-values-and-multiline-powershell-values.md (moved from pending/)
decisions:
  - "A PowerShell-wrapped value may span a line terminator (LF, CR, CRLF, U+2028, U+2029) and is redacted up to its word's closing text; an opening with no closing text still matches nothing"
  - "The 21u delta reason stays byte-identical as the record of its decision; the new key powershell-value-spans-a-line-terminator says it amends those clauses"
metrics:
  duration: "~35 min"
  completed: 2026-12-04
actuals:
  tokens: 7572
  tasks: 3
  commits: 3
plan_head_before: 2c8726695fc38310bb6ac26450df6e5d095e0ee9
plan_head_after: 37a22d504b16f83166f8d184ec454e10c8e0cc73
---

# Quick 261204-7jf: A PowerShell value holding a line terminator is redacted up to its closing text

`wrapped_value_end` no longer stops at LF, CR, U+2028 or U+2029. A credential value holding one of these is now
redacted, where before it reached the per-game log header and `fullCommand` in the clear. The rule is bounded: an
opening with no closing text matches nothing, and an unclosed value runs only as far as the next closing text. The
decision is recorded as the golden delta `powershell-value-spans-a-line-terminator`.

## Commits

| Task | Commit | Message | Files |
|------|--------|---------|-------|
| 1 | `86538b22b` | fix(quick-261204-7jf): redact a PowerShell value that spans a line terminator | redact.rs, golden_redaction.rs, deltas.json |
| 2 | `00dd6441e` | test(quick-261204-7jf): bound the multi-line PowerShell redaction and hold it to the argv branch | redact.rs |
| 3 | `37a22d504` | docs(quick-261204-7jf): close the multi-line PowerShell redaction todo | todo pending/ to completed/ |

## Measured results (Windows host)

Start counts at base `2c8726695` (gamelib-launch has not changed since `f0fcd3993`): lib `runner::` 83 passed,
`golden_redaction` 14, `golden_runner` 28, all 0 failed. These match the plan's figures.

**TDD RED (Task 1, before implementing):**
- `cargo test ... --lib runner::redact`: 24 passed, 2 failed:
  - `a_powershell_value_may_span_a_line_terminator_and_is_redacted_up_to_its_closing_text ... FAILED`
  - `every_occurrence_of_a_repeated_flag_is_redacted_in_the_argument_list_with_one_value_spanning_a_line_terminator ... FAILED`
- `--test golden_redaction`: 13 passed, 2 failed:
  - `the_line_terminator_delta_is_recorded_and_no_recorded_vector_holds_one ... FAILED`
  - `the_redaction_deltas_file_records_the_decisions ... FAILED` (the new key was absent)

**After Task 1 (`86538b22b`):**
- Both new-rule tests: ok (count 2).
- Old-rule tests left in the compiled list: 0.
- Lib `runner::`: 83 passed, 0 failed.
- `golden_redaction`: 15 passed. `golden_runner`: 28 passed.
- Whole gamelib-launch crate: every test binary 0 failed, 425 passed in total.
- clippy 1.99.1 `-D warnings` and `cargo fmt --check`: both exit 0.
- `deltas.json` python gate: prints 3. The layout round-trips, both existing reasons are byte-identical to
  `f0fcd3993`, and every required phrase is present.
- golden/runner strings outside chunk `text` that hold a line terminator: 0.
- Prettier probe: 0 paths seen.
- The commit holds exactly the three paths.

**After Task 2 (`00dd6441e`):**
- Bound test and widened parity loop: ok (count 2).
- Old next-opening test in the compiled list: 0.
- Lib `runner::`: 83 passed.
- `golden_redaction`: 15. `golden_runner`: 28.
- clippy and fmt: both exit 0.
- Prettier `--file-info` on redact.rs reports `inferredParser: null` (count 1).
- The commit holds only redact.rs.

**Guard mutations (Task 2), each applied by hand, observed red, then undone by hand.** The restored file was confirmed
byte-identical (`cmp`) to the pre-mutation copy.
- A: `.or(Some(rest.len()))` in `wrapped_value_end`. `an_unclosed_powershell_value_is_redacted_only_up_to_the_next_closing_text`
  FAILED (25 passed, 1 failed).
- B: the line-terminator stop put back (`take_while` over LF/CR/U+2028/U+2029). Four tests FAILED:
  - the parity loop `every_occurrence_a_flag_in_a_value_slot_redacts_its_own_value_too_in_the_argument_list_as_in_the_argv`,
    on its first new case `["--code", "a\nb", "--keep", "next-plain"]`;
  - the new-rule test;
  - the renamed three-repeats test;
  - the unclosed-bound test.

**After Task 3 (`37a22d504`):**
- The todo is in `completed/` and absent from `pending/`.
- Resolution heading count: 1. Delta, function and sha mentions: 4.
- The commit subject matches `docs(quick-261204-7jf)`, and the commit holds only the two sides of the rename.
- `pnpm -s planning-gates`: 12/12 passed.
- `graphify update .` was run. `graphify-out/` is gitignored, so nothing from it was staged.

## Deviations from Plan

1. **[Baseline re-measured] The Task 1 `git diff --quiet f0fcd3993 -- ... src/backend` gate exits 1.** This is not
   caused by this item. Sibling 261204-7jd committed `src/backend` changes after the plan's base:
   - `c42cb6457`: `storeManagers/steam/depotPaths.ts` and its test;
   - `ef3c365f8`: `enginewine/twin.ts` and its test.

   Re-measured against this item's actual base `2c8726695` (HEAD at dispatch), the same gate exits 0. The
   gamelib-launch paths in the gate (vectors.json, MANIFEST.json, call_runner.rs, Cargo.toml) and `Cargo.lock` are
   unchanged against both bases. This item touched nothing under `src/backend`.
2. **The rename shows as create and delete in `git show --stat`.** `git mv` was used. Appending the Resolution
   section (+39 lines to a 26-line file) put similarity below git's default 50% rename threshold. History is still
   reachable: `git log --follow -M30%` on the completed path reaches `f8d0e81d5`, the commit that created the todo.
   Nothing to fix; noted so the reader is not surprised.
3. **`REDACT_VECTORS` constant (54).** The golden scan's lower bound ("at least 54 redact vectors were scanned") is a
   named `const` next to `REDACTION_FLOOR`, so the number is not inline. This is a cosmetic choice within the plan's
   behaviour.

No production code changed in Task 2, and no Rule 1-4 fixes were needed.

## TS twin (D-20)

None exists. `src/backend/commandRunner.ts` was deleted in 88.2-24 (`686537757`). Nothing under `src/backend` was
touched by this item.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/runner/redact.rs (holds `a_powershell_value_may_span_a_line_terminator_and_is_redacted_up_to_its_closing_text`)
- FOUND: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs (holds `powershell-value-spans-a-line-terminator`)
- FOUND: deltas.json key `powershell-value-spans-a-line-terminator`, its reason opening `quick 261204-7jf:`
- FOUND: .planning/todos/completed/2026-11-28-redaction-misses-flag-equals-value-env-values-and-multiline-powershell-values.md
- FOUND commits: 86538b22b, 00dd6441e, 37a22d504
