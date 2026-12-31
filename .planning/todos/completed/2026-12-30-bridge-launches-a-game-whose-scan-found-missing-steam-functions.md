---
created: 2026-12-30
title: "The bridge launches a game although its scan found Steam functions the shim does not export"
area: steambridge
severity: medium
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/coverage.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Portal (400) crashed at launch on `unimplemented function steam_api.dll.SteamAPI_UseBreakpadCrashHandler`. The stored scan had
already listed that name and seven more as missing (`status: miss`). `hl2.exe` imports no `steam_api` itself, so placement took the
runtime-loaded path, which records a miss and places the shim anyway (quick 261023-oq7, CR-04). The only trace is a log warning
and a `scan-miss` notice; the user got a Wine crash dialog.

The names Portal needs are exported since quick 261230-f4k. The gap is the behaviour for the next game.

## To settle

An import that a PE in the game really has and the shim lacks is a likely crash. A name found only as a string is not, and
withholding on those would block games that work. Options: a clear warning before launch that names the problem, or withholding
only for real imports. Do not reroute to bottled Steam.

## Fixed 2026-12-30 in `fcfcc80e1f` (quick 261230-r7h), live check owed

Settled: warn, never withhold for this. A withheld shim would stop games whose importing file is never loaded. The scan now
records the real imports apart from the other misses, and Play shows "This game may crash when it starts" with their names,
once per scan. The launch goes on.

**Live check (macOS):** no installed game is known to miss an import, so plant one. Close GameLib, add
`"missingImports": ["SteamAPI_NotInTheShim"]` to the `bridge.scan` of an installed bridge game in the Steam metadata store,
start GameLib and press Play. The notification must appear before the game's window, and the game must start. A second Play
shows no notification but logs `reason=missing-imports:SteamAPI_NotInTheShim` again. Under `pnpm tauri:dev` notifications
can be hidden, because they go to Terminal.
