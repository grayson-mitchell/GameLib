---
created: 2026-12-04T20:00:00.000Z
title: "The game page's bridge-route row does not refetch after a library push, so its route, reason and installedIn stay as first fetched"
area: ui
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx
  - src/backend/storeManagers/steam/bridgeRouteVerdict.ts
found_by: 'quick 261204-nnf planning'
---

## Problem

The game page's bridge-route row (`AppleWikiInfo.tsx`) fetches `getSteamBridgeRoute` in an effect keyed on
`[gameInfo.runner, gameInfo.app_name]`, and only remounts when the user switches tabs (`TabPanel` renders the active
tab only). A `pushGameToLibrary` for the same app changes neither key: the forced-Windows clear's push (quick
261204-nnf) or an uninstall's. So while the tab is open the row's route, its reason (`user-forced-bottle`) and
`installedIn` stay as fetched, although the verdict reads the forced flag (`bridgeRouteVerdict.ts:71`) and the
install state, both of which an uninstall changes. The Rust push cannot reach this; it is a renderer change.

## Fix

Refetch when the pushed entry's install state changes, for example by adding `gameInfo.is_installed` and the install
platform to the effect's dependencies. Keep the cancel guard, and add a jest test that a push flipping `is_installed`
refetches the route.

## Resolution (quick 261205-9sp, 2026-12-05)

Closed by quick 261205-9sp (commits 3a1eddfc2 for the RED tests, 5da0ef64c for the fix and 8661743a0 for the pins).

- Where it lives. `AppleWikiInfo.tsx` selects this game's library-state entry as
  `{ libraryEntry: findLibraryGame(state, gameInfo.runner, gameInfo.app_name) }` (reusing `GamePageGate.tsx`'s
  lookup) and keys the bridge-route effect on `[gameInfo.runner, gameInfo.app_name, libraryEntry]`. The effect body
  does not read the entry; it is only the trigger. The `bridgeRouteCancelled` guard and the fail-closed `.catch` are
  unchanged. Tests in `components/__tests__/AppleWikiInfo.bridgeRouteRefetch.test.tsx`. No backend, Rust or
  `bridgeRouteVerdict.ts` change, although this todo named that file.
- Decision: the key is the entry by reference, not the field deps suggested above. The forced flag is not on
  `GameInfo`, so the forced-Windows clear (quick 261204-nnf) pushes the entry as held, with `is_installed` unchanged:
  no list of fields can see that push. GamePage replaces its `gameInfo` after every Steam library change, so keying on
  the prop's identity would refetch on other games' pushes. The prop's install fields change only after GamePage's
  `getGameInfo` round trip for the same push, so adding them would fetch a second time per flip and add no coverage.
  `applyGamePushes` -> `upsertManyByAppName` replaces only the pushed game's entry, so only a push for this game
  changes `libraryEntry`. The selector returns a one-key object on purpose: `bindStoreHooks` wraps every selector in
  `useShallow`, which compares a returned object's top-level values with `Object.is`. Returned bare, the entry would
  be compared field by field and an as-held push could be judged equal and dropped. `refresh()` and override updates
  rebuild the Steam list and refetch the route once, which is acceptable.
- Tests (7, jsdom, the push fired through the real `applyGamePushes`). Test 1 mount fetches once and shows the row;
  Test 2 an `is_installed` flip refetches and hides the row on a `not-eligible` verdict; Test 3 an as-held push
  refetches; Test 4 another Steam game's push does not; Test 5 a new `gameInfo` object with unchanged fields does not;
  Test 6 an earlier verdict resolving after a newer one is not applied; Test 7 a GOG game never calls
  `getSteamBridgeRoute`. RED at HEAD: tests 2 and 3, `expect(received).toHaveLength(expected)` (expected 2, received
  1, `["620"]`).
- Mutations, each restored byte for byte. M1 (deps back to `[runner, app_name]`) failed tests 2, 3 and 6 on the call
  count. M2 (`gameInfo` in place of `libraryEntry`) failed tests 2, 3, 5 and 6. M3 (the success-path cancel check
  deleted) failed test 6, the row showing the late `Bottled Steam client` verdict. M4 (selector returns
  `state.steamLibrary`) failed test 4.
- Not claimed. No live run on a Mac. The `gamelibFix` effect is unchanged on `[runner, app_name]`.
