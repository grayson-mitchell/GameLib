---
phase: quick-261231-ia7
plan: 01
subsystem: steam bridge
tags: [steam-cloud, auto-cloud, bridge, saves]
requires: [quick-261230-vn4, quick-261231-f3g]
provides:
  - "auto_cloud: copies the save folders Steam syncs itself between Mac Steam and the bottle"
affects: [bridged launch and exit, the game page's Steam route row]
requirements: [QUICK-261231-ia7]
completed: 2026-12-31
status: complete
---

# Quick 261231-ia7: Sync the Auto-Cloud saves of bridged games Summary

Worked inline from the todo, without a separate PLAN. Code: 6a3ffd3e8b, b0307cab34. Status and reuse of reads: 8a92d04951. **Live check passed on macOS, 2026-12-31.**

## How it works

Copies, not links. After Steam's launch download, and before the game starts, GameLib compares Steam's folder with the bottle's and
copies what changed. After play it copies the game's changes to Steam's folder, then ends the helper, which is when Steam uploads.
A record of the last sync (`steam-bridge/auto-cloud/<appId>.json`) tells which side changed.

## Decisions

- User, 2026-12-31: when both copies changed, or differ at the first sync, a dialog at launch asks (Steam Cloud saves, this Mac's
  saves, or play without syncing).
- The chosen copy wins for every file that differs. A file only the other copy has stays where it is.
- No save is deleted on either side. A replaced file goes to `save-backups/steam-cloud/<appId>/`: the last 10 syncs, and every one
  from a choice.
- The record belongs to one Steam account and one install. Another account or a reinstall asks.
- Nothing is copied without a finished download, while the game may still run, or in DRM mode (no helper holds the exit sync back).

## Which games

A rule counts only when it has a place on both Windows and the Mac: Portal, Portal 2, Low Magic Age, Vampire's Fall, All Will Fall,
Cat Quest, XCOM, The Binding of Isaac (`serial.txt`) and one of Gothic 1 Remake's two rules. The todo listed The Planet Crafter as
well. That was wrong: it has one rule per system, and Mac Steam's cache marks its three cloud files as Windows only.
The game page's line now shows only for a game with a rule that does not sync, or in DRM mode.

## Review

An independent review found eight defects, two of them serious (a reinstall's blank save replacing the cloud one, and "Use Steam
Cloud saves" still sending this Mac's). All are fixed in b0307cab34.

## Live check (macOS, 2026-12-31)

- All Will Fall (2706020): the launch asked, "Use Steam Cloud saves" copied 1331 files into the game, and the user saw the cities.
  Two new saves were copied out when the game ended, and Steam's log reads "Upload OK" for both and "Upload complete, result OK".
  So the exit sync uploads NEW files, although it logs "No launch record found".
- Low Magic Age (576770): the choice copied 242 files, and the next launch copied none and did not ask. The game itself shows a
  blank window: the known Rosetta/Wine hang in `.planning/debug/low-magic-age-no-window.md`, which predates this work.
- User feedback: the button said Launching for the whole wait (28 s to compare, then up to 59 s with the answer and the copy). It now
  says "Syncing Saves" when a sync takes over half a second, before and after play, and the second comparison reads only what
  changed. Most of the wait was the debug build: a release build reads the same 857 MB in 3.1 s, measured alone.

## Tests

gamelib-steambridge and gamelib-steamlaunch 2473 passed, the shell's bridge tests 130 passed, clippy and fmt clean, the translation
checks and related jest suites pass. No golden recording changed.

## Not verified

- The "Syncing Saves" label has tests but was not seen in the app.
- The uploaded saves were not opened on a second computer.
- Offline, and a clash after both sides were played.
- A game installed before this change syncs only after a library Refresh, which is when its save rules are read.
