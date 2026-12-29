---
created: 2026-12-29T04:00:00.000Z
title: "The reasons a Steam shortcut could not be removed are collected but never logged"
area: shortcuts
files:
  - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs (`steam_remove`, the `errors` list)
  - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts (the row that points at the log)
severity: minor
platform: any
ready: code
---

## Problem

`steam_remove` collects a message for every `shortcuts.vdf` that is corrupted or cannot be read or written, then uses the list only to
choose between the success notice and the "could not be removed" notice. The messages themselves are dropped.

Since 100-23 the Install tab's Steam row fails when the removal answers `false`, and its text sends the user to the log for details.
For these causes the log has none. The case where a same-titled entry is left in place is logged already.

Found by reading the code on 2026-12-29 while reviewing 100-23; not reproduced in the app. The dropped messages are older than that plan.

## Solution

Pass each collected message to `ctx.note` before raising the notice, and assert it in the crate's tests for a corrupted file and for a failed
write. Check whether `steam_add` has the same gap: it shows its messages in a dialog, but may not log them.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `f4ba6c89cd`; `steam_add` had the same gap and logs its reasons now too.
