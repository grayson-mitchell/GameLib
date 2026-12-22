---
created: 2026-12-11T08:20:00.000Z
title: "Phase 99 live check: an Epic move whose old folder holds another store's install is refused"
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs (`holds_another_install`, `SOURCE_HOLDS_INSTALL`)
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

Since 98.2 (security audit T-98.2-40) such a move is refused before any file moves. With a GOG (or other store) title
installed inside a folder, try to move an Epic title whose old install folder contains it, and confirm the move is
refused with "its install folder holds another game's install", both installs are where they were and still launch, and
`gamelib.log` has `Refused to move the install folder: nested-known-install`. Also move an Epic title with an installed
DLC: it must not be refused.
