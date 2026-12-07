---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch on posix ends at once and sends nothing when the game is already running at Play"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the posix first tick)
severity: medium
platform: any
ready: code
---

## Problem

When the game is already running at Play, the watch ends at its first tick and never tracks it, so the card never shows playing and Stop's watch cancel finds nothing. The Rust keeps it (D-18).

Source: 90.2-02 quirk 10; case `watch--posix-already-running-at-play`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Track an already-running game (send `playing` and follow it to exit), and re-record the case.

## Resolution 2026-12-07: fixed in 90.3-09

`Watch::run_posix` now keeps a `running_at_play` flag. When the RunningAppID poller reports the appId and the watch has sent neither `launching`, `playing` nor `done`, the watch no longer ends at that first look: it falls through to the install-folder scan, sends `playing` when the game's pid is found (so Stop's `cancel_watch` finds the registered handle), and sends `done` after `goneScans` empty scans. While the flag is set the poller hand-back is skipped. A game whose process is not under the install folder still ends the watch silently at the start window, with no frame at all. A watch that sent `launching` or `playing` still hands back to the poller (`watch--posix-poller-hand-back` is unchanged). The `watch--posix-already-running-at-play` golden was amended in place (`launch_watch/deltas.json` records it) and the outside-the-folder variant is `an_already_running_game_outside_the_install_folder_ends_silently`. Commits: 2f59be35a (golden, RED), 2cb5069f3 (`run_posix`), 1b623b357 (the variant test and this resolution). The pending-to-completed rename itself landed inside the concurrent Phase 94 commit 44da86af6, which swept the shared index.

**Owed live check (research assumption A2, not gated here):** on a Mac, start a Steam game from Steam, then press Play in GameLib. The card should show Playing once (the poller is assumed not to send its own `playing` for a game it reported before Play; if it does, the card gets a harmless second `playing`), Stop should end the game, and the card should return to Play.
