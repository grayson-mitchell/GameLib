---
created: 2026-11-28T00:00:00.000Z
title: 'A stopped Wine window raise never settles, so a caller that awaits raise after stop() hangs'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as D-20 candidate 7 by 88.3-02, noted by plan 88.3-13; cases: wineWindowRaise--winewindowraise-stop-mid-loop-halts-further-spawns, window_raise--stop-between-the-hit-and-the-settle-re-raise, window_raise--a-raise-after-a-stop-runs-normally (golden window_raise)).'
files:
  - src/backend/utils/wineWindowRaise.ts
  - src-tauri/crates/gamelib-launch/src/raise.rs
---

## Problem

`stop()` on the TS raiser clears the pending sleep timer, so the loop's promise stays pending forever; a caller that awaits `raise` after a stop hangs. The Rust raise (`raise_wine_window`) does not copy this: its wait ends on the shutdown token and the call returns (`golden/window_raise/deltas.json`, `stop-is-the-shutdown-token`). Only the TS raiser, which 88.3-20 deletes, has the defect, and no caller awaits a raise across a stop today.

## Fix

Nothing to fix in Rust. Close this when 88.3-20 deletes `utils/wineWindowRaise.ts`.

## Resolution (quick 261128-r56, 2026-11-28)

Closed by quick 261128-r56. No code change. The todo's own Fix section set the close condition, and it is met.

- The TS raiser that had the defect is gone. `c2ffb3085` (88.3-20) deleted `src/backend/utils/wineWindowRaise.ts`, its unit test and its oracle driver. The `windowRaiserPortComplete` slice in `src/backend/__tests__/launchPortComplete.test.ts` keeps them deleted and also forbids the old factory's name, so a reintroduced TS raiser fails CI.
- The boot raiser that replaced it, `createRustWindowRaiser` in `src/backend/launchrust/raise.ts`, keeps `stop()` only for the type, as a no-op. Its `raise` awaits the Rust call and turns a rejection into one warning line, so a raise awaited after a stop always settles. `raise.shims.test.ts` pins the no-op stop.
- The Rust `raise_wine_window` (`src-tauri/crates/gamelib-launch/src/raise.rs`) holds a shutdown `Registrant` while in flight, and its wait between attempts is a `tokio::select!` on the shutdown token. The shutdown, which is Rust's only stop, therefore settles every pending raise. This is the `stop-is-the-shutdown-token` delta in `golden/window_raise/deltas.json`. The three cases named in `found_by` replay under `every_case_replays`.

Verified: `cargo test -p gamelib-launch --test golden_window_raise` 7 passed, 0 failed (`every_case_replays` compared 25 of 25 cases); `raise.shims.test.ts` 27 passed, 0 failed; `launchPortComplete.test.ts -t windowRaiserPortComplete` 7 passed, 0 failed (332 skipped by the name filter); planning gates all passing. Nothing was pushed.
