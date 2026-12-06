---
created: 2026-12-03T09:30:00.000Z
title: "Steam depot selection skips a depot whose sharedinstall is the string \"0\" as a shared redistributable"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/select.rs (select_depots, the sharedinstall check)
  - src/backend/storeManagers/steam/depot/select.ts (selectDepots, `if (d?.sharedinstall)`)
severity: minor
platform: any
ready: code
---

## Problem

`selectDepots` skips a depot as a shared redistributable when `sharedinstall` is truthy. PICS values arrive as strings,
so `sharedinstall: "0"` is truthy and the depot is skipped, while a numeric `0` keeps it. A depot that Steam marks as
explicitly not shared would never be installed.

Recorded by the 90.1-01 oracle (`plan_select--sharedinstall-zero-string-skips`) and copied as recorded by 90.1-09
(D-18): the Rust `select_depots` reads the flag through `js::truthy`, so it skips the same depot.

The `selectDepots` comment notes that every real shared depot captured so far (35, across four PICS fixtures) carries
`sharedinstall`; whether any app ships `"0"` is not known. The blast radius is a missed depot on an app that does.

## Fix

Read `sharedinstall` as a flag (`"1"`, `1` or `true`), in the Rust, then re-record the case so the golden holds the
corrected answer. Retire the TypeScript copy with the rest of the sidecar install path rather than fixing it twice.

## Resolution 2026-12-06: fixed in 90.3-02

`select.rs` reads `sharedinstall` as a flag (`is_shared_install`): only `"1"`, `1` or `true` mark a shared
redistributable, so a depot with `"0"`, `0`, `false` or no value is selected. The four plan_build PICS fixtures that pin
real shared depots are unchanged and green. The golden is renamed `plan_select--sharedinstall-zero-string-keeps` (its
depot 271 is now kept) with a `deltas.json` line, and the oracle test's id list follows. Fix commit `197008236`.
