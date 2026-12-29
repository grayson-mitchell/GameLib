---
phase: quick-261229-txd
plan: 01
type: execute
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/steam_scripts.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/session/
  - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src/frontend/screens/Settings/sections/GamesSettings/
---

# Run a Steam game's scripts when GameLib launches it

Todo `2026-12-25-scripts-card-shown-for-steam-games-but-scripts-never-run.md`. Operator, 2026-12-27: show the card and run the scripts
when GameLib launches the Steam game itself; hide the card when Steam is handed the launch; decide by who launches, not by the OS.

1. One script runner for Steam games, over the launch funnel's own script step.
2. Before script right before the launch; one that cannot be started ends the launch, as in the funnel. One after script per run, when
   the game is over, stopped, or did not start.
3. Hooks in the bridge (head, session end, deadline, Stop, crash pick-up) and in the Mac-native launch without Steam (exit and follow).
4. Gate the Scripts card. Saved paths are kept.

Verify: tests of `gamelib-launch`, `gamelib-steambridge`, `gamelib-steamlaunch` and `gamelib-shell`, clippy, rustfmt, the two meta tests
that read the shell's source, the Settings tests, tsc, eslint, and `npx prettier --check` on the four `GamesSettings` files.
