---
phase: quick-261129-adu
plan: 01
subsystem: launch
tags: [runWineCommand, wrappers, regression-test, todo-close]
status: complete
requirements: ["quick:261129-adu"]
key-files:
  modified:
    - src/backend/__tests__/runnerAdapter.test.ts
  moved:
    - .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
commits: 2
plan_head_before: 3fa0b78d3
plan_head_after: 16cd5902b
actuals:
  tasks: 2
  commits: 2
---

# Quick 261129-adu: runWineCommand wrappers-mutation todo

A regression test pins that a reused prepared options object reaches every `runWineCommand` wire request with its whole
wrappers list, and the todo is closed with a Resolution. No production code changed: the defect left with the deleted
TS runner (88.2-24) and the adapter copy (88.2-17) already holds.

## Commits

- `f317c0887` test(quick-261129-adu): a reused wrappers list reaches every runWineCommand request whole
- `16cd5902b` docs(todo): close the runWineCommand wrappers-mutation todo

## Results (measured on HEAD)

- Adapter suite: 36/36 (35 at start, because sibling ads added tests; +1).
- New test alone (`-t 'reuses one prepared options object'`): 1 passed.
- Guard mutation (a), `wineOptions.wrappers = options.wrappers` (no spread): red, `Expected: not ["gamemoderun", "mangohud"]` (identity assertion).
- Guard mutation (b), splice the first wrapper out of the caller's list before the request is built: red, request 0 already `['mangohud']` against expected `['gamemoderun', 'mangohud']`.
  Both reverted with `git show HEAD:... >`; `git diff --quiet HEAD -- src/backend/runnerAdapter.ts` holds.
- Grep gate for an in-place wrapper removal under `src/` (non-comment lines): 0. Spread copy still present: 1.
- `cargo test -p gamelib-launch --test golden_wine_launch`: 14/14, nothing under `src-tauri` edited.
- ESLint (no cache) and `prettier --check` clean on the test file. Planning gates 12/12.

## Deviations from Plan

None. The plan's baseline counts were re-measured: 35 adapter tests rather than 33.

## Known pre-existing failures (not caused by this change; the commit is test-only)

Neighbouring consumer suites run as a check: `runnerMiscFlows`, `runnerSliceRegistration`, `ipcSchemas/wineTools` pass.
`services/__tests__/gameCommandFacts.test.ts` and `storeManagers/steam/__tests__/bottle.test.ts` fail on Windows
(17 tests) on path-separator mismatches (expected `.../GameLibSteam/drive_c/...` with forward slashes against Windows
backslash output). They import no code this change touched.

## Owed

Nothing to CI or a live check beyond the ubuntu CI run of the adapter suite.

## Self-Check: PASSED

Test file, moved todo and both commits (`f317c0887`, `16cd5902b`) exist.
