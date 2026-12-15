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
