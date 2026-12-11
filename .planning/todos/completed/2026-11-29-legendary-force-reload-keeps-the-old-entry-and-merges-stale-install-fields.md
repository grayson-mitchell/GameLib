---
created: 2026-11-29T22:00:00.000Z
title: "getGameInfo(app, true) keeps the old entry when the reload fails, and reads install fields from a stale map"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:260-279 (getGameInfo)
  - src-tauri/crates/gamelib-legendary/src/library.rs (game_info, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--getgameinfo--force-reload-of-skipped-title-keeps-old-entry.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--staleness--save-path-stale-until-refresh-installed.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-19: `library::game_info` with `forceReload` reads `installed.json` again first (an unreadable one leaves the installed set as it was) and drops the entry when the file is gone, unreadable or now skipped, so the call answers nothing and the mirror loses the entry. Named delta: `force-reload-keeps-the-old-entry-and-merges-stale-install-fields` in golden/library/deltas.json. `installState(app, false)` for a never-loaded title is unchanged (it still fails, as recorded)."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). A forced reload of a title whose file is now unreadable,
or is now skipped (Unreal Engine, mod, mobile-only), answers the entry from before the reload. The install fields of a
reload come from the in-memory `installedGames`, so a `save_path` changed in `installed.json` stays stale until
`refreshInstalled` runs. `installState(app, false)` for a title that was never loaded also throws
(`library--installstate--false-for-an-unloaded-game-throws`).

## Solution

Not part of the port. Drop the entry when its file is gone or skipped, and re-read `installed.json` on a forced reload.
