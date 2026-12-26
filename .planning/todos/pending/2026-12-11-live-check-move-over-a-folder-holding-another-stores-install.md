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
---

## Problem

91.2-23's old-folder guard (`knownInstalls`: a move refuses an old folder that holds another store's install) was proven only by
replay. Phase 99 checked the refusal live on macOS and it passed (99-UAT #11, 2026-12-25): an Epic title with a GOG title inside
its folder was refused with "its install folder holds another game's install", log `nested-known-install`, both installs stayed
and started.

## What is open

The other half: moving an Epic title with an installed DLC must **not** be refused (99-UAT #12, not run). Needs: an installed
Epic game that has a DLC; none was installed on the Mac.

The same move also shows whether the DLC record keeps the old path
(`2026-12-23-epic-dlc-record-keeps-the-old-path-after-a-move.md`), so run both at once.
