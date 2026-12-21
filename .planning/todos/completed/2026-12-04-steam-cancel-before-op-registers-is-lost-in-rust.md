---
created: 2026-12-04T22:00:00.000Z
title: "A Steam install/update cancel that reaches Rust before the op registers is lost, and the op runs to completion"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/ops.rs (cancel routing, Tracked::start)
  - src-tauri/crates/gamelib-steaminstall/src/job.rs (registry insert)
  - src/backend/storeManagers/steam/updateBridge.ts
  - src/backend/storeManagers/steam/installFlight.ts
  - src/backend/storeManagers/steam/verifyBridge.ts
severity: minor
platform: any
ready: blocked
---

## Problem

Phase 90.1 code review WR-02, window 2 (`90.1-REVIEW.md`, `90.1-REVIEW-FIX.md`). The TS side sends the op request,
then an abort sends a cancel. If the cancel runs on the shell before the op reaches `Tracked::start` or the registry
insert, nothing matches it and it is dropped; the op then runs to completion. The window is microseconds wide.
Window 1 (an abort during `getDiskInfo` in `updateBridge.ts`) was closed in `c04da388d`.

## Fix (needs a decision first)

- **Option A, per-app "cancel requested" mark with an expiry** (the review's suggestion). Cheap, but every abort that
  lands after an op ended or before one is sent also sets the mark, so clicking Update again just after cancelling
  would be cancelled spuriously within the expiry.
- **Option B, an op id the cancel targets.** TS mints an id, sends it with the op and with the cancel; Rust records
  a cancel for an unknown id and the op checks it at registration. No spurious cancels, but it changes the zod schema,
  `ipc_contract.rs` and every op.

- **Option C, TS holds the cancel until Rust confirms the op started** (raised in 95.3 planning, 2026-12-09). No
  spurious cancels and no schema change, but it needs a "registered/started" signal from Rust back to TS; whether one
  already exists (e.g. the first progress event) is unchecked.

`ready: blocked` until the owner picks A, B or C. Phase 95.3 kept the window open by the owner's choice (2026-12-09),
repeating 95.2's stance.

## Re-scoped 2026-12-17 (Phase 93, plan 93-20)

Not closed, narrowed. Since Phase 93 the download queue is Rust's, and its own Steam route is closed: a native Steam
install or update started by the queue, and the Rust route that decides whether a run is a bridge run, run under
`cancel_until_settled` (93-10, `src-tauri/src/downloads_runners.rs`), which repeats the app's cancel every 100 ms until
the run has answered. A cancel that arrives before the op registers is signalled again.

The remaining window is the TS bridge update and verify callers, until Phase 98 deletes the bridge drivers. Both are in
`src/backend/storeManagers/steam/bridgeMaintenanceDriver.ts` (`updateBridge.ts` and `verifyBridge.ts` above no longer
exist). This includes an update the queue has already handed off to the TS. The bridge install driver sends its
`steaminstall_cancel` through the same one-shot listener in `installFlight.ts`, so it has the same shape.

## Closed 2026-12-21 (Phase 98.3, plan 98.3-16)

Closed. The remaining window was the TypeScript bridge update and verify callers and the bridge install driver's one-shot
`steaminstall_cancel` listener. 98.3 removed all of them: the bridge runs (install, update, Verify) are Rust's
`gamelib_steambridge::orchestrate`, which owns the run's cancel token before its first op (98.3-02's test "a cancel before
the first op is not lost"), and no TypeScript sends `steaminstall_cancel` any more (98.3-13 deleted the install driver, the
flight and the maintenance driver; 98.3-15 retired the wire). The Option A, B and C choice is moot.

