---
created: 2026-12-22T00:00:00Z
title: A cancelled Steam install leaves no entry in the Downloads history
area: downloads
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
  - src-tauri/crates/gamelib-downloads/src/lib.rs
resolved: 2026-12-29
resolution: "Quick 261228-ue7. Live checks: 2026-12-29-live-checks-of-the-steam-uninstall-fixes.md"
---

## Problem

Phase 98.5 live gate, item 26, launch 9: cancelling Dinkum (1062520) with "Delete Files" at 09:01:39 logged `removed from download
manager` and `SteamCancelDelete`, with no `added to download manager finished` line. The cancelled GOG Alan Wake at 08:57:59 did
get one. The operator reports Dinkum is not listed on the Downloads page and nothing shows it was cancelled.

## Fix direction

Make the Steam cancel path record the same finished-as-cancelled entry the GOG path records, through the downloads crate's
history call, and cover it with a test next to the existing cancel tests.

Source: the `test: 26` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
