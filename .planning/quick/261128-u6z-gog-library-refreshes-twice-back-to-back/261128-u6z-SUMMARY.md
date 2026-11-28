---
phase: quick-261128-u6z
plan: 01
subsystem: frontend-library-state
tags: [library, refresh, gog, epic, amazon, reconnect]
status: complete
requirements: [TODO-2026-11-25-gog-double-refresh-on-reconnect]
key-files:
  modified:
    - src/frontend/state/libraryState.ts
    - src/frontend/state/__tests__/libraryStoreFollowers.test.ts
    - src/frontend/state/__tests__/libraryState.test.ts
    - .planning/todos/completed/2026-11-25-gog-double-refresh-on-reconnect.md
decisions:
  - "refresh() gets afterBackendRefresh; refreshLibrary passes true so an empty snapshot is left to registerLibraryStoreFollowers"
commits: 5
plan_head_before: 8f07d1f98
plan_head_after: 7d1bf29db
actuals:
  tasks: 3
  commits: 5
---

# Quick 261128-u6z: GOG library refreshes twice on reconnect

One renderer-side gate removes the duplicate library fetch after a push refresh for GOG, Epic and Amazon.

## What changed

- `refresh()` in `libraryState.ts` takes `afterBackendRefresh` (default false). `refreshLibrary` passes `true`. With it set, the GOG, Epic and Amazon empty-cache fetches are skipped, since an empty snapshot right after the RPC means the store push has not landed yet. `registerLibraryStoreFollowers` fills the array when it does. A standalone `refresh()` is unchanged.
- Three real-transport jest rows (gog, legendary, nile) in `libraryStoreFollowers.test.ts` pin one `refreshLibrary` RPC and no `readConfig` per signed-in store, then a filled library when the push lands.
- `libraryState.test.ts`: three positional-argument expectations carry the trailing `true`.
- Todo closed in `.planning/todos/completed/` with a five-point Resolution. The related version-change-race todo stays pending.

## Commits

- efaedb85f test RED (GOG)
- 4c72f5904 fix (GOG gate, plus type fixes in the new test row)
- 6cb34e865 test RED (Epic and Amazon)
- e47c6d5dc fix (Epic and Amazon gate)
- 7d1bf29db docs (todo close)

## Verification

- RED confirmed: GOG on a second `refreshLibrary('gog')`; Epic on two `readConfig`; Amazon on a second `refreshLibrary('nile')`.
- `npx jest src/frontend/state src/frontend/helpers src/frontend/screens/WebView src/frontend/screens/Login`: 99 suites, 1688 tests passed.
- `-t 'quick 261128-u6z'`: 3 passed. GlobalStateRefreshCacheGuard.test.ts and the libraryState.test.ts empty-cache case pass unmodified.
- `pnpm codecheck` clean; eslint 0 errors; prettier green; `pnpm planning-gates` 12/12.

## Deviations from Plan

**1. [Rule 1 - Bug] Type errors in the RED test row.** The first RED commit (efaedb85f) had two TS errors (a computed key duplicate-property error and a possibly-undefined index). Fixed in the GOG fix commit 4c72f5904. The RED commit had still failed for the intended reason at runtime.

Otherwise the plan ran as written. The live reconnect was not re-run.

## Self-Check: PASSED
