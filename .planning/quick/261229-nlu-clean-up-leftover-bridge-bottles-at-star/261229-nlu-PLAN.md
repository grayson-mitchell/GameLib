---
phase: quick-261229-nlu
plan: 01
type: execute
files_modified:
  - src-tauri/crates/gamelib-steambridge/src/bottle/settle.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/main.rs
---

# Clean up a crashed session's bridge bottles at startup

Todo: `2026-11-21-ts-launched-games-die-on-gamelib-sigkill-unix.md`.

Operator decision, 2026-12-29: a crash or Force Quit keeps a bridged game open; GameLib cleans up at its next start.
A graceful quit still stops the game.

1. `settle::schedule_boot_sweep`: one idle-only settle, no delay, for each `GameLibSteamBridge-<digits>` directory.
2. Queue it from setup right after the bottle context is installed, before anything can launch a game.
3. Amend D-07 in `96-CONTEXT.md`.

Verify: tests of `gamelib-steambridge` and `gamelib-shell`, clippy, rustfmt, and the two meta tests that read the shell's source.
No prettier check: every other path written is under `.planning`, which prettier ignores.
