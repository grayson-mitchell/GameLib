---
created: 2026-11-29T21:00:00.000Z
title: "The legendary progress parser keeps the first ETA and first downloaded figure it sees until an update goes out"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:402-415 (if (progress.eta === ''), if (progress.bytes === ''))
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (on_chunk, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--eta-first-wins.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--two-reports-one-chunk.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). `eta` and `bytes` are filled once and not touched until
an update resets them, and each regex takes the FIRST match in a chunk. With two reports in one chunk only one update
is sent and the first report's values are used (`progress--boundary--two-reports-one-chunk`); when the speeds arrive a
report later than the ETA, the update carries the older ETA.

## Solution

Not part of the port. If the lag matters on screen, take the last match of each field in a chunk and let a later
`Downloaded` or `ETA` replace the pending one. Changes the goldens.

## Resolution 2026-12-10

Fixed in 0d52daf18a (91.2-17, D-48 A). The last ETA and Downloaded match wins; delta key legendary-progress-last-match-wins.
