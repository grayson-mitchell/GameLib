---
created: 2026-12-28
title: "The shell must refuse an optional content update while a bridge game is being moved"
area: steam
severity: minor
platform: any
ready: blocked
files:
  - src-tauri/crates/gamelib-steambridge/src/orchestrate/maintenance.rs (`game_running`, `run_update`, `update_flight`)
  - src-tauri/crates/gamelib-steambridge/src/orchestrate/install.rs (`busy_refusal`, "another operation is running for this game")
  - src-tauri/crates/gamelib-steambridge/src/flight.rs (`FlightKind`: install, update, verify, uninstall; no move)
  - src-tauri/crates/gamelib-app/src/move_game/steam.rs (`move_registered` refuses a bridge copy)
  - src-tauri/src/move_native.rs (`move_native_a_bridge_install_is_refused_before_steam_is_asked`)
---

## Problem

Switching an optional content DLC on or off queues an update that downloads or deletes files in the install folder. The Install tab greys
those switches during a move (100-25), but the shell itself refuses or joins that update only for a game that is running, being verified or
being uninstalled. It has no check for a move.

Nothing can reach the gap today: a bridge (CrossOver) copy is the only kind GameLib changes DLC on, and it cannot be moved.
`move_registered` answers "Move isn't available for bridge games yet" before Steam is asked, pinned by
`move_native_a_bridge_install_is_refused_before_steam_is_asked`.

The renderer's gate alone will not be enough once Move exists. A queued update can start on its own, after the game page is closed and
while the game is being moved.

Found while planning 100-25 (gap WR-09); not reproduced in the app.

## Solution

Blocked on Phase 101, which adds Move for bridge games and unblocks this. When it does, refuse or defer the update while that game moves,
at the same place as the other refusals (`run_update` beside `game_running`, or a move entry in the flight table), and add a test.
