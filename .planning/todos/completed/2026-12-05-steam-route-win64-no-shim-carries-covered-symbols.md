---
created: 2026-12-05T12:00:00.000Z
title: "Steam route win64-no-shim answer lists symbols the shim already covers"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (the row-5 x64 scan-miss answer)
severity: minor
platform: any
ready: code
---

## Problem

An x64 scan miss answers `missingSymbols` that include a covered symbol (`SteamAPI_Init`): the raw miss list is passed through rather than the uncovered subset. The Rust port keeps it (D-18).

Source: 90.2-01 quirk 2; case `route--row5-x64-scan-miss-carries-symbols`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Filter `missingSymbols` to the uncovered ones with `shim_tables::covered`, and re-record the case.

## RESOLVED 2026-12-08 (95-07)

Fixed in the port, not filed again (the standing "fix as you go" rule). Row 5 (`win64-no-shim`) of `resolve_bridge_route` in `gamelib-steamlaunch/src/route.rs` now filters the stored miss list through `gamelib_steambridge::coverage::uncovered` for the scanned arch, so the answer lists only symbols the shim lacks. `route--row5-x64-scan-miss-carries-symbols` replays as a documented delta (`route/deltas.json`, quick id `95-07`). The "`shim_tables::covered`" this todo named is `coverage::uncovered`: the generated tables moved to `gamelib-steambridge` in 95-07.
