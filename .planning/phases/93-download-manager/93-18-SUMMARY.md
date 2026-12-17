---
phase: 93-download-manager
plan: 18
subsystem: download-manager
tags: [rust, tauri, ipc, download-queue, gog, sidecar]

requires:
  - phase: 93-download-manager
    provides: the Rust actor as the only download queue, booted at shell setup (93-17)
provides:
  - In-process enqueue of the GOG redistributables update, held until the queue boots
  - "`downloads_dispatch::handle()`"
affects: [98]

tech-stack:
  added: []
  patterns:
    - A producer that can run before the queue boots holds bounded and is released by the queue's install, with the handle read under the hold's lock

key-files:
  created: []
  modified:
    - src-tauri/src/gog_dispatch.rs
    - src-tauri/src/downloads_dispatch.rs
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/storeManagers/gog/mirror/oneWayFrames.ts
    - src/backend/storeManagers/gog/mirror/__tests__/oneWayFrames.test.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/sidecar/__tests__/rendererAllowList.test.ts
    - src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts
    - src/backend/__tests__/gogShimSchedule.test.ts

key-decisions:
  - "The hand-off queues with `try_send(Command::Enqueue)`, not the awaiting `DownloadsHandle::enqueue`: the same command, and the release runs on the setup thread, which must not wait"

patterns-established: []

requirements-completed: [STO-04]

duration: 8min
completed: 2026-12-17
status: complete
actuals:
  tokens: 8248
  tasks: 2
  commits: 2
commits: 2
plan_head_before: 213c5f72d34f049347b0bd011c97992fe935cb48
plan_head_after: bea82ff620fc61b90cd2c17ded76092bfd76767e
---

# Phase 93 Plan 18: GOG redistributables in-process Summary

The GOG boot's redistributables update goes straight to the Rust download queue through `downloads_dispatch::handle()`, and the `gogRedistQueued` frame with its TypeScript listener is deleted.

## Accomplishments

- `hand_off_redist` enqueues in-process, skipping an app already in the handle's published snapshot (the TS listener's dedupe).
- An element answered before the queue has a handle is held (cap 16; past it the oldest is dropped with one fixed log line) and released in order by `downloads_dispatch::install`, right after it sets the handle and the install observer. No task or timer was added.
- Deleted: the frame's schema, send-args and caller entries, `registerGogRedistQueuedListener` and its registration and tests, and its schedule row. The `gogMacArchVerdict` frame, listener and row are unchanged.

## Task Commits

1. **Task 1: a redist element reaches the Rust queue in-process** - `cd2f024244` (feat)
2. **Task 2: delete the redist frame, its listener and its row** - `bea82ff620` (refactor)

## Verification

- `cargo test --bin gamelib-shell gog_dispatch`: 62 passed. `downloads_dispatch`: 28 passed. `rustfmt --check` clean on both files. Run on the worktree's own target dir (executor brief), not the plan's `GameLib-gate-target`.
- `pnpm check:ipc-contract` up to date, `pnpm codecheck` clean, scoped prettier clean.
- `npx jest src/backend/__tests__ src/backend/sidecar`: 7903 passed, 1 skipped. The four jest files of Task 2: 441 passed.
- No live GOG boot was run.

## Deviations from Plan

None in scope. Notes:

- The key link names `DownloadsHandle::enqueue`; the code uses `try_send` of the same command (see key-decisions).
- `ipc_contract.rs` and `ipcSchemaSnapshot.json` were listed as modified; regeneration produced no diff, because neither carries the sidecar-internal frames.
- The subscriber grep had no hit outside the planned files. `RUST_GOG_REDIST_QUEUE_ELEMENT` (`gog_redist_queue_element`) is a different channel and is kept.

## Notes for later work

- The actor's `add` starts an idle queue. A redistributables update answered before `frontendReady` + 5 s therefore starts the queue (and a persisted head) ahead of the startup resume. The frame path had the same property from the sidecar's READY on; the in-process path can reach it earlier. Not changed here.

## Known Stubs

None.

## Self-Check: PASSED
