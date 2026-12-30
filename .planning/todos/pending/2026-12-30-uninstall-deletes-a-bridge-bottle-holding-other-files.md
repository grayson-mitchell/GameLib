---
created: 2026-12-30
title: "Uninstall deletes a game's bridge bottle without warning when it holds more than the game"
area: steam
severity: medium
platform: macos
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs
  - src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs
---

## Problem

Uninstalling a bridge game removes its own `GameLibSteamBridge-<appid>` bottle. The safety guard refuses when another install that
GameLib knows about sits inside, but a modded copy the user made there and never added to GameLib is deleted with the bottle, with no
specific warning. Adding the copy only to Steam does not protect it. Saves that exist only in the bottle go too. Found by reading the
code (quick 261230-l5r), not reproduced.

## Solution

Before the bottle is deleted, look for content beyond the game GameLib installed (another folder under `steamapps/common`, a game folder
elsewhere on `drive_c`) and warn in the uninstall confirmation, naming what was found. Offer to keep the bottle. An unreadable bottle
warns too. "Remove all Steam installs" should use the same check.
