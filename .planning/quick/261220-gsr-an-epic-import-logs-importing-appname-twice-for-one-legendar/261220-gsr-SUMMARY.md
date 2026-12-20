---
phase: quick-261220-gsr
plan: 01
status: complete
completed: 2026-12-20
key-files:
  modified:
    - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
    - src/backend/storeManagers/legendary/router/__tests__/legendaryRouter.test.ts
commits: 2
plan_head_before: 1c769c6d1d
plan_head_after: 3a2b93819c
---

# Quick 261220-gsr: An Epic import logs its start and failure once

`LegendaryRouterGame.importGame` no longer writes its own `Importing <appName>.` or `Failed to import` line.
The Rust `legendary_import` op is the only writer of both, and its failure line scrubs the folder path.
Desktop shortcut behaviour is unchanged. No Rust file changed.

## Commits

- `7fe62b901a` test: the router logs neither line (red)
- `3a2b93819c` fix: delete the router's `logInfo` and `logError`, drop the unused `logInfo` import, note it in the JSDoc

## Verification

- Red proven for both new assertions (the `logError` one was checked after removing only the `logInfo` call,
  because the first failure stops the test before it).
- `legendaryRouter.test.ts`: 33 passed.
- eslint and prettier clean on both files; `tsc --noEmit` reports nothing for them.
- Grep gates: both TS gates read 0, the Rust writer gate reads 1.
- Not live-tested: no real `legendary import` was run.

## Deviations from Plan

None.

## Left for the coordinator

- Todo `2026-12-11-legendary-import-logs-importing-twice.md` is not moved.
- Merging main into phase-98 will conflict on the `importGame` hunks in both files: take phase-98's side.
- `gogRouterGame.ts` doubles GOG's `Failed to import` line the same way (out of scope here).

## Self-Check: PASSED

Both modified files exist, and `7fe62b901a` and `3a2b93819c` are ancestors of HEAD.
