---
phase: quick-261128-dt9
verified: 2026-11-28T00:00:00Z
status: passed
score: 6/6 must-haves verified
behavior_unverified: 0
---

# Quick 261128-dt9 Verification Report

**Goal:** A rejected after-launch script no longer skips the whole launch tail; todo moved to completed/.
**Re-verification:** No.

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Warning written with fixed text, then End of log, then engine release | VERIFIED | `run.rs` finally block: warning when `after.is_err()`, then unconditional `log.close()`, then `release_engine`. Test asserts `got.events[s+1..s+3]` exactly (text, `End of log` with `rotate: false`, `engine_launch_end` with `legendary:alpha`). |
| 2 | Rest of the tail runs event for event as `funnel--engine-skip-wine-check-runs` | VERIFIED | Test asserts `got.events[s+4..]` equals the sibling's events after its End of log; also asserts `wakeLock.stop` and a final `done`. Scenario guard pins 16 shared facts. |
| 3 | Play answers `{status: done}`; after-failed Err text gone | VERIFIED | Test asserts `got.plays == [{status: done}]`. The code-line grep for `script:after-failed` returns 0. No match under `src-tauri/crates`. The one hit under `src` is an unrelated keyring test string. |
| 4 | 59 golden cases replay; delta documented and used; no recorded fixture byte changes | VERIFIED | `golden_funnel_compared_at_its_floor` passes. Only `deltas.json` changed under the fixtures since `a832fa684` (+4/-1 lines). |
| 5 | Other cases unchanged; `rejection-text-is-a-fixed-word` and `single_flight` intact | VERIFIED | `--test funnel` 10 passed. `--test single_flight` 13 passed. `--lib funnel::` 22 passed. |
| 6 | Todo moved to completed/ with a `## Resolution (quick 261128-dt9, 2026-11-28)` section | VERIFIED | Commit 66560c947 deletes the pending file and adds the completed one with the Resolution. The pending copy is absent. The file shows as delete plus add, not a rename, because the content changed. |

## Checks Run

| Check | Result |
|-------|--------|
| `cargo test -p gamelib-launch --test funnel` | 10 passed, 0 failed |
| `--lib funnel::` | 22 passed |
| `--test single_flight` | 13 passed |
| clippy `+1.99.1 -D warnings` (`--all-targets`) | clean |
| `cargo fmt --check` | exit 0 |
| code-line grep `script:after-failed` | 0 |
| code-line grep `finishing the launch without it` | 1 |
| code-line grep `if after.is_ok()` | 0 |

## Guard-Mutation Adequacy

The executor skipped the separate guard mutations, saying the RED run covered both guards. That is adequate here.
- RED was genuine: the delta, reshape and test were added before the `run.rs` change, and the new test and the floor test failed while the other 8 passed.
- The test asserts the replayed output by index against the real funnel, so each guard is caught:
  - restoring the early return removes `s+1..` and the tail, and the play becomes a rejection;
  - deleting the warning breaks the `got.events[s+1]` equality;
  - re-guarding `log.close()` breaks `s+2`.
- The `got` side comes from the real replay, not the reshaped expectation, so the test is not self-fulfilling.

## Anti-Patterns

None found in the diff: no TBD, FIXME or XXX markers, and no stubs.

## Human Verification

None.

## Gaps

None.
