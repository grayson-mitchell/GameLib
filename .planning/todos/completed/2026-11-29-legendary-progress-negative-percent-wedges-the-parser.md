---
created: 2026-11-29T21:00:00.000Z
title: "A negative legendary progress percent is dropped, and with first-match-wins fields the parser can then never emit again"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:441-455 (newPercent >= 0 ? newPercent : undefined)
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs (on_chunk, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/progress--boundary--negative-percent.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 91-07 progress golden (D-20, copied by 91-11). When `Download size:` is above the manifest total the
percent is negative and becomes `undefined`, so nothing is sent. The other fields (`bytes`, `eta`, the speeds) keep
their FIRST match until an emit resets them, and an emit needs a percent. So `bytes` stays at the first `Downloaded:`
figure, the percent stays negative for as long as that first figure is small, and the parser can stay silent for the
whole run. Found by the 91-11 transcript replay: the synthetic `eos-install` capture (Download size 247 MiB) replayed
with the capture title's 138.6 MiB total emits nothing at any recorded chunk.

It needs a mismatch between the size legendary prints and the manifest total, which the install and update call sites
should not produce, but the EOS overlay install (91-17) takes its total from a different source.

## Solution

Not part of the port. Decide whether `bytes` should be the latest figure rather than the first, and whether an
undefined percent should leave the pending fields to be refreshed by the next chunk. Any change updates the goldens.

## Resolution 2026-12-10

Fixed in c9e8850916 (91.2-17, D-48 A). A negative percent is not sent and releases the pending fields; delta key legendary-progress-negative-percent-does-not-wedge.
