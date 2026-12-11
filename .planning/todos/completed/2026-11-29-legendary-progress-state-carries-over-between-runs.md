---
created: 2026-11-29T21:00:00.000Z
title: "The legendary progress parser keeps its pending fields across runs, so a new run's first update can carry the last run's ETA and bytes"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:379-487 (tmpProgress lives on the game instance, reset only by an emit)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (ProgressState, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--carry-over--eta-persists.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20: kept as recorded, copied into `ProgressState` by 91-11). `tmpProgress`
holds the five pending fields on the game instance and only an emit resets them. Stopping a run after the ETA chunk
leaves `eta` set; the next run's first emit carries the old ETA (`progress--carry-over--eta-persists`: 0 emits in run 1,
8 in run 2, the first with the old ETA). The same goes for `bytes`: first match wins until the next emit.

## Solution

Not part of the port. Decide whether a run start (install, update, resume) should hand the parser a fresh
`ProgressState` and keep only what must survive a pause. If so, change it in one deliberate step that updates the
carry-over goldens.

## Resolution 2026-12-10

Fixed in 02f37c5657 (91.2-17, D-48 A). A run start hands the app a fresh parser state; delta key legendary-progress-fresh-state-per-run.
