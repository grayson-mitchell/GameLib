---
created: 2026-12-31
title: "Live checks of the Steam update rows: the percent on macOS, everything on Windows and Linux"
area: downloads
severity: minor
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-steampoll/src/client_updates.rs
  - src-tauri/crates/gamelib-steampoll/src/progress.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261231-gjo lists the updates Steam runs under "Managed by Steam" on the Downloads page. It passed on macOS, but the
percent was then changed (`2d036f28ab`) to count the content Steam reuses from the installed files, and that was only tested
against lines of Steam's log. Nothing was checked on Windows or Linux.

## Solution

Switching a game's beta branch in Steam and back makes two updates.

1. macOS: the percent is close to Steam's. It counts reused content as done from the start, so on a large update it may be
   ahead of Steam while Steam is still copying.
2. Windows and Linux: the row appears within about 10 s and its percent moves; a pause or quitting Steam removes it; a resume
   brings it back; at the end the row and the update badge go. On Linux the percent moves seldom.
