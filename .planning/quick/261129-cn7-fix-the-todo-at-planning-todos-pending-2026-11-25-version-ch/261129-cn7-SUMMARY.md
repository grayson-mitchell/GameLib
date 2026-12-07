---
phase: quick-261129-cn7
plan: 01
subsystem: gog-library-cache
tags: [gog, cache, refresh, race, clear-generation]
status: complete
commits: 5
plan_head_before: ff807c30f
plan_head_after: 5a3221450
key-files:
  modified:
    - src/backend/cache.ts
    - src/backend/__tests__/cache.test.ts
    - src/backend/storeManagers/gog/library.ts
    - src/backend/storeManagers/gog/__tests__/library.test.ts
    - .planning/todos/completed/2026-11-25-version-change-clear-races-startup-gog-refresh.md
  deleted:
    - .planning/todos/pending/2026-11-25-version-change-clear-races-startup-gog-refresh.md
---

# Phase quick-261129-cn7 Plan 01: version-change clear races the startup GOG refresh Summary

A GOG cache clear landing in an in-flight refresh now makes that pass drop its batch and run again (max 3 passes), so gog_api_info and gog_library never end with one full and the other empty; `CacheStore.clearGeneration` is the signal and a mid-batch `clear()` now reaches the stored data.

## Commits

- `bddda2548` test: CacheStore mid-batch clear cases, `clearGeneration`, and the race case on real CacheStores
- `1518f03c0` fix: `clearGeneration`, in-memory `clear()` empties stored data, `refresh()` as a bounded loop over a pass
- `3f55b570e` test: early stop, sign-out, 3-pass cap, joined refresh
- `93c62d3d3` fix: early stop per game, one in-flight refresh shared by overlapping callers
- `5a3221450` docs: todo moved to completed/ with Resolution

## Decisions

- **cn6 branch for Task 2:** "cn6 added no such guard". cn6 touched no backend file, so the shared in-flight slot (`refreshInFlight`) was added here.
- **Premise re-check (as the batch note asked):** the plan's claim that the renderer's empty-cache check asks for a second refresh after Task 1 no longer holds, since cn6 removed that re-request. I did not reintroduce it. The shared pass is still warranted because overlapping `refresh()` calls remain real without it: `init()`'s startup refresh against the sidecar `refreshLibrary` handler (and the `getInstallInfo` fallback) both run `use_in_memory()` on the same `apiInfoCache`. Task 2's joined case is therefore driven by "a second caller arriving mid-pass", not by the renderer guard. Scope otherwise unchanged.
- Restart log line is emitted only when another pass will actually run; three cleared passes log two restart lines then the cap error.

## RED evidence

- Race case: `storedApiInfo.get('gog_1')` was `undefined` (the todo's emptied file) at the unfixed tree.
- cache.test: mid-batch clear left stored `foo` present; `clearGeneration` was `undefined`.
- Early stop: gamesdb requests `["1","2","3","1","2","3"]` vs expected `["1","1","2","3"]`.
- Joined refresh: 3 `Getting GOG library` lines vs expected 2.
- Pins (passed at once, RED not shown): "commit() after a mid-batch clear writes only what was set after the clear" (commit already replaced the store with the batch), the sign-out case, the 3-pass cap case (both pass through the Task 1 sentinel path).

## Verification

- `cache.test.ts` + `library.test.ts` (NON-VACUITY left out, pre-existing Windows failure): 48 passed, 1 skipped.
- prettier clean (`--file-info` ignored: false for the four paths), eslint 0 errors, `pnpm codecheck` clean, `graphify update .` run.
- Backend jest project before vs after: 52 failed suites / 235 failed tests both runs, 14501 -> 14509 passed, zero new failures.
- cn6's tests are frontend and this item touches no frontend file; not rerun.
- Owed: the ubuntu `test.yml` run (incl. NON-VACUITY), and the live online-launch-after-version-change check (steps in the todo Resolution). Neither observed here.

## Deviations from Plan

None beyond the cn6-branch decision above. No Legendary/Nile code was read for the same pattern, so no follow-up todo was filed.

## Observations

- `GOGLibraryManager`'s in-memory `this.library` map keeps entries an interrupted pass set before a sign-out; the persisted caches stay empty. Not changed here.

## Known Stubs

None.

## Self-Check: PASSED
