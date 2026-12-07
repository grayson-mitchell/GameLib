---
phase: quick-261128-r50
verified: 2026-11-28T00:00:00Z
status: passed
score: 5/5 must-haves verified
behavior_unverified: 0
---

# Quick 261128-r50 Verification Report

**Goal:** GOG installs reach the cross-store removal-overlap guard (todo severity major), todo moved to completed.
**Status:** passed. **Re-verification:** No.

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `getListOfGames()` returns installed entries with `is_installed: true` and the installed record as `install`; uninstalled entries unchanged | VERIFIED | `gog/library.ts` L719-725: maps persisted entries, `this.installedGames.get(app_name)` overlay, spread copy. Test A in library.test.ts passes. |
| 2 | `collectKnownInstalls` through the real GOG manager lists `gog:1207658930` for another store's removal, nothing when self | VERIFIED | Test B passes (62/62 across the four suites). |
| 3 | `getListOfGames()` never writes install data to the store | VERIFIED | Body is `.map` returning `{ ...game, ... }` copies or the untouched entry; no `libraryStore.set`. Test A asserts the persisted objects are unchanged and `libraryStore.set` not called. |
| 4 | Other callers unaffected; counts stay | VERIFIED | See caller audit. Jest: library 25, knownInstalls + uninstallSafety + crossover 37, total 62 passed. |
| 5 | Todo moved to completed with Resolution | VERIFIED | Pending copy absent; `git ls-files` shows the completed copy tracked; `## Resolution (quick 261128-r50, 2026-11-28)` present. |

## Caller audit (getListOfGames)

Non-test files naming it: 9. Four are definitions or the type (`legendary`, `nile`, `sideload`, `steam` library managers, `common/types/game_manager.ts`) plus GOG's own. The consumers are:

- `safety/knownInstalls.ts` (`collectKnownInstalls`): the intended consumer. Its own callers are all removal guards (`gog/games.ts` uninstall, `sideload/games.ts`, `steam/safeSteamRemove.ts`, `utils/uninstaller.ts`, `utils.ts` reset). None is UI or launch. The only behavioural change is that a removal overlapping a GOG install is now refused, which is the fix. The removed game's own key is excluded via `self`.
- `info/crossover.ts`: maps only `app_name`, `title`, `runner`. No change.
- `gamedetails/dispatch.ts`: calls Legendary's manager only. No change.

No caller reads `is_installed` or `install` from GOG's list for UI or launch decisions. No caller writes returned entries back: the overlay is a spread copy. `install` shares the reference to the in-memory `installedGames` record, the same as `loadLocalLibrary` and `getInstallAndGameInfo` already do; no caller mutates it.

## Tests run (Windows)

`jest gog/library.test.ts safety/knownInstalls.test.ts gog/uninstallSafety.test.ts info/crossover.test.ts`: 4 suites, 62 tests passed.

## Anti-patterns

No TBD/FIXME/XXX in the changed lines. Commit `a80a790a1` is comment-only.

## Notes (not gaps)

Out of scope and recorded in the Resolution: a signed-out store gives the guard an empty list; before the first `refresh()` the overlay is empty.
