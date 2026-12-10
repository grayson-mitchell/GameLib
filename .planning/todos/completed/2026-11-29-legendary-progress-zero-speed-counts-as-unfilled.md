---
created: 2026-11-29T21:00:00.000Z
title: "A legendary download or disk speed of 0 counts as unfilled and is re-read, then lost, on the next chunk"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:416-432 (if (!progress.downSpeed), if (!progress.diskSpeed))
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (unfilled, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--zero-speeds.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). The speeds are guarded with `!progress.downSpeed`, so a
speed of 0 is treated like an unset one: the next chunk re-reads it, and a chunk with no `Download` line overwrites it
with `undefined`. `Download 0.00` in one chunk and `Disk` in the next never emits (`progress--boundary--zero-speeds`);
in a single chunk a 0 speed is sent. A stalled download (0 MiB/s) is therefore the case where updates stop.

## Solution

Not part of the port. Compare against `undefined` rather than falsy, so a genuine 0 is kept until the update goes out.

## Resolution 2026-12-10

Fixed in 4ef616ebe8 (91.2-17, D-48 A). A speed of 0 is a value kept until the update goes out; delta key legendary-progress-zero-speed-is-a-value in golden/progress/deltas.json.
