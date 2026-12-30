---
created: 2026-12-30
title: "The bridge launches a game although its scan found Steam functions the shim does not export"
area: steambridge
severity: medium
platform: macos
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/src/place.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steambridge/src/coverage.rs
---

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
