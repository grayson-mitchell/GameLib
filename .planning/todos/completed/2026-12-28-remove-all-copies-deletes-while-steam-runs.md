---
created: 2026-12-28
title: "Remove all copies deletes a Steam game's native copy itself while the Steam client runs"
area: steam
severity: minor
platform: any
ready: human
files:
  - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
---

## Problem

Since quick 261228-ue7 an ordinary uninstall on Windows and Linux is handed to the Steam client while it runs. "Remove all copies" still
deletes the native copy itself, so the open client can go on listing the game until it restarts. Found by reading the code.

## Solution

Decide first whether it matters: the action is for a game with more than one copy, mostly on macOS. If so, hand the native copy to Steam
by the same rule and delete only the other copies.

## Resolution

It matters: the button showed for every installed Steam game and deleted the Steam library's copy without Steam or a running check.
Done in quick task 261230-l5r. It is now "Remove all Steam installs": shown only with more than one install, the box names each one, a
running game refuses the whole removal, and the Steam library's copy goes the way Uninstall removes it.
