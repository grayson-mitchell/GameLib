---
created: 2026-11-28T00:00:00.000Z
title: "GOG installs are invisible to the cross-store removal-overlap guard"
area: safety
files:
  - src/backend/storeManagers/gog/library.ts (getListOfGames, line 712)
  - src/backend/safety/knownInstalls.ts (collectKnownInstalls, line 84)
  - src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts (mock at line 70)
severity: major
platform: any
ready: code
---

## Problem

`GOGLibraryManager.getListOfGames()` returns `libraryStore.get('games', [])`. Those are the entries persisted in
`gog_library.json`, where `refresh()` deliberately writes `is_installed: false` and no install path for every title (it keeps
install data out of the library store and overlays it from `installed.json` in memory only).

`collectKnownInstalls()` keeps only entries with `game.is_installed` true (or Steam's in-progress installs). So no GOG install
ever reaches the cross-store removal-overlap guard. When another store's uninstall or removal is checked for overlap, the GOG
install folders are not on the list, and the guard cannot refuse a removal that would reach into one. Legendary persists its
overlaid library, so GOG is the only store affected.

The tests hide this: `uninstallSafety.test.ts` mocks GOG's `getListOfGames` to return `is_installed: true` with an
`install.install_path`, a shape the real manager never returns.

Found during debug session `library-install-state-disagrees` (2026-11-28). It is not the cause of that session's symptoms.

## To do

- Make `getListOfGames()` return entries with the `installed.json` overlay applied, the same way the in-memory `library` Map
  is built, or have `collectKnownInstalls` read the GOG installed list directly. Check the other `getListOfGames` callers
  (for example `src/backend/info/crossover.ts`) for behaviour that depends on today's shape.
- Add a test that drives the guard through the real GOG manager shape (persisted entry with `is_installed: false` plus an
  `installed.json` record) and shows the GOG install is counted as known.

## Resolution (quick 261128-r50, 2026-11-28)

**Cause.** `getListOfGames()` returned the persisted `gog_library.json` entries, which `refresh()` writes with
`is_installed: false` and no install path. `collectKnownInstalls` keeps only `is_installed` entries, so no GOG install
ever reached the cross-store removal guard. The test fakes returned an overlaid shape the real manager never did, which
is why nothing caught it.

**Decision.** Of the todo's two options, `getListOfGames()` now applies the overlay (the first option), so GOG's list has
Legendary's and Nile's shape and the guard keeps one store-agnostic path. The overlay is the in-memory `installedGames`
Map that `refreshInstalled()` loads from installed.json, the same one `loadLocalLibrary` and `getInstallAndGameInfo`
use. Entries are returned as copies and the method never writes the store, so the library store still holds no install
data.

**Callers.** `info/crossover.ts` reads only `app_name`, `title` and `runner`; `gamedetails/dispatch.ts` calls Legendary's
list only. Neither depends on the old shape. Nine non-test files name `getListOfGames`, as at planning time.

**Tests.** The two new tests in `gog/__tests__/library.test.ts` drive the real manager (persisted `is_installed: false`
plus an installed.json record) through `getListOfGames()` and through `collectKnownInstalls`. RED was 2 failed. Restoring
the old one-line body fails both, and assigning onto the stored entry in place fails the untouched-entries test. The
`uninstallSafety.test.ts` mock already had the overlaid shape; it now says so, and `knownInstalls.ts`'s header names the
overlay and the test that pins it.

**Not changed.** A signed-out store gives the guard an empty list for that store: sign-out clears GOG's, Legendary's and
Nile's library stores but not their installed lists. That holds for all three stores and is outside this todo, which is
about a signed-in GOG library. Before the first `refresh()` the overlay is empty too, the never-loaded-is-empty stance
`knownInstalls.ts` documents.

**Verified.** On the Windows host: `library.test.ts` 23 to 25 passed (commit `4bf5d6762`); knownInstalls, uninstallSafety
and crossover unchanged at 37; all four suites 62 after the comment-only commit `a80a790a1`; `pnpm codecheck` exit 0; no
new eslint warning (library.ts 58, library.test.ts 2, as before); prettier clean.
