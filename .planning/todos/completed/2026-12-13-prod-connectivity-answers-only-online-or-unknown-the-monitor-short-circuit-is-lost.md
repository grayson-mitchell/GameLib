---
created: 2026-12-13T12:00:00.000Z
title: "ProdConnectivity answers only Online or Unknown, so the monitor short-circuit of the fresh check is lost"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs (ProdConnectivity, the engine_set_online comment at :245)
  - src-tauri/crates/gamelib-steambridge/src/head/connectivity.rs
severity: minor
platform: any
ready: code
---

## Problem

`engine_set_online` feeds the engine context one boolean, the online monitor's `isOnline()`. `false` means both "offline"
and "not probed yet", so the production `ConnectivityPort` can only answer Online or Unknown, never a firm Offline. The
TypeScript `checkConnectivityNow` short-circuited on the monitor's firm offline reading (G25); the Rust head's fresh check
has no such reading to short-circuit on, so a launch that was already known offline still runs the bounded probe first.
Found by 97-08 and 97-10; harmless today because the head is dark until 97.3.

## Fix

A three-state wire change (online, offline, unknown) from the monitor to `engine_set_online`, so `ProdConnectivity`
answers a firm Offline and `check_now` can return at once. 97.3 owns it (the cutover wires the monitor).

## Resolution

Fixed by plan 97.3-04: `engine_set_online` carries `{ status: online | offline | unknown }`, `EngineCtx` is tri-state, `ProdConnectivity::status` answers a firm Offline and the G25 check refuses before reading interfaces or probing.
