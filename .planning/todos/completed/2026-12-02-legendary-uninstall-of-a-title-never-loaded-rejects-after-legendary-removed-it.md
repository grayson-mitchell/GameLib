---
created: 2026-12-02T04:40:00.000Z
title: "Uninstalling a title the library never loaded runs legendary, which removes the install, and then rejects, so the renderer is never told to refresh"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:798-831 (installState after the run)
  - src/backend/storeManagers/legendary/library.ts:531-546 (installState(false) sets properties of undefined)
  - src-tauri/crates/gamelib-legendary/src/game/uninstall.rs (uninstall, copied as recorded)
  - src-tauri/crates/gamelib-legendary/src/library.rs (install_state answers Thrown for a title with no loaded entry)
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-18: golden-first case `flows--uninstall--title-never-loaded` records the TS rejection; `game/uninstall.rs` drops a title with no loaded entry from the installed set (mirror-committing write) and carries on to the refresh. Named delta: `legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it` in golden/flows/deltas.json."
resolves_phase: "91.1"
---

## Problem

Found by 91-15 reading the port, not recorded as a golden case (the oracle's uninstall cases all load the entry first through `getGameInfo()`). `uninstall()` calls `installState(app, false)` after a clean run, which sets `is_installed` on `library.get(app)`; for a title whose metadata file was skipped or unreadable that is `undefined`, the assignment throws, and `uninstall` rejects after legendary has already removed the install and before it sends `refreshLibrary` or removes the shortcuts. Rust copies it as `legendary_uninstall:failed`. The user sees a failed uninstall for a game that is gone.

## Solution

Not part of the port. Treat a title with no loaded entry as already not installed (drop it from the installed set and carry on to the refresh), and add a golden case for it.
