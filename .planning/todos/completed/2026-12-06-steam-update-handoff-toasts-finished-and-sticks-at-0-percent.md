---
created: 2026-12-05T19:20:00.000Z
title: "Steam update handed off to Mac Steam toasts 'update finished' at once and leaves the game stuck at 'updating game 0%'"
area: steam
files:
  - src/backend/downloadmanager/downloadqueue.ts (the 'handed off to the Steam client' branch)
  - src-tauri/crates/gamelib-steaminstall/src/update_native.rs (update_registered_game)
severity: medium
platform: any
ready: code
resolved: 90.2-39 live gate on signed v0.15.1, 2026-12-06: item 2 passed (hand-off message, no finished toast, done 51 s after the hand-off)
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (item 2 of `90.2-HUMAN-UAT.md`, gap G-90.2-2-HANDOFF).

WazHack (264160) is Mac-Steam-managed; its ACF `buildid` was lowered to fake an update. Pressing Update at 06:54:32
logged `[DownloadManager]: Update of 264160 handed off to the Steam client`, and the item was added to and removed from
the download manager in the same second. Then:

- a toast said the update finished, although nothing had updated: Steam only opened
  `steam://nav/games/details/264160`, and Steam's content_log shows no 264160 activity;
- the game page stayed "updating game" and the library tile "updating game 0%" until GameLib was restarted.

So a hand-off is reported as a finished update, while the game's status is left in updating with nothing to end it.

## Fix

At a hand-off, say what happened (the update was handed to Steam), not that it finished, and either clear the updating
status at once or end it from the update-aware poll when Steam's ACF reaches the target build (or the poll gives up).
Related: `2026-12-04-steam-registered-update-with-no-acf-hands-off-to-steam.md` (the no-ACF case of the same hand-off).
