---
created: 2027-01-01
title: "Quitting GameLib during a move shows the notification \"Error Moving the Game\""
area: app-shell
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-app/src/move_game.rs
  - src-tauri/src/move_native.rs
---

## Problem

Seen on Windows in live check D1 (spike 100, `quit-move-windows-quit.jsonl`) with the GOG game Alan Wake. The user quits during a move and answers
Yes. GameLib closes in 512 ms and the game stays whole, but Windows shows the notification "Alan Wake: Error Moving the Game", and `gamelib.log` has
`Error while moving 1207659037 to ...: gog_move_install:shutdown`. Nothing went wrong: the user chose to stop the move, and "Finish move" is offered
at the next start. No error was seen in GameLib's own window, although the code sends one there too.

The store's op answers `Err("<op>:shutdown")` when the app exits. `run_op` turns every `Err` into `MoveEnd::Failed`, which notifies, logs an error and
opens the error box. Epic and Amazon answer the same way (`gamelib-legendary`, `gamelib-nile`), so they are likely the same on every system.

## Solution

Let a move that ended because the app is exiting be `MoveEnd::Aborted`: no notification and no box, and one info line in the log. Decide it by the
shutdown token, not by the error's text. A move that failed before the quit must still say so. Then run D1 again.

## Fixed 2027-01-01

A store's move that fails while GameLib is exiting is now `MoveEnd::Aborted`: no notification, no error box, and one info line, "The move was stopped
because GameLib is closing (...)". `MovePorts::exiting` reads the shutdown token. A first try went by the text `<op>:shutdown` and was not enough: in
`quit-move-windows-fix-1-incomplete.jsonl` the exit ended robocopy first, and the move answered "robocopy exited with code null". The test covers
both answers, for GOG, Epic and Amazon. D1 then passed on Windows (`quit-move-windows-quit-fixed.jsonl`), by Windows' own list of notifications.
