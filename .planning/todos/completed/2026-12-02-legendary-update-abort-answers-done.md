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

## Resolution 2026-12-11

Fixed in b51ed8f3d7 (91.2-22, D-48 B): `update` reads `res.abort` before `res.error`, as `install` does, and answers `abort` for a cancelled run (no `Failed to update` line); the renderer is still told `done`. A finished update now logs `Finished updating <app>`. The router needed the fix too: `LegendaryRouterGame.update()` collapsed Rust's `abort` to `done` until a67c72a227 (91.2-33, CR-30), which forwards it, so `downloadqueue.ts` now reads `abort` the same for both kinds. Delta keys legendary-update-abort-answers-abort and legendary-update-logs-its-end; the replay holds `flows--update--abort-ends-as-done` to `abort`, the golden is not edited.
