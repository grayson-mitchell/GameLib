---
phase: quick-261128-dta
plan: 01
subsystem: launch-funnel
tags: [rust, gamelib-launch, funnel, golden, gog]
status: complete
commits: 2
plan_head_before: 66560c947
plan_head_after: 4d667aa9a
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
  moved:
    - .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md
decisions:
  - "Every hook word (sidecar, bad-reply, failed, unavailable) gets the warning; the TS always made the post"
metrics:
  completed: 2026-11-28
---

# Phase quick-261128-dta Plan 01: GOG playtime post failure runs the tail Summary

A GOG playtime post that fails now writes one fixed Backend warning (`Posting playtime session to server failed for <title> (<app>): <word>`) and the launch goes on to the recent-game write, the save upload and `done`; the Play answers `done`, not a rejection.

## Commits

- `377de65d6` fix: funnel change, delta `gog-playtime-failure-runs-the-tail`, replay reshape, two tests (3 paths)
- `4d667aa9a` docs: todo moved pending to completed by `git mv`, with Resolution

## Test counts

| Suite | PRE (HEAD 66560c947) | After |
|-------|----------------------|-------|
| `--test funnel` | 10 | 12 |
| `--lib funnel::` | 22 | 22 |
| `--test single_flight` | 13 | 13 |

RED (tests, reshape and delta only, run.rs unchanged): `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs`, `a_rejected_gog_playtime_post_still_uploads_the_saves` and `golden_funnel_compared_at_its_floor` failed; the other 9 passed.

Guard mutations (all run, run.rs restored after each): restoring the `map_err(..)?` on the post made the same three tests fail; renaming the warning text made the same three fail.

Other checks: clippy `+1.99.1 -D warnings` exit 0, `cargo fmt --check` exit 0, code lines matching `gog-playtime:` 0, warning on 1 code line, `deltas.json` valid with 11 keys (dt7 added one unplanned key, dt9 left 10), `rejection-text-is-a-fixed-word` kept, `deltas.json` the only fixture changed since `a832fa684`, `pnpm planning-gates` 12/12. No `npx prettier --check` written: the touched paths have no parser or are ignored.

## Deviations from Plan

None. The delta count differs from the plan's (11, not 10) because dt7 added a key, as the dispatch note said.

## Notes for review

- The commits were made on `main` (the batch brief says main checkout, no worktree); the plan commit ledger (0c) was not created, so `commits:` is counted from `66560c947` (HEAD at start) to `4d667aa9a`.
- `graphify update .` ran (AST-only); `graphify-out` is gitignored, nothing staged.
- No pre-existing failures observed in the plan's named tests.

## Known Stubs

None.

## Self-Check: PASSED

Commits `377de65d6` and `4d667aa9a` exist; the completed todo exists and the pending one does not.
