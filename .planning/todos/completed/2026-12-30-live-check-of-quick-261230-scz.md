---
created: 2026-12-30T00:00:00.000Z
title: "Live check: rsync's partial temp file after an interrupted move"
area: library
files:
  - src-tauri/crates/gamelib-launch/src/move_partial.rs
  - src-tauri/crates/gamelib-launch/src/move_install.rs
severity: minor
platform: macos
ready: live-gate
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick `261230-scz` makes Finish move remove, and Delete leftover not put back, the hidden temp file a killed rsync leaves
(seen live 2026-12-30: `.TTS_FR.bank.uT0C335rLC`, 216 MB, left in Caravan SandWitch after Finish move). Tests pass over the
real system rsync; the rebuilt app has not been checked.

## Solution

With a build that has the fix, and a game of a few GB:

1. Start a move to another disk, end it midway, and confirm with `find <destination> -name '.*.??????????'` that a temp file is
   there. Without one the check proves nothing. Finish move: the temp file is gone and every file is there.
2. The same again, then Delete leftover: the temp file is not in the install folder and every file is there.

Close this todo when both pass.
