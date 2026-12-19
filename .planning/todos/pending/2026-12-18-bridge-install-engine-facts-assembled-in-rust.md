---
created: 2026-12-18
title: The Steam bridge install driver still assembles its engine facts in TypeScript (98.1 SC2's one exclusion, owned by 98.3)
area: steam
severity: medium
platform: macos
ready: code
files:
  - src/backend/storeManagers/steam/bridgeInstallDriver.ts
  - src/backend/storeManagers/steam/engine/steamEngineDeps.ts
---

## Problem

Phase 98.1 moved every engine and Wine fact gatherer to Rust except one. The Steam bridge install driver
(`bridgeInstallDriver.ts`, the path where the bridge bottle already exists) still imports `steamEngineFacts`
and `steamPrepareFacts` from `steam/engine/steamEngineDeps.ts` and spreads them into `decideLaunchEngine` and
`prepareBottle`:

- `steamEngineFacts`: the stored engine override, the bridge monitor's phase and the persisted wine-binary
  hints.
- `steamPrepareFacts`: the monitor's phase, the title's own bottle name, the CrossOver restore settings, the
  fallback settings and the pinned-engine step.

This is SC2's one named exclusion. It was left on purpose: the driver itself is replaced in 98.3, so porting
its inputs first would be thrown away.

## What 98.3 must do (ROADMAP 98.3 SC1)

The Rust bridge install orchestrator gathers those facts in Rust, reusing the `wine_facts` reads where they
overlap, and `steamEngineFacts` and `steamPrepareFacts` are deleted with the driver.

## What is left after 98.2 (98.2-25, 2026-12-20)

The text above still holds: `bridgeInstallDriver.ts` still spreads `steamEngineFacts` and `steamPrepareFacts`. The
rest of the TypeScript fact assembly:

- The Epic and GOG `stop()` paths (`legendaryRouterGame.ts`, `gogRouterGame.ts`) still read the game's settings and
  `isNative()` in TypeScript to run `shutdownWine`. 98.3 ports them with the `kill` channel.
- The `getBottleGameSettings` overlay (`steam/bridge/bottleGameSettings.ts`), the bottle arm of the Steam router's
  `getSettings`. Its schedule row dates it 98.4, when `protocol.ts` stops calling `getSettings`.

Gone since 98.1: the `launch_facts` hook was deleted with the launch hook channel in 98.2-01, and `importGame`'s engine
settings assembly went with the TypeScript import in 98.2-13.
