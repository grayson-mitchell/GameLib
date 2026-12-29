---
phase: quick-261229-ned
plan: 01
subsystem: wine
status: complete
tags: [wine, settings, tests]
---

# A second Winecfg press opens no second window

Commit `bacb32578b`.

- `call_tool` holds a per-game slot (`ToolsState::begin_winecfg`) while winecfg runs. The slot is freed on drop, so a failed or cancelled run
  cannot block the next press. It also holds when the settings dialog was closed and reopened, where the button has lost its state.
- The Tools button ignores a press while its call runs.
- Run EXE and the winecfg of another game are not held back, even when the two games share a prefix.

Both new tests failed before the fix. All `gamelib-wine` tests, the Tools tests, clippy, rustfmt, prettier and tsc pass. Not run in the app.
