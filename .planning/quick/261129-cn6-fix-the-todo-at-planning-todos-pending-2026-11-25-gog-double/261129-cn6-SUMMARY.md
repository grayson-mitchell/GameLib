---
phase: quick-261129-cn6
plan: 01
subsystem: frontend-library-state
tags: [gog, amazon, library-refresh, store-followers, double-refresh]
status: complete
commits: 2
plan_head_before: 31239c2cc
plan_head_after: b940911cbf9abf79a689fcc6381d92a750eb088f
key-files:
  modified:
    - src/frontend/state/libraryState.ts
    - src/frontend/state/__tests__/libraryStoreFollowers.test.ts
    - src/frontend/state/__tests__/libraryState.test.ts
    - src/frontend/state/__tests__/GlobalStateRefreshCacheGuard.test.ts
    - .planning/todos/completed/2026-11-25-gog-double-refresh-on-reconnect.md
  deleted:
    - .planning/todos/pending/2026-11-25-gog-double-refresh-on-reconnect.md
---

# Phase quick-261129-cn6 Plan 01: GOG double refresh on reconnect Summary

`libraryState.refresh()` no longer re-requests GOG or Amazon from the backend when its cache read is empty, so a push-origin refresh after the version-change clear sends one sidecar `refreshLibrary` request and the library fills through `registerLibraryStoreFollowers`.

## Commits

- `77ea86c3a` fix(quick-261129-cn6): the fix plus the four test/source paths
- `b940911cb` docs(todo): todo moved to completed/ with Resolution

## Backend refresh coalescing (for cn7)

I added NO refresh sharing, skipping or coalescing anywhere, and touched no backend file (`gog/library.ts`, `shellFilesFlowRegistration.ts` are untouched). The change is renderer-only: it removed the renderer's second backend request. If cn7 wants the post-clear refresh to refetch GOG when api_info is empty, it must do that in the backend; a re-request from the renderer's `refresh()` would bring the double back (noted in the todo Resolution).

## Verification

- RED at HEAD: new `it.each` (gog, nile) in `libraryStoreFollowers.test.ts` received 2 requests per row (`[undefined,"push"]` then `["gog"]` / `["nile"]`). GREEN after: 1 request, library filled from the store push.
- Three target suites: 66 passed before, 68 after (3 suites, all passing).
- Frontend project: 4 failed / 393 passed suites (18 failed tests) both before and after, identical failing set (nordLightPalette, labelSuiteI18nCensus, steamLoginPollLifecycle, storeEmbedSingleOpener), none importing libraryState.
- `pnpm codecheck` exit 0; eslint 0 errors (12 pre-existing require-await warnings, none new); prettier check clean (file-info `ignored: false`); `pnpm planning-gates` 12/12; `graphify update .` run.
- Owed to CI: ubuntu jest of the same suites. Owed to operator: the live reconnect log check (steps in the todo Resolution).

## Deviations from Plan

None. The planned grep check on the three log strings was covered by the new jest assertions plus the source edit; the "No cache found, getting data from legendary..." line is retained.

## Observations

- `refresh()`'s Amazon full-cache assignment `nileLibraryStore.get('library', [])` applies no overrides while `loadAmazonLibrary` does. Predates this task; left alone as the plan directed.

## Known Stubs

None.

## Self-Check: PASSED
