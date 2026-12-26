---
created: 2026-12-27
title: A GOG game launch on Windows opens a console window, and closing it ends the launch with an error box
area: runners
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-proc/src/spec.rs
---

## Problem

99-UAT item 57 on 0.16.1 (Windows, 2026-12-27). Balrum (GOG `1769415595`), started from a `gamelib://` link and twice more from
GameLib, opened a console window (title under System32) beside the game. Quick 261225-wfx hid the console for every helper run but
left game launches (`execute_game`) as recorded, "because a console game needs its window"; gogdl is a console program, so its
window shows.

The operator closed that window twice instead of the game. Each time gogdl ended with `0xC000013A` (`-1073741510`, console closed),
GameLib killed Comet and logged `Error launching game`; after the link launch it showed an error box (`A link launch failed, showing
the error box`), read by the operator as "could not close game". Whether the game process itself ended was not checked. The operator:
the window should not be visible at all, as clutter and something to close by mistake.

## Solution

Start the store CLI of a game launch (gogdl, and check legendary and nile the same way) without a console window, while the game it
starts still gets its own console if it is a console program (a GUI child of a hidden-console parent is unaffected; a console child
needs `CREATE_NEW_CONSOLE` or its own window). Decide whether a console-closed exit (`0xC000013A`) should be an error box at all.
Test with Balrum and with one console game.
