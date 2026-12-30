---
created: 2026-12-30
title: After a restart GameLib does not see a running game that was handed over to another process
area: steam
severity: minor
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
---

## Problem

Seen live on macOS on 2026-12-30 with Stellaris (281990), "Launch without Steam" on. The Paradox Launcher was open and
followed from 21:37:21. The dev build restarted at 21:45 (a merge changed the source). The new run logged
`launch re-adoption: 0 adopted, 0 removed, 0 owed scripts, 0 skipped`, and the game page showed Play although the launcher
stayed open until 22:04.

By the code, re-adoption works from a launch record that names the process GameLib started. Here that process (`dowser`)
had ended after half a second, and the follow that took over leaves no record. A game started through Steam is watched
without such a record too, so it should be lost in the same way; that was not tested.

In daily use this needs a GameLib that crashed, was force quit, or was closed while the game stayed open. Until the game
ends there is no Playing and no Stop, and Play can start it a second time.

## Solution

Leave a small record for a followed or watched game (app id, start time, and the pids with their start stamps), and at boot
start the follow again when one of those processes is proven to be the same one. A record must never be enough to signal a
process, as `readopt.rs` already says.

**Built in quick 261231-fqv (2026-12-31).** A watched or followed game leaves a `.followed` record (app id, pids with start
stamps, no path), and the boot step follows it again when a recorded process is proven. A game launched without Steam that
was never handed over was lost too, because it had no launch record at all; the same record covers it. Only the live check is
left.

**Live check** (macOS, a restarted `pnpm tauri:dev`):

1. Stellaris with "Launch without Steam" on, launcher left open. Force quit GameLib and start it again: Playing. Close the
   launcher: Play.
2. A Mac game started through Steam: force quit GameLib and start it again: Playing. Stop ends the game.
3. Stellaris through Steam with only its launcher open: Playing after the restart, then Play once it is closed.
4. An ordinary game with "Launch without Steam" on: Playing after the restart, and Play when it is quit.
5. Close a game while GameLib is closed, then start GameLib: Play, with no flicker of Playing.
