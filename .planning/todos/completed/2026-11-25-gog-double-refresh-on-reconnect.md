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

## Resolution

Closed by quick 261128-u6z.

1. **Root cause, confirmed in the code.** It was one trigger, not two. `Connectivity: online` runs the deferred
   version-change clear (`clearAndRefresh`, `src/backend/sidecar/shellFilesFlowRegistration.ts`), which empties the GOG,
   Epic and Amazon caches and pushes `refreshLibrary`. The renderer's push handler
   (`src/frontend/state/initStateSubscriptions.ts`) runs `refreshLibrary({ origin: 'push' })`: one all-runner
   `window.api.refreshLibrary` RPC, which is the first `Getting GOG library`. The shell answers that RPC as soon as it
   reads the line, but sends the write's `storeChanged` only after persisting it (85-17, Pitfall 8). So when the RPC
   resolves, `refresh()` in `libraryState.ts` reads the renderer's still-cleared snapshot, its empty-cache guard fires,
   and `window.api.refreshLibrary('gog')` runs the second `Getting GOG library`. Paths checked that do not refresh the
   GOG library when the connection returns: GOG `init()`'s `runOnceWhenOnline` callbacks (manifests, redist), the GOG
   user-details, playtime-sync and presence bootstrap blocks, the sign-in probe pass, Steam's own
   `runOnceWhenOnline(() => this.refresh())`, and the renderer's `followConnectivity`.
2. **The fix.** `refresh()` takes an `afterBackendRefresh` parameter; `refreshLibrary`, which has just awaited the
   backend refresh for the runners `refresh()` includes, passes true. An empty snapshot is then read as "that write's
   push has not landed", and the fill is left to `registerLibraryStoreFollowers`. A standalone `refresh()` keeps its
   empty-cache fetch. Commits: GOG RED `efaedb85f` and fix `4c72f5904`; Epic and Amazon RED `6cb34e865` and fix
   `e47c6d5dc`.
3. **Epic and Amazon.** They had the same exposure in the code: the clear empties both caches, the all-runner refresh
   rewrites both, and the empty-cache fetch re-ran the legendary refresh through `readConfig('library')` and
   `nile library sync` through `refreshLibrary('nile')`. Which store doubles depends on whose write is last before the
   RPC answer; the live run showed GOG. Both are fixed by the same gate, each with its own failing-first row. Steam and
   sideload have no empty-cache fetch in `refresh()`, so they cannot double this way.
4. **The related todo stays pending.**
   `.planning/todos/pending/2026-11-25-version-change-clear-races-startup-gog-refresh.md` is not closed by this. Its
   clear lands during or after the sidecar's own startup GOG refresh and empties `gog_api_info.json`, a backend ordering
   this renderer change does not touch.
5. **What was verified, and what was not.** The live reconnect was not re-run. The jest rows drive the real transport,
   the real stores and the real `libraryState`, in the order the live log showed (RPC answer before the store push). To
   check live: do an offline version-change launch, turn Wi-Fi on, and count `Getting GOG library` after
   `Connectivity: online`. Expect one, with no empty-cache line from the renderer.
