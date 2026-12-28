---
created: 2026-12-25
title: Play on a Steam game that Steam first updates ends as "not running" after the start window
area: steam
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
resolved: '2026-12-27, quick 261227-hqg: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Operator decision (2026-12-27)

For now, end the launch with a notice that Steam is updating the game and to press Play when it finishes. No progress display yet.

## Problem

Seen 2026-12-25 on Windows (dev build of `main`). Play on All Will Fall (appId 2706020) at 18:58:35: Steam started a 1 GB update of the
game first. GameLib's start window ran out at 19:00:05 (`no process within start window`, `not detected running; ending Launching`),
so the button went back to Play while Steam was still downloading. The operator pressed Play again after the update; that launch was
found at 19:01:06 and its end at 19:03:10. This is the start window working as designed, but the user is not told why the launch ended
and has to press Play again.

## Solution

Decide how GameLib handles a launch that Steam holds for an update. Options: while the app's ACF shows an update in progress
(`StateFlags`, bytes to download) keep the launch as "Steam is updating" with progress and extend the window until the update ends;
or end the launch with a notice saying Steam is updating the game and to press Play when it finishes. Also check that the Downloads
view shows Steam's own update. Measure what the ACF shows during such an update before choosing.
