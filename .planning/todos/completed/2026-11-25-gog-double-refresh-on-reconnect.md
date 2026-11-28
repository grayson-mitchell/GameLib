---
created: 2026-11-25T04:30:00.000Z
title: "GOG library refreshes twice back to back when the connection returns after an offline launch"
area: gog-library
files:
  - src/backend/sidecar/shellFilesFlowRegistration.ts (deferred version-change clear pushes refreshLibrary, ~line 270)
  - src/backend/storeManagers/gog/library.ts (refresh(), ~line 545)
severity: minor
platform: any
ready: code
---

## Problem

Found in the live check of `.planning/debug/resolved/gog-offline-empties-cache.md` (2026-11-25). After an
offline version-change launch, Wi-Fi back on:

- 17:22:27 `Connectivity: online`
- 17:22:28 `Getting GOG library`
- 17:22:32 `No cache found, getting data from gog...`, `Saved games data`, `Getting GOG library` again

Two full GOG refreshes run within ~4 s. Likely one comes from an online-return refresh path and the second
from the deferred version-change clear (`clearAndRefresh` -> `pushFrontendMessage('refreshLibrary')` ->
renderer sees the just-cleared store -> `refreshLibrary('gog')`). Harmless but wastes a full
library + gamesdb refetch. Not checked whether Epic / Amazon double up the same way.

## Done when

Reconnecting after an offline version-change launch produces one `Getting GOG library`, and the library
still ends populated.

## Resolution (quick 261129-cn6, 2026-11-29)

Closed by quick 261129-cn6 (commit 77ea86c3a). Renderer-only fix.

- **The cause, corrected.** Both refreshes come out of the one push the deferred version-change clear sends; there is no
  separate online-return refresh. The first is `refreshLibrary`'s backend leg (all runners, because the push names no
  runner). The second is `refresh()`'s GOG no-cache branch, which re-requested `gog` after reading the renderer
  snapshot before the shell's post-persist store push had landed (85-17 ordering,
  debug/resolved/scoped-refresh-stale-library.md), so the read saw the just-cleared store. The sidecar's single push is
  already pinned by `shellFilesFlows.test.ts` ('offline: clears and refreshes once the connection returns').
- **The fix.** `libraryState.refresh()` no longer re-requests GOG or Amazon from the backend when the cache reads empty
  (Amazon had the same shape; Epic does not double, its branch only reads the library file). `refreshLibrary` has just
  asked the backend for the same scope, and `registerLibraryStoreFollowers` fills the library when the store push lands.
  The branches now log one fixed line each ("GOG cache is empty after the library refresh; ...").
- **The tests.** New end-to-end `it.each` (gog, nile) in `libraryStoreFollowers.test.ts` on the real transport: a cleared
  store, a push-origin `refreshLibrary`, then the shell's cache write. RED at HEAD with 2 sidecar `refreshLibrary`
  requests per row (`[undefined, "push"]` then `["gog"]` / `["nile"]`); GREEN with 1, and the library fills from the
  push. `libraryState.test.ts` empty-cache case now expects no request; `GlobalStateRefreshCacheGuard.test.ts` is
  rewritten to "never asks the backend again" with two self-tests (in-memory-length clause, re-requests an empty cache).
  The three suites: 66 passed before, 68 after. Frontend project: 4 failed / 393 passed suites before and after, the
  same four failing (nordLightPalette, labelSuiteI18nCensus, steamLoginPollLifecycle, storeEmbedSingleOpener),
  unrelated. `pnpm codecheck`, eslint (warnings only, none new) and prettier clean.
- **Where it was checked.** This Windows host only. CI jest (ubuntu) is owed the same suites; nothing here is OS-specific.
- **Owed to the operator, live, any OS.** Needs a signed-in GOG profile and a network toggle. (1) On a prior online run
  set localStorage `last_version` to `0.0.1` from the devtools console, then quit. (2) Turn the network off and launch.
  (3) Turn it on and read the log: pass is one `Getting GOG library` after `Connectivity: online`, no second one, no
  `No cache found, getting data from gog...`, and GOG ends with its games. The new line `GOG cache is empty after the
  library refresh; the library shows it when the store write lands` may appear once.
- **Note for 261129-cn7.** If cn7 makes the post-clear refresh refetch GOG when api_info is empty, it must do so in the
  backend, never as a re-request inside the renderer's `refresh()`, or this double comes back.
