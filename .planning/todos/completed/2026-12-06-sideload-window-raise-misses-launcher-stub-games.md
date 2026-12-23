---
created: 2026-12-06T10:50:00.000Z
title: "The sideload window raise matches by exe name and misses games started by a launcher stub"
area: launch
files:
  - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
  - src-tauri/crates/gamelib-sideload/src/launch/steps.rs
  - src-tauri/crates/gamelib-launch/src/raise.rs
severity: minor
platform: macos
ready: live-gate
found_by: "debug session gamelib-window-stays-in-front (resolved, fix 481eab37b), 2026-12-06"
---

## Problem

The sideload Wine launch raises the game window with `processNames: [basename(executable)]`
(`storeManagerCommon/games.ts:210`). When the configured exe is a launcher stub, the window belongs to a child process
with a different name. For example, an Unreal title's `Game.exe` starts `Game-Win64-Shipping.exe`. The raise then
finds no window and the game stays behind GameLib.

Runner launches (Epic, GOG and Amazon) no longer have this weakness: `481eab37b` added `start_install_raise`, which
matches any `.exe` process whose command line is under the install folder and re-lists processes on every attempt. Its
Caravan SandWitch live check raised `CaravanSandWitch-Win64-Shipping.exe`. The sideload raise itself has never been
live-verified (quick 261024-g3m checked only the bridge route).

## Idea

Move the sideload launch onto the install-folder raise: use the folder containing the sideload executable as the
install root, and drop the exe-name match. Then live-check a sideloaded Windows game on CrossOver, ideally one with a
launcher stub, and confirm its window comes to the front. Games started by a bare basename (spike 068 S4) still cannot
be matched.

## Status (2026-12-24)

The code landed in quick 261224-854 (`4b22b20533`): the sideload launch uses the install-folder raise, and the raise also
matches `C:` command lines for games inside a bottle.

**Live check passed 2026-12-24.** Colony Ship (`ColonyShipGame.exe`, an Unreal stub) was sideloaded on CrossOver and its window
came to the front. The general log has `raised (ColonyShipGame-Win64-Shipping.exe pid=97698)`: the stub's child, which the old
exe-name match would have missed. GameLib minimising on Play was the `minimizeOnLaunch` setting, not this change.
