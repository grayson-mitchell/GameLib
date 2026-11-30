---
phase: quick-261129-ads
plan: 01
subsystem: launch
tags: [runner-adapter, log-writers]
status: complete
commits: 2
plan_head_before: 854a8159ca0cb46eecbb8734e9b4e0556df97409
plan_head_after: 3477e3502
key-files:
  modified:
    - src/backend/runnerAdapter.ts
    - src/backend/__tests__/runnerAdapter.test.ts
    - .planning/todos/completed/2026-11-27-call-runner-appends-its-writer-to-the-callers-log-writers.md
actuals:
  tasks: 2
  commits: 2
---

# Quick 261129-ads: callRunner no longer mutates the caller's logWriters

`callRunner` builds a local copy of the caller's writers plus the runner's own and hands off from it, so a reused options object writes each chunk once per writer. The todo is closed.

## Commits

- `38103e829` fix(quick-261129-ads): the adapter change, the renamed hand-off test and two new reused-options tests
- `3477e3502` docs(quick-261129-ads): todo moved to `completed/` with its Resolution

## Verification (Windows host)

- Baseline at start: `runnerAdapter.test.ts` 33 passed.
- RED: 3 failed (the hand-off test now asserting the caller array is untouched, the reused-options test, the no-writers reused-options test), 32 passed, 35 total.
- GREEN: 35 passed, 0 failed.
- eslint (no-cache), `pnpm codecheck`, scoped `prettier --check`: exit 0. `pnpm planning-gates`: 12/12.
- Gates: no code line assigns/pushes onto the caller's array; no file outside the adapter reads `.logWriters`.
- Consumers: `launchPortComplete.test.ts` and `engineWineShimSchedule.test.ts` pass. `runnerLaunchClass.test.ts` has 1 failure, a pre-existing Windows backslash path-key mismatch (`gog\games.ts` vs `gog/games.ts`) in a manager-source scan, unrelated to this change.

## Deviations from Plan

None - plan executed exactly as written.

## Owed to CI

Ubuntu jest run of the same suites (the `runnerLaunchClass` path-separator failure should pass there).

## Self-Check: PASSED
