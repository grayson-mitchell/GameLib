---
created: 2026-12-02T05:20:00.000Z
title: "The install stall watchdog only aborts when the TS registry holds the app, and GOG and Nile runner installs register nothing there"
area: downloadmanager
files:
  - src/backend/downloadmanager/installStallWatchdog.ts:101 (aborts.has(appName) gates the abort)
  - src/backend/downloadmanager/utils.ts:388 (the terminal-error branch has the same gate)
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (the Epic install runs under the app name's abort id)
  - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts (withAbortRegistered, the 91-20 fix for Epic only)
  - src/backend/storeManagers/gog/games.ts
  - src/backend/storeManagers/nile/games.ts
severity: medium
platform: any
ready: code
status: CLOSED
closed: 2026-12-17
closed_by: '92.3-09 (07348ef161 and 7f276ec85a, the nile abort id in the TS registry) and 92.3-12 (07348ef161, the nile router constructed); the GOG half was 92.1'
---

## Problem

Found during 91-20. `withStallTimeout` and the queue's terminal-error branch call `deps.aborts.call(appName)` only when
`deps.aborts.has(appName)`, a read of the TypeScript registry. Since 88.2 a runner command's controller lives in Rust
(`callAbortController` forwards an id the registry does not hold to `launch_runner_abort`), so a GOG or Nile install that
goes through the command runner registers nothing in the TS registry. A stalled GOG or Nile install therefore logs
"no abort controller is registered" and is never signalled: the Rust run keeps going while the queue reports the stall.

91-20 fixed this for Epic only (the Epic half moved to Rust in 91.2, D-42: the TypeScript `games.ts` was deleted in `292424bafc`, and the registration now lives in the thin router while the abort id is held by the Rust runner): `LegendaryGame.install` and `update` hold the app name in the registry
(`withAbortRegistered`) while the Rust call runs, so `has()` is true and `call()` also forwards to Rust.

## Solution

Either give GOG and Nile the same registration around their runner installs, or make the two gates ask "is anything
running for this id" instead of the TS-only `has()` (the forward already answers whether Rust held the id). The second
removes the per-runner chore. Phase 93 deletes the watchdog with the TS download manager, so the first is enough if it
is done before then and the live stall is not reproducible.

## Resolution

2026-12-17, Phase 92.3 plan 21. The nile half is closed: 92.3-09's thin nile router holds the app name in the TS abort
registry (`withAbortRegistered`) while the Rust install, update or repair runs, so the watchdog's `aborts.has()` is true and
`call()` forwards the abort to Rust (`7f276ec85a`), and 92.3-12 constructed that router at boot (`07348ef161`). The GOG half was
closed in 92.1. The watchdog itself is deleted with the TypeScript download manager in Phase 93. No live stall was
reproduced; the proof is the router's automated abort tests.
