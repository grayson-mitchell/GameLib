---
created: 2026-11-29T21:00:00.000Z
title: "The legendary progress percent is built from the manifest size rounded to MiB and is not clamped, so it can pass 100"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:441-455 (Math.round of the total to two decimals, then percent from the cache share)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (on_chunk, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--percent-over-100.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--no-download-size-line.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). The percent is
`round((downloaded + (total - currentDownloadSize)) / total * 10000) / 100` with `total` the manifest `download_size` in
bytes rounded to MiB with two decimals. The cache share is the whole total when no `Download size:` line was seen, and
nothing clamps the result, so a run can report 144.3 percent (`progress--boundary--percent-over-100`).

## Solution

Not part of the port. Clamp to 100 where the renderer shows it, or say in the progress type that the value can exceed
100. Record the change as a delta on the golden.

## Resolution 2026-12-10

Fixed in 41541637df (91.2-17, D-48 A). The percent is built from the exact manifest byte total and clamped to 100; delta key legendary-progress-percent-is-exact-and-clamped.
