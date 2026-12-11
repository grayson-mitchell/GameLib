---
created: 2026-11-29T21:00:00.000Z
title: "A zero legendary manifest size sends a percent of Infinity, and an undefined size sends nothing"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:441-470 (the five-field emit rule over a divide by the total)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (on_chunk, take total as NaN for undefined)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--zero-total.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--undefined-total.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). A zero total with something downloaded divides by zero:
percent is `Infinity`, which counts as set, so the update is sent and `JSON.stringify` turns it into `null` on the wire.
An undefined total (`install()` passes `info.manifest?.download_size`) and 0 over 0 give NaN, so the percent is
undefined and no update is ever sent for the run.

## Solution

Not part of the port (`on_chunk` takes the total as an `f64` and NaN stands for undefined). When install passes a
total, guard a missing or zero size there and show an indeterminate progress instead of a silent run.

## Resolution 2026-12-10

Fixed in 4e7cc4c83c (91.2-17, D-48 A). A zero or unknown total sends updates with no percent; delta key legendary-progress-no-total-is-indeterminate.
