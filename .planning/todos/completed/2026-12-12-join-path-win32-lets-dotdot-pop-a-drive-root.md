---
created: 2026-12-12T00:00:00.000Z
title: "join_path(true, ..) lets `..` pop a drive root and silently answers a relative path (91 review WR-01)"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (join_path, :229-284)
  - src-tauri/crates/gamelib-launch/src/move_install.rs (destination_of feeds the Windows move)
  - .planning/phases/91-epic-legendary-runner/91-REVIEW.md (WR-01)
severity: medium
platform: any
ready: code
---

## Problem

Found by the Phase 91 round-3 code review (2026-12-12, WR-01). Plan 91-23 taught `join_path` to keep a UNC root, so that
`\\server\share\..` cannot collapse into a path on the current drive. A drive root is the same class and was not handled. For
`C:\Games` the segments are `["C:", "Games", ..]`: a `..` pops `"C:"` as if it were a folder, and `absolute` is false for a
drive path because it only tests a leading separator. Once the stack is empty, the next `..` is kept and the result is
relative. The reviewer compiled the function alone and ran it:

- `join_path(true, "C:\\", "..")` gives `.` (`path.win32.join` gives `C:\`)
- `join_path(true, "C:\\a", "..\\..\\x")` gives `x` (win32 gives `C:\x`)
- `join_path(true, "C:\\a\\..\\..", "x")` gives `x` (win32 gives `C:\x`)

A relative result is resolved against the process's working directory, with no error. `destination_of` joins the user's chosen
folder to the install's folder name, and the Windows move feeds that to robocopy, to the library record and to
`legendary move --skip-move`. `join_path` also builds the runner binary path from a configured directory. A `..` in either is
unlikely, which bounds the blast radius.

## Fix

Treat a drive spec as a root, as the UNC branch does. Strip a leading `X:` (and a following separator) into a `drive_root`, set
`absolute` from it, stop `..` at it, and prepend it at the end (`{drive}\{joined}` when the root was followed by a separator,
`{drive}{joined}` when not, matching `path.win32.join` for drive-relative input). Add the three cases above, plus a
drive-relative `C:a` case, to the `join_path` unit tests with literal expected strings. Note 91 review IN-03: `golden_move`'s
win32 rewrite computes its expectation with `join_path` itself, so it cannot catch this; the literal unit tests must.

`join_path` is a pure function, so the fix and its tests run on any OS.

## Resolution (2026-12-23, quick 261223-mnh)

`join_path` keeps a leading `X:` as a root, drive-relative paths included. The unit tests hold literal strings that match Node's `path.win32.join`.
