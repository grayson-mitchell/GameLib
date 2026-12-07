---
created: 2026-12-05T10:00:00Z
title: "After an Amazon install finishes, the game page and library show the game as not installed until you navigate away and back"
area: library-ui
files: []
severity: medium
platform: windows
ready: live-gate
found_by: 'The 2026-12-05 Windows live check of 2026-12-03-nile-post-install-wait-and-retry-live-check.md, recorded by quick 261205-dn0: seen after both Squirrel with a Gun installs that finished'
status: CLOSED
resolution: "installState left the in-memory entry and the stored list stale until the next refresh; fixed in 90.3-11 (568ccbc16, 15a67c592) and confirmed on Windows 2026-12-07"
---

## Problem

After an Amazon (nile) install finishes successfully, the game page / library does not show the game as installed
until the operator navigates away and back, or restarts the app. Seen twice on 2026-12-05 on Windows 11 in
`pnpm tauri:dev`, both times with Squirrel with a Gun (`amzn1.adg.product.cd30d5a5-1a36-4888-be23-f87e0a488431`),
after the installs whose `Finished Installation` was logged at 06:16:36 and 09:47:35. Workaround: navigate away and
back.

## What the backend held

Both times nile `installed.json` and `store_cache/nile_library.json` had `is_installed: true` with the right install
path, `Finished Installation` was logged, and the post-install `Refreshing library... Game list updated, got 3 games`
ran. So the install did not fail and the backend state was right; the renderer's view was stale. Log:
`%LOCALAPPDATA%\gamelib\logs\gamelib.log`.

## Not established

The cause was not investigated, and this todo names no source file for that reason (`files: []`). Also unknown:
whether it happens on macOS or Linux, whether it happens for Epic, GOG or Steam installs, whether it happens for an
Amazon game with no PostInstall programs, and which renderer view stayed stale (it was observed as "the game page /
library"). Nothing observed supports a suspected cause or component, or any link to the quick 261203-nwx setup
change.

## Done when

- The cause is found and recorded in this todo.
- A test pins the fix's mechanism.
- A live Windows Amazon install that finishes shows the game as installed on the game page and in the library
  without navigating away or restarting.

## Links

- `.planning/todos/completed/2026-12-03-nile-post-install-wait-and-retry-live-check.md` (the closed live check, where
  it was found)
- Quick 261205-dn0 (recorded it)

## Investigation 2026-12-07 (90.3-10)

Windows 11, `pnpm tauri:dev` on main with quick 261207-hqh (`c0ceb9996`, the game page watches `amazon.library`) and the
90.3-10 diagnostics (`12374f857`). Game: Caravan SandWitch (`amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b`),
no PostInstall programs. Operator saw: the game page updated for the install and for the uninstall (did not reproduce on
the game page). Library tile not reported either way (open question).

Log lines (`%LOCALAPPDATA%\gamelib\logs\gamelib.log`):

Install
- 13:52:22 `[Frontend] [refreshLibrary] runner=nile origin=game-status`
- 13:52:22 `[Frontend] [Library] nile <id> status done: renderer says installed=false`
- 13:52:22 `[Nile] install end for <id>: library says installed=false`
- 13:52:22 `Finished Installation`, then `[Nile] Refreshing library...`
- 13:52:24 `[Nile] Game list updated, got 3 games`
- No `refreshLibrary push received for nile` and no `nile refresh applied` after the install.

Uninstall
- 13:52:53 `[Frontend] [Library] refreshLibrary push received for nile`
- 13:52:53 `[Frontend] [Library] nile <id> status done: renderer says installed=true`
- 13:52:53 `Finished uninstalling`, then `[Nile] Refreshing library...`
- 13:52:55 `[Frontend] [Library] nile refresh applied: 3 installed`
- 13:52:55 `[Nile] Game list updated, got 3 games`
- `store_cache/nile_library.json` afterwards: Kiborg true, Caravan SandWitch false, Squirrel with a Gun true (2 installed).

Findings
- Install: the backend's own library said `installed=false` at install end although `install()` had called
  `installState(id, true)`, so the backend entry was stale at that point. `install()` sends no `refreshLibrary` push; the
  only renderer refresh was the one the `done` status triggered, and it ran before the backend library sync finished
  (:22 vs :24).
- Uninstall: the push refresh applied at :55 counted 3 installed while the store holds 2, so the renderer's nile library
  was one entry behind the backend when that refresh landed (Caravan still counted installed).
- Both are renderer-library lag. The game page recovers (consistent with 261207-hqh's `amazon.library` dependency). Not
  established: whether the library grid / tile stays stale, and why `installState(id, true)` is not visible to
  `getGameInfo` at install end.

Cause: not proven. Candidates, from the log order only: `install()` sends no post-sync `refreshLibrary` push, and the
`done`-triggered refresh runs before the library sync; the uninstall push refresh reads the library before the backend
sync completes.

Next: check the library tile after an install and an uninstall; then `/gsd-plan-phase 90.3 --gaps` for the fix, its
mechanism test and a second Windows run.

## Cause 2026-12-07 (90.3-11)

`NileLibraryManager.installState` updated `installedGames` only. The two things readers see, the in-memory entry that
`getGameInfo` returns and the stored list `libraryStore['library']`, were rebuilt only by the next `refresh()` (it awaits
`nile library sync`, about 2 s), so at install end the entry still said `is_installed: false` and the page's refetch at
`done` read that (the `install end ... installed=false` line). The uninstall mirrors it. The renderer's one-behind
`applied: 3 installed` was the 85-17 race between the RPC reply and the store push, which the renderer's store follower
closes once the store write lands; `installState` now writes the changed entry before the operation answers, through one
helper (`installFieldsFor`) shared with `loadGamesInAccount`, and `install()` calls it after the setup check. Pinned by
`src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts` (real library manager, real `install()` and
`uninstall()`). Fixed in code only: the second Windows run is owed (`ready: live-gate`).

## Live re-check 2026-12-07 (90.3-11)

Windows 11, `pnpm build:sidecar` then `pnpm tauri:dev`, main with 15a67c592. Game: Caravan SandWitch
(`amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b`). Operator saw: the game page and the Library tile flipped right
away at the end of both the install and the uninstall, and were still correct 30 s later. Squirrel with a Gun was not
re-run (it was already installed).

Log lines (`%LOCALAPPDATA%\gamelib\logs\gamelib.log`):

Install
- 16:42:56 `[Frontend] [Library] nile <id> status done: renderer says installed=false`
- 16:42:56 `[Nile] install end for <id>: library says installed=true`
- 16:42:56 `[Nile] Refreshing library...`
- 16:42:58 `[Nile] Game list updated, got 3 games`
- No `refreshLibrary push received` after the install (none is sent, by design). The stored installed count right after
  the install was not captured separately; the install end line and the page and tile flip are the install-side evidence.

Uninstall
- 16:45:27 `[Nile] Uninstalling <id>: ... nile.exe uninstall ...`
- 16:45:29 `[Frontend] [Library] refreshLibrary push received for nile`
- 16:45:29 `[Frontend] [Library] nile <id> status done: renderer says installed=true`
- 16:45:29 `[Backend] Finished uninstalling`, then `[Nile] Refreshing library...`
- 16:45:32 `[Frontend] [Library] nile refresh applied: 2 installed` (stored installed count in
  `store_cache/nile_library.json` after the uninstall: 2, Kiborg and Squirrel with a Gun: equal; it read 3 against 2 before)
- 16:45:32 `[Nile] Game list updated, got 3 games`

No errors or warnings in that window. Result: PASS. The `status done: renderer says installed=` flag still shows the old
value for a moment on both, as the plan expected (the store announcement trails the status frame); the page and tile were
right.

## Resolution

Closed 2026-12-07. Cause: `NileLibraryManager.installState` updated `installedGames` only, so the in-memory entry that
`getGameInfo` returns and the stored library list stayed stale until the next `refresh()`. Fix: `installState` now also
replaces the in-memory entry and patches one entry of a copy of the stored list through `installFieldsFor`, and `install()`
calls it after the setup check (test `568ccbc16`, fix `15a67c592`; mechanism pinned by `installStateEntry.test.ts`).
Verified live on Windows 2026-12-07 (see Live re-check above).
