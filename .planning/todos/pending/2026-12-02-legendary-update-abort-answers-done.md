---
created: 2026-12-02T04:20:00.000Z
title: "Cancelling a legendary update answers done and sends the done status, so the renderer reads an aborted update as a finished one"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:493-556 (update reads only res.error)
  - src-tauri/crates/gamelib-legendary/src/game/update.rs (update, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--update--abort-ends-as-done.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden (D-20 candidate 10), copied by 91-14. `update` looks only at `res.error`; an aborted run has `res.abort` and no error, so the update answers `{ status: 'done' }` and sends `gameStatusUpdate` `done` (install, by contrast, answers `abort`). The download queue cannot tell a cancelled update from a completed one.

## Solution

Not part of the port. Answer `abort` for an aborted update (the type already allows it for install) and let the queue treat it as it treats an aborted install. Update the abort golden in the same step.
