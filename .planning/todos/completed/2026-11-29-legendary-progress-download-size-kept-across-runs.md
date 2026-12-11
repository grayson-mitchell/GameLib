---
created: 2026-11-29T21:00:00.000Z
title: "The legendary progress parser computes a run's percent from the previous run's Download size when the new run prints none"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:379-396 (currentDownloadSize is assigned, never cleared)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (ProgressState::current_download_size, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--carry-over--download-size-kept.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). `currentDownloadSize` is set from the `Download size:`
line and never cleared. It exists so a cancelled and resumed download reads a correct percent (the resumed run prints a
smaller size), but a run that never prints the line (a different title on the same instance, an update with nothing to
download) computes its percent from the old value.

## Solution

Not part of the port. If a game instance can ever run two different jobs, clear the size when a job starts and keep it
only across a pause and resume of the same job.

## Resolution 2026-12-10

Fixed in 2d597b46ab (91.2-17, D-48 A). The download size survives only into the next run of the same action; delta key legendary-progress-download-size-only-across-a-resume.
