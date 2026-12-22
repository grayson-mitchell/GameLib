---
created: 2026-12-23T00:00:00.000Z
title: "An Epic title with installed DLC keeps its old folder after a move, and the DLC record keeps the old path"
area: legendary
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-legendary
severity: medium
platform: any
ready: live-gate
---

## Problem

98.2 review follow-up (from `deferred-items.md`). Found by reading the code, not by running it, and it predates the
98.2 fix. After a move, an Epic title with an installed DLC keeps its old folder in the library, and the DLC record
keeps the old path. Legendary installs a DLC into the base game's folder and records it separately; the 98.2 source
check exempts those DLC records for that reason, so the move itself proceeds.

## Solution

First confirm it live with an Epic game that has DLC (move it, then read the library entry and the DLC record). If it
holds, update both records on a successful move. Keep the DLC exemption in the source check. Add a legendary golden
for a move of a title with DLC.
