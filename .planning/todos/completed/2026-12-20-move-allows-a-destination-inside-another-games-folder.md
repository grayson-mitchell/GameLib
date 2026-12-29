---
created: 2026-12-20
title: Move allows a destination inside another game's install folder
area: library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs:464
---

## Problem

Found in the 92.3 verify-work run (92.3-HUMAN-UAT.md item 4). `move_on_unix` and
`move_on_windows` join the chosen folder with the game's folder name and copy there without
checking whether the chosen folder is, or lies inside, another game's install. The moved game
ends up nested in the other one. Found by reading the code; not run live.

Nothing is lost by the move itself. Uninstalling the outer game is then refused by the removal
guard, so the user has to remove or move the inner game first.

## Solution

Refuse a move whose destination lies inside another store's install, with a message naming it.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `43fb3cf954`: Epic, GOG and Amazon refuse such a move before anything is copied and name the other game. A folder inside a **sideloaded** game is not covered: GameLib knows only where its program is, which can be a shared folder. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
