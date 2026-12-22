---
created: 2026-12-23T00:00:00.000Z
title: "Moving a game with an unfinished move to a different folder drops the first attempt's record"
area: library
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/src/move_native.rs
severity: medium
platform: any
ready: code
---

## Problem

98.2 review follow-up (from `deferred-items.md`). A game with an unfinished move that is moved again to a different
folder gets its record in `<app folder>/moves-in-progress/` replaced. What the first attempt left in the first
destination is then no longer tracked: the files stay on disk with nothing pointing at them. Moving into that leftover
folder later is refused, because it holds an unrecorded folder, until the user removes it by hand.

## Solution

Decide the rule: either keep one record per destination so both leftovers stay known, or refuse the second move until
the first is finished or cleared. Either way, surface the leftover to the user (a notice at the next boot or in the
game's settings) so they are not left with a hidden folder. Add a test for a second move to a different destination.
