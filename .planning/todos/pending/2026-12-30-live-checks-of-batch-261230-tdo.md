---
created: 2026-12-30
title: "Live checks of the open-todo batch: scripts, play time, uninstall, display sleep, move and Workshop queries (261230-tdo)"
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/quick/261230-tdo-open-todos-batch/261230-tdo-SUMMARY.md
---

## Problem

The fixes pass automated tests on Linux. None has run in the app or against a real Steam client.

## macOS

- [ ] Run `pnpm build-steam-bridge`, then open the Workshop screen of All Will Fall (2706020): items show, and the helper log has
      `callresult iCallback=3401 failed=0`
- [ ] Core Keeper still starts through the bridge
- [ ] With two Steam games running, Update, Verify and Move of either one are refused
- [ ] Set an After exit script on a bridged game, quit GameLib while it runs, start GameLib: the script runs once

## Windows

- [ ] Library refreshes and installs of Epic, GOG and Amazon still work, and are quicker
- [ ] Uninstalling an Epic game that has its own uninstaller waits for it

## Any system

- [ ] Uninstall a Steam game through Steam with the settings box ticked: Cancel keeps the settings, confirming removes them
- [ ] Play a Steam game for a few minutes and close it: the play time changes within ten minutes without a Refresh
- [ ] Reload the page while a game runs: the display stays awake until the game ends
- [ ] Move an Epic, GOG or Amazon game into another game's folder: refused, and the other game is named
- [ ] Cancel a Steam install but keep its files, then restart: one notice, and no download starts
