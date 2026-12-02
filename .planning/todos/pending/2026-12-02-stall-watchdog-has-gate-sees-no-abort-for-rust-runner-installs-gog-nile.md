---
created: 2026-12-02T05:20:00.000Z
title: "The install stall watchdog only aborts when the TS registry holds the app, and GOG and Nile runner installs register nothing there"
area: downloadmanager
files:
  - src/backend/downloadmanager/installStallWatchdog.ts:101 (aborts.has(appName) gates the abort)
  - src/backend/downloadmanager/utils.ts:388 (the terminal-error branch has the same gate)
  - src/backend/storeManagers/legendary/games.ts (withAbortRegistered, the 91-20 fix for Epic only)
  - src/backend/storeManagers/gog/games.ts
  - src/backend/storeManagers/nile/games.ts
severity: medium
platform: any
ready: code
---

## Problem

Found during 91-20. `withStallTimeout` and the queue's terminal-error branch call `deps.aborts.call(appName)` only when
`deps.aborts.has(appName)`, a read of the TypeScript registry. Since 88.2 a runner command's controller lives in Rust
(`callAbortController` forwards an id the registry does not hold to `launch_runner_abort`), so a GOG or Nile install that
goes through the command runner registers nothing in the TS registry. A stalled GOG or Nile install therefore logs
"no abort controller is registered" and is never signalled: the Rust run keeps going while the queue reports the stall.

91-20 fixed this for Epic only: `LegendaryGame.install` and `update` hold the app name in the registry
(`withAbortRegistered`) while the Rust call runs, so `has()` is true and `call()` also forwards to Rust.

## Solution

Either give GOG and Nile the same registration around their runner installs, or make the two gates ask "is anything
running for this id" instead of the TS-only `has()` (the forward already answers whether Rust held the id). The second
removes the per-runner chore. Phase 93 deletes the watchdog with the TS download manager, so the first is enough if it
is done before then and the live stall is not reproducible.
