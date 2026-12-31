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
status: incomplete
---

# Quick 261231-ia7: Sync the Auto-Cloud saves of bridged games Summary

Worked inline from the todo, without a separate PLAN. Code: 6a3ffd3e8b, b0307cab34. **The live check is owed.**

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

## Tests

gamelib-steambridge and gamelib-steamlaunch 2470 passed, the shell's bridge tests 130 passed, clippy and fmt clean, the translation
checks and related jest suites pass. No golden recording changed.

## Not verified

- Nothing ran against Steam. The open question is whether the exit sync uploads a NEW file: its log says it looks for "new and
  updated files", and also that without a launch record it skips "files added/removed while the game was running".
- Offline, a real clash, and a second computer.
