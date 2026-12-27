---
created: 2026-12-18T00:00:00.000Z
title: 'Upgrade from 0.15.6 resumed a hand-paused download on macOS (99-UAT #6): accept it or not'
area: downloads
files:
  - src-tauri/crates/gamelib-downloads/src/finished.rs
  - src-tauri/crates/gamelib-downloads/src/store.rs
  - src-tauri/crates/gamelib-downloads/src/actor.rs
severity: medium
platform: macos
ready: human
---

## Problem

Phase 93 download-queue live check 4 (D-13), "the finished list survives an upgrade", was moved to Phase 99 and run with the
install of 0.16.0 over 0.15.6.

## What passed, and is closed

- macOS: the 61 Completed entries and the waiting download are the same (99-UAT #6).
- Windows: all 32 Completed entries came over (99-UAT #24).
- Linux: Completed and the paused download are unchanged (99-UAT #63).
- The same lists over the update 0.16.0 to 0.16.1: 99-UAT #15, #55, #93.

## What is open

99-UAT #6 is an `issue`: on macOS the first start of 0.16.0 resumed a GOG download that had been paused by hand on 0.15.6.
0.15.6 does not store a pause, so 0.16.0 could not know of it. A pause made on 0.16.0 is kept. Nothing was lost. Windows did the
same (99-UAT #24, scored pass as already known).

The item is marked `must pass`. 99-21 put it to the operator together with the question to publish, recommending acceptance; the
recorded answer is "done" (`99-RELEASE.md`, `## 0.16.0 published`). Needs: the operator says it is accepted, and this todo moves
to `completed/`. There is nothing to change in the code: 0.15.6 is already out.

Closed 2026-12-27: the operator accepted 99-UAT #6. Nothing to change in the code.
