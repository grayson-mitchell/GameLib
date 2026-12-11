---
created: 2026-11-29T21:00:00.000Z
title: "The legendary argv builder silently drops an empty-string or zero parameter value"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:958-972 (if (!value) continue)
  - src-tauri/crates/gamelib-legendary/src/command.rs (ParamValue handling, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/argv--semantics-empty-string-and-zero-skipped.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-06 argv golden (D-20, copied by 91-11). The parameter loop skips every falsy value, so `''` and
`0` (for example `--max-workers 0`) never reach the argv. Unreachable today: `PositiveInteger` and `NonEmptyString`
reject both before a command is built. A parameter whose zero is meaningful would be lost without a sign.

## Solution

Not part of the port. Skip only `false` and `undefined`, and let the types decide which values are allowed.

## Resolution

Fixed in Rust by 91.1-13, commit 81a3f01a7. Only `false` (and NaN) is skipped; an empty text or zero is one argv element each. Install's `--base-path` and a launch's alternative executable guard their own empty value. Delta `legendary-argv-falsy-parameter-values-are-dropped`. The TS is not fixed (it is deleted in 91.2), so the fix is live when 91.2 cuts the channel over.
