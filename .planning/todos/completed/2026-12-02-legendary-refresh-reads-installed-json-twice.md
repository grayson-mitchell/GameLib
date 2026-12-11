---
created: 2026-12-02T03:31:00.000Z
title: "refresh() reads installed.json and the third-party list twice, so a corrupt file is logged twice"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts (refreshLegendary, refresh)
  - src-tauri/crates/gamelib-legendary/src/library.rs (refresh_legendary and refresh, copied as recorded)
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-19: `library::refresh_legendary` no longer ends with `refresh_installed`; the call in `refresh` (after the account reload) is the one read, so `installed.json` and the third-party list are read once per refresh and a corrupt one is logged once. No recorded case changed, so there is no delta key; `tests/golden_library.rs` `a_refresh_reads_installed_json_once` pins it."
resolves_phase: "91.1"
---

## Problem

Found by 91-13 while porting `refresh`. `refreshLegendary` ends with `this.refreshInstalled()` (after a run, not on the
Epic-offline early return) and `refresh` calls `this.refreshInstalled()` again straight after `loadGamesInAccount()`.
The second read replaces the first one's result with the same data, so the only visible effect is that a corrupt
`installed.json` or third-party list is logged twice per refresh, and the two files are read twice.

## Solution

Not part of the port. Drop the call inside `refreshLegendary` (the one in `refresh` is the one that matters, since the
metadata folder is reloaded between them), after checking nothing reads `installedGames` in between.
