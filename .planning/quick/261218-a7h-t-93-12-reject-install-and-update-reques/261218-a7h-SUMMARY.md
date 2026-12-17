---
phase: quick-261218-a7h
plan: 01
subsystem: download-manager
tags: [security, T-93-12, rust, validation]
status: complete
requires: []
provides:
  - "Runner match check on install/update arguments and on queue element params"
affects:
  - src-tauri/src/downloads_native.rs
  - src-tauri/src/downloads_dispatch.rs
tech-stack:
  added: []
  patterns:
    - "Shape check first, then cross-field check, with a boolean-only verdict"
key-files:
  created: []
  modified:
    - src-tauri/src/downloads_native.rs
    - src-tauri/src/downloads_dispatch.rs
    - src/common/__fixtures__/installArgsCases.json
decisions:
  - "params.runner must equal params.gameInfo.runner at both doors into the download queue (native install/updateGame and downloads_enqueue)"
actuals:
  tokens: 1909
  tasks: 2
  commits: 3
plan_head_before: 2ab26ea2a9ac3339724d76b04a6ccc05a7fccbb1
plan_head_after: e6fca1750cf80bf3835b629ebde98b5db3b1a1ad
completed: 2026-12-18
---

# Quick 261218-a7h: T-93-12 Runner Match Summary

The download manager's Rust validators now refuse an `install`, `updateGame` or `downloads_enqueue` request whose
`params.runner` differs from `params.gameInfo.runner`, before anything reaches the queue.

## Commits

| Task | Commit | Description |
|------|--------|-------------|
| 1 (RED) | `88abaaedb4` | Handler and enqueue-arm tests for a mismatch; two fixture verdicts flipped, one fixture case made consistent |
| 1 (GREEN) | `6e2fdcfc82` | `runner_matches`, applied in `valid_install_args`, `valid_update_args`, `install_params`, `update_params` |
| 2 | `e6fca1750c` | 25-pair matrix test over all four checks; module doc corrected |

## Verification

- RED, before the fix: `163 passed; 3 failed`. The three failures were the targets:
  `enqueue_refuses_what_is_not_a_queue_element`, `an_invalid_install_or_update_queues_nothing`, and
  `every_shared_case_gets_the_verdict_the_zod_tuple_gives` (both mismatch cases "got true").
- After Task 1: `166 passed; 0 failed`.
- After Task 2: `cargo test --bin gamelib-shell downloads_` gives `167 passed; 0 failed; 0 ignored; 0 measured; 1563 filtered out`.
- `the_redist_element_may_carry_an_empty_game_info` passes unedited; `acceptable_element` is unchanged.
- rustfmt clean on both `.rs` files; prettier clean on the fixture.
- Clippy: no more than the one pre-existing diagnostic in the two edited files.
- Fixture: 100 cases, 0 valid mismatches, 2 invalid mismatches.
- The known flaky `post_run` test did not fail in any run.

## Deviations from Plan

None - plan executed as written. Task 1 landed as two commits (RED test, then GREEN fix) per the TDD cycle.

## Known Stubs

None.

## TDD notes

RED was confirmed from the cargo output (assertion failures in the three target tests). Task 2's matrix test was written
after the fix, so it was green on first run; it is a coverage test for the Task 1 change.

## Self-Check: PASSED

- FOUND: 88abaaedb4, 6e2fdcfc82, e6fca1750c (all on HEAD's history)
- FOUND: all three modified files
