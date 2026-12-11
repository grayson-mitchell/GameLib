---
created: 2026-12-11T09:30:00.000Z
title: "Phase 99 live check: an Epic move whose old folder holds another store's install keeps that folder"
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs:442 (the refusal line `Left the old install folder in place`)
  - .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-23-SUMMARY.md (the knownInstalls guard)
severity: medium
platform: any
ready: live-gate
---

## Problem

Carried from 91.2-23 by the 91.2-26 gate (2026-12-11). 91.2-23's old-folder delete guard (`knownInstalls`: a move refuses to
delete an old folder that holds another store's install) is proven only by replay with a scripted mover. The 91 gate moves only
named titles into an empty folder, so it never exercised the guard live, and it MUST NOT touch unnamed titles.

## Live check (Phase 99)

With a GOG (or other store) title installed inside a folder, move an Epic title whose old install folder contains it, and
confirm the GOG install is still there and launches, with `Left the old install folder in place: <category>` in `gamelib.log`.
