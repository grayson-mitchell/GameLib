---
created: 2026-12-23T00:00:00.000Z
title: "Two moves or uninstalls of one game can run side by side in the shell"
area: shell
files:
  - src-tauri/src/move_native.rs
  - src-tauri/src/uninstall_native.rs
  - src-tauri/crates/gamelib-launch/src/move_install.rs
severity: minor
platform: any
ready: code
---

## Problem

98.2 review IN-01. Neither `move_native.rs` nor `uninstall_native.rs` keeps a per-game in-flight set; only the renderer
stops a second operation on the same game. A second move of the same game to the same folder passes the CR-01 check as
that game's own unfinished move, so it runs beside the first. Two copies of one tree, or a move beside an uninstall,
can corrupt the install. Previously in `deferred-items.md` (`7d97f25aa8`) only.

## Solution

Keep one in-flight set keyed by game (app name plus runner) in the shell, shared by move and uninstall. Refuse a
second operation on a key already in it, and release the key when the operation ends, on every path. Hold the existing
`app-move` registrant as now. Add a test that starts two moves of one game and expects the second to be refused.
