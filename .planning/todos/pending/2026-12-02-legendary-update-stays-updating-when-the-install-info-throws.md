---
created: 2026-12-02T04:20:00.000Z
title: "A legendary update whose install info cannot be read rejects after sending `updating`, so the renderer keeps showing the title as updating"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:493-556 (the done status is sent only after the run)
  - src-tauri/crates/gamelib-legendary/src/game/update.rs (update, copied as recorded)
severity: minor
platform: any
ready: code
---

## Problem

Found by 91-14 while porting `update`. `gameStatusUpdate` `updating` is sent first; `getInstallInfo` then throws (`Failed to parse install info for <app> with: ...`), the update rejects, and the `done` status, which is sent after the run, never goes out. Nothing in the golden covers it (the flows golden has no case with an unreadable install info), so the Rust op copies it from the source: its `Err` leaves the renderer at `updating`.

## Solution

Not part of the port. Send `done` (or an error status) from a `finally` path, and add a flows case with an install info that cannot be read.
