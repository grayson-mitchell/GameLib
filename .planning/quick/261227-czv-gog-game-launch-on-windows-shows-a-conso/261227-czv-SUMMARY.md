---
phase: quick-261227-czv
plan: 01
subsystem: launch
tags: [windows, gog, epic, amazon, sideload, console]
status: complete
commits: 1
---

# Quick 261227-czv: no console window beside a game launch on Windows

`c45b88ac97`. Todo `2026-12-27-gog-game-launch-shows-a-console-window-on-windows.md` (99-UAT item 57).

- A game launch through gogdl, legendary or nile, and a sideloaded game's PowerShell wrapper, starts without a console window.
- A game that is itself a console program (PE subsystem 3) or a batch file keeps the window, because it is the game's own.
- A game run that ends with `0xC000013A` (console window closed) counts as stopped: no `Error launching game`, no error box.

## Measured on Windows, 2026-12-27, bundled x64 gogdl, a probe game

| start of the CLI                 | GUI game                     | console game     |
| -------------------------------- | ---------------------------- | ---------------- |
| new console (as before)          | console window               | has its window   |
| `CREATE_NO_WINDOW`               | no window                    | no window at all |
| `DETACHED_PROCESS`, no PowerShell | console window (CLI's child) | has its window   |

Hence the check of the game's program. After the fix, through the real `call_runner` and gogdl from a parent with no console: GUI game
no window, console game its window, each with and without PowerShell.

## Checks

- `cargo test` for gamelib-proc, -launch, -gog, -nile, -legendary, -sideload, -steamlaunch on Windows: all pass (`-j 4`; the default
  job count ran rustc out of memory). `cargo check --workspace --all-targets` passes. clippy on the same crates: nothing new.
- Shell crate: 2095 pass on Windows. Not run: macOS and Linux (CI).

## Known limits

- A store game whose program cannot be read (missing `goggame` file, say) is taken for a GUI program.
- A GUI launcher that starts a console game is unaffected: Windows gives that game its own window.

## Live check

- Windows: **passed live** 2026-12-27 on a dev build of `main`, started with no console as the installed app is: Balrum from GameLib, no console window
  beside it, quit normally with no error box (operator). `gamelib.log`: launched 09:54:39, ended 09:54:50, no `Error launching game`.
- Not checked live with a real game: a console game, Epic, Amazon and sideload (tests and the probe game only).
