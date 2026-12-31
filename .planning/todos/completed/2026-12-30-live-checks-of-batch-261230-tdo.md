---
created: 2026-12-30
title: "Live checks of the open-todo batch: scripts, play time, uninstall, display sleep, move and Workshop queries (261230-tdo)"
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/quick/261230-tdo-open-todos-batch/261230-tdo-SUMMARY.md
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

The fixes pass automated tests on Linux. None has run in the app or against a real Steam client.

## macOS

- [ ] Run `pnpm build-steam-bridge`, then open the Workshop screen of All Will Fall (2706020): items show, and the helper log has
      `callresult iCallback=3401 failed=0`
      - 2026-12-30: half. The log line is there and the game logs "We have fetched 5 items" (0 before). No item was seen on screen. The
        game has no Workshop screen of its own that we found; its Workshop buttons do nothing:
        `2026-12-30-bridged-games-cannot-open-steam-links.md`
- [x] Core Keeper still starts through the bridge
      - 2026-12-30: CrossOver 26.3.0, fresh install. Helper log: HELLO, `SteamAPI_Init` ok=1, `callresult iCallback=3401 failed=0`
        (UGC 016). `Player.log`: "steam initialized successfully"
- [x] With two Steam games running, Update, Verify and Move of either one are refused
      - 2026-12-30: All Will Fall and LIMBO. The buttons are greyed out (LIMBO: Move and Verify), so the check behind them was not reached
- [x] Set an After exit script on a bridged game, quit GameLib while it runs, start GameLib: the script runs once
      - 2026-12-30: All Will Fall, once at the next start, and once after a normal exit. A first try failed on a path saved with a
        leading space: `2026-12-30-script-path-with-a-leading-space-fails-silently.md`

## Any system

- [x] Uninstall a Steam game through Steam with the settings box ticked: Cancel keeps the settings, confirming removes them
      - 2026-12-30: could not be done as written on macOS: with the delete setting off GameLib showed no box. With it on, Steam removed Conquest of Elysium 3 without
        its window and the settings went with it
      - 2026-12-31: passed on macOS once quick 261231-g7a showed the box first: LIMBO confirmed, Avadon cancelled
- [x] Play a Steam game for a few minutes and close it: the play time changes within ten minutes without a Refresh
      - 2026-12-30: LIMBO, macOS, 17 to 19 minutes within 9 seconds
- [x] Reload the page while a game runs: the display stays awake until the game ends
      - 2026-12-30: macOS, by `pmset -g assertions`: kept over a reload and over the end of a second game, gone with the last one
- [x] Move an Epic, GOG or Amazon game into another game's folder: refused, and the other game is named
      - 2026-12-30: Warbreeds (GOG) into Bloody Hell, by the log; nothing was copied
- [x] Cancel a Steam install but keep its files, then restart: one notice, and no download starts
      - 2026-12-30: Machinarium, macOS. Two notifications reached macOS, matching the two unfinished installs (the other is app 292030);
        dev builds do not show them on screen. No download started
