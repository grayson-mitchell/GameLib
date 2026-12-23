---
created: 2026-12-11T08:20:00.000Z
title: "\"Could not get game info for <app>, returning empty object\" is logged for installed Epic titles at boot and later"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/extra.rs:634, src/game/mod.rs:94, src/launch/mod.rs:268 (the three Rust writers of the line)
  - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts:94 (the TS router's writer)
severity: medium
platform: any
ready: code
---

## Problem

Seen in the 91.2-26 live gate on the signed v0.15.5 build (2026-12-11). `[Legendary] Could not get game info for <app>,
returning empty object. Something is probably gonna go wrong soon` counts 12 in launch 2 and 32 in launch 3, including the
installed titles `Emu` (6) and `54f7949350c949c6a2c47f12e7b15636` (6), N1 and N4, and a dozen other library entries (2 each).
The base v0.15.3 log shows 4, so part of it predates 91.2. Nothing visibly failed, but the line says a lookup came back empty.

## Fix

Find which lookups miss (boot order against the library load, or app names the cache does not key), and stop the miss or
lower the line when the miss is expected.

## Resolution (2026-12-24, debug/epic-at-boot)

Gone with the sidecar. The misses came from the TypeScript router answering from a mirror nothing had filled; both are deleted. The Rust
lookup loads the title's file on a miss, pinned by `gamelib-legendary/tests/boot_library_cache.rs` (`2af14f14d3`). The 2026-12-24 05:38
online boot logged no such line. It can still appear, correctly, for a title the library skips on purpose or one not in the account.
