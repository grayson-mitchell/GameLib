---
created: 2026-11-29T18:00:00.000Z
title: "A registered game with no prior state and a failed PICS read is cached as current with no reason"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
found_by: '89-06 recorded it (`updates--registered-pics-failure-no-prior-acf-current`); 89-21 filed it.'
---

## Problem

With no prior knowledge and a PICS read that failed, `decide` returns `current` with no `reason`, so the badge reads "up to date" although nothing confirmed it.

## Copied, not fixed (D-20)

`updates::decide` is ported branch for branch, so it returns the same.

## Fix

Return `unknown` (with a reason) when PICS failed and no prior state exists. Update the golden.
