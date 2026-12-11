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

## Resolution 2026-12-11

Fixed in da364f7269 (91.2-22, D-48 B): `update` holds a guard from the `updating` message to every exit that sends `done` once (an unreadable install info or settings, a failed run, a dropped future), and the op still answers the error as before; an update refused by 91.2-30's claim sends no status. Delta key legendary-update-always-clears-updating; the new cases are synthetic Rust tests in `golden_flows_install.rs` (the TS rig never made the install info unreadable).
