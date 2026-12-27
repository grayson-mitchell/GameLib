---
created: 2026-12-22T00:00:00Z
title: A download or update notification's first line is a number instead of the game's name
area: downloads
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-downloads/src/notify.rs
resolved: '2026-12-27, quick 261227-hqe: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

Phase 98.5 live gate, item 30, launch 9: the operator saw update notifications whose first line was a number (like 09304223)
with the message under it. `gamelib-downloads/src/notify.rs` falls back to the app name when the live title and the queued title
are both empty, so the title lookup probably came back empty. Not traced further.

## Fix direction

Log which lookup returned empty (live title, queued title) for one affected store, fix the lookup that should have found it, and
make the fallback a plain "a game" style text rather than a raw app id.

Source: the `test: 30` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
