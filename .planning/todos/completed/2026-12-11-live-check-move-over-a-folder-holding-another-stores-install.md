---
created: 2026-12-11T08:20:00.000Z
title: 'Live check: an Epic title with an installed DLC can still be moved'
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs (`holds_another_install`, `SOURCE_HOLDS_INSTALL`)
  - .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-23-SUMMARY.md (the knownInstalls guard)
severity: medium
platform: any
ready: blocked
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

91.2-23's old-folder guard (`knownInstalls`: a move refuses an old folder that holds another store's install) was proven only by
replay. Phase 99 checked the refusal live on macOS and it passed (99-UAT #11, 2026-12-25): an Epic title with a GOG title inside
its folder was refused with "its install folder holds another game's install", log `nested-known-install`, both installs stayed
and started.

## What is open

The other half: moving an Epic title with an installed DLC must **not** be refused (99-UAT #12, not run). Needs: an installed
Epic game that has a DLC; none was installed on the Mac.

The same move checks the fix of quick 261230-t3y (3c3ec1c4f7). Restart the app first. After the move:

- [ ] the move is not refused, and the game starts
- [ ] the old folder is gone
- [ ] in legendary's `installed.json`, the game and the DLC both have the new `install_path`
