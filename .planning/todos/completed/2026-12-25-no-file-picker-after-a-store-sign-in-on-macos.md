---
created: 2026-12-25
title: After a store sign-in on macOS no file or folder window opens until GameLib is restarted
area: login
severity: major
platform: macos
ready: live-gate
files:
  - src-tauri/src/login_window/humble_open.rs
  - src-tauri/src/login_window/sheet.rs
  - src-tauri/src/dialogs.rs
---

## Problem

Seen on the installed 0.16.0 in the Mac sitting of 99-20 (2026-12-25), twice, with a control:

1. Sign in to GOG and Amazon, then "Move…" on a game and Yes: a quiet beep, no folder window. Four tries, the same each time.
2. Restart GameLib, do not sign in: the folder window opens and the move works.
3. Sign in to GOG, then "Move…" and Yes: the beep again, no window.

There is no error and nothing in `gamelib.log`. Everything that goes through `openDialog` is open to it (install folder, Set folder,
custom Wine, sideload), until a restart. Not tried after a Humble or Epic sign-in, or on 0.15.6; the code is older than 0.16.0.

## Cause

Known: macOS created the folder windows (the panel service logged them, and the window list held them, not on screen), and the
two finished sign-in windows were still in the window list, hidden.

Read from the code, not yet proved by a fix: `rpc_humble_login_close`, which every successful sign-in ends with, calls
`window.close()` without `endSheet:`. The `Destroyed` hook then calls `dismiss_login_window_sheet`, but by then the login window no
longer resolves by its label, so that function takes its "already gone" arm and `endSheet:` is never called. The main window
keeps the closed sign-in window as its sheet, and AppKit queues every later sheet behind it. `rfd` shows the folder window as a
sheet of the main window. The cancel route (`request_login_sheet_cancel`) dismisses first and then closes.

## Fix

In `rpc_humble_login_close`, call `dismiss_login_window_sheet` before `window.close()`, as the cancel route does. Check both
kinds of window (the managed one and the GOG/Epic pristine one) and that the call does not wait on the main thread from the main
thread. Live check on macOS: sign in, then open a folder window, for GOG, Epic, Amazon and Humble; and cancel a sign-in, then the same.

## Fixed in code (quick 261225-wfx, `b6c44f806d`)

The close now ends the sheet first, for both kinds of window; a source test pins the order. **GOG passed live**
on the Mac (development build, 2026-12-25): signed out, signed in, then Move… opened the folder window without a restart. Epic uses the same kind
of window.

## Closed 2026-12-30

The operator ran the three remaining checks on the installed 0.16.1 and all passed: after a cancelled sign-in, after an Amazon
sign-in and after a Humble sign-in, Move… opened the folder window without a restart. Epic was not run on its own; it uses the
same kind of window as GOG, which passed on 2026-12-25.
