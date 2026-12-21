---
created: 2026-12-18
title: "The Steam router's getBottleGameSettings overlay still assembles its engine facts in TypeScript (the last of 98.1 SC2's exclusion, dated 98.4)"
area: steam
status: CLOSED
closed: 2026-12-21
closed_by: '98.4-08 (getBottleGameSettings and steamEngineDeps deleted with the Steam router)'
severity: minor
platform: macos
ready: code
files:
  - src/backend/storeManagers/steam/bridge/bottleGameSettings.ts
  - src/backend/storeManagers/steam/engine/steamEngineDeps.ts
---

## Problem

Phase 98.1 moved every engine and Wine fact gatherer to Rust except the Steam bridge install driver's. 98.3 closed that:
the driver, `steamEngineFacts` and `steamPrepareFacts` are deleted, and the Rust bridge orchestrator gathers its engine
facts itself (98.3-13).

What is left is one reader: the `getBottleGameSettings` overlay (`steam/bridge/bottleGameSettings.ts`), the bottle arm of
the Steam router's `getSettings`, which reads the game's stored engine override and wine-binary hints in TypeScript
(`steam/engine/steamEngineDeps.ts`). Its schedule row dates it 98.4, when `protocol.ts` stops calling `getSettings`; the
operator may overrule that and have Rust answer the overlay instead.

## Done in 98.3 (recorded 98.3-16, 2026-12-21)

- The bridge install driver's engine facts (`steamEngineFacts`, `steamPrepareFacts`) are gathered in Rust and deleted from TS.
- The Epic and GOG `stop()` paths no longer read the game's settings in TypeScript: the native `kill` channel runs the stop
  in Rust (98.3-10).
- Gone since 98.1 and 98.2: the `launch_facts` hook (98.2-01) and `importGame`'s engine settings assembly (98.2-13).

## Closed (98.4-08, 2026-12-21)

`getBottleGameSettings` deleted in 98.4-08, with `steamEngineDeps.ts` and the Steam router that called it. The Rust twin
(`gamelib-steambridge` `bottled/facts.rs`) is the only implementation.
