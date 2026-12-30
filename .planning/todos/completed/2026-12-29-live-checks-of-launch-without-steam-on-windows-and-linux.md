---
created: 2026-12-29
title: "Live checks of Launch without Steam on Windows and Linux"
area: steam-launch
severity: medium
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/installed.rs
  - src-tauri/crates/gamelib-steamlaunch/src/elf.rs
  - src-tauri/crates/gamelib-steamlaunch/src/proton.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Launch without Steam on Windows and Linux (quick 261229-vij) has been tested with stand-ins only, on a Mac. No game has been started on
either system.

## Checks

1. Windows, a game without Steam DRM, Steam fully closed: turn the toggle on in the game's settings (Run), press Play. Expect: the game
   starts, Steam stays closed, GameLib shows it as playing.
2. Windows: Stop ends it. Start it again and quit it in the game. Expect: GameLib sees it end.
3. Windows, a game that must run as administrator. Expect: Play goes through Steam, with no "Could not launch" notice.
4. Linux, a native game: the same as 1 and 2. If it closes at once, note the library it misses.
5. Linux, a Windows game that has run through Steam, Steam fully closed: the same as 1 and 2. Expect: the saves made through Steam are
   there, no process of the game is left after Stop (`ps`), and the end shows within a few seconds of quitting.
6. The same with the game in a second Steam library, and with Proton in the first.
7. After 5, play that game through Steam once. Expect: it starts as before, with no first-time setup that keeps coming back.
8. Linux, a Windows game never run through Steam. Expect: no Steam card. Run it once through Steam: the toggle is there.
9. On each system, a game with Steam DRM. Expect: the toggle is disabled, with its reason behind the (i).
10. On each system, a game that uses the Steam API and closes without Steam. Expect: the offer to play with Steam comes up. Write down the
    milliseconds in the log line "the launch process exited"; on Linux Proton's own start and end count towards the 15 seconds, so note
    any game that closed at once and got no offer.
11. On each system, a game that restarts itself through Steam. Expect: GameLib says that Steam started it and turns the setting off.
12. On each system, a before and an after script. Expect: each runs once.
13. The settings page of a game on each system. Expect: never an empty Steam card.
14. macOS: a Mac game and a bridge game. Expect: both still start without Steam, as before.
15. Linux, a game with a Linux build, "Force the use of a specific Steam Play compatibility tool" on and started once through Steam. Expect:
    GameLib starts the Windows build with the saves made through Steam. Look in its `appmanifest_<appid>.acf` for
    `platform_override_source`: GameLib relies on that key, and it has not been seen on a real install here.
16. Linux, a native game started by a script: start it once without Steam, turn the network off for one more Play. Expect: it still starts.
