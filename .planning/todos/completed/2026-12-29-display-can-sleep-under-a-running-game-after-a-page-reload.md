---
created: 2026-12-29
title: "After a page reload the display can sleep while a game still runs"
area: launch
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/shell.rs
  - src-tauri/src/app_shell_native.rs
---

## Problem

The launch funnel holds one display-sleep block for all its games: the first game takes it (`run.rs`, "Prevent the display from sleeping, once per
context") and whichever game ends first gives it back (`release_display_sleep`). The page's own hold covers the other game, but a reloaded page first
calls `unlock`. So with two games running and a reload, ending one lets the display sleep under the other. A Steam game, which only the page holds, has
no hold after a reload until its next status change. Found by reading the code in quick 261229-c3g; it was so before that change.

## Solution

Hold per running game (a count, or one owner per game in the `wake_lock.rs` registry) and release at zero. Restore the page's hold after a reload from
the games that are running.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `85a13535ce`: one hold per running game, and a reloaded page is told which games still run. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
