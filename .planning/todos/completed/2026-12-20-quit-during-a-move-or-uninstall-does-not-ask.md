---
created: 2026-12-20T09:00:00.000Z
title: "Quitting during a move or uninstall ends it without asking"
area: shell
files:
  - src/backend/quitHandler.ts
  - src-tauri/src/move_native.rs
  - src-tauri/src/uninstall_native.rs
severity: medium
platform: any
ready: code
resolved: 2026-12-29
resolution: "Quick 261229-c3g. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

98.2 review WR-03. The quit dialog asks about the lock file, the download queue, bridge hosting and running games. A move
or uninstall in progress is none of these. On quit the shutdown token cancels the rsync or robocopy run, so
`rsync --remove-source-files` leaves the install split between two folders while the library records the old one. There
is no warning and no message at the next start. The behaviour is the same as before the Rust port.

## Solution

The Rust shell holds the `app-move` and uninstall registrants, so it knows one is running. Either let the quit dialog ask
about it, or at the next boot offer to finish a move that has a record in `<app folder>/moves-in-progress/` (98.2 review
CR-01). Running the same move again already goes on into what it left, except on the `mv -f` fallback.
