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

## Resolution

Fixed in quick 261227-czv (`c45b88ac97`). Every store launch, and a sideloaded game's PowerShell wrapper, starts with `CREATE_NO_WINDOW` unless the
game's own program (`goggame-<id>.info`, legendary's `executable`, `fuel.json`, or an override) is a console program or a batch file.
`0xC000013A` on a game run now counts as a stop: no error box. `CREATE_NEW_CONSOLE` for the game alone was not possible, because the
store CLI starts it, not GameLib; `DETACHED_PROCESS` was measured and opens a window for the CLI's own second process.

Windows **passed live** 2026-12-27 on a dev build of `main`, started with no console as the installed app is: Balrum from GameLib, no console window
beside it, quit normally with no error box (operator). `gamelib.log`: launched 09:54:39, ended 09:54:50, no `Error launching game`.
