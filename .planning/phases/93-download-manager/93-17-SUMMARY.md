---
phase: 93-download-manager
plan: 17
subsystem: download-manager
tags: [rust, tauri, ipc, download-queue, cutover, sidecar]

requires:
  - phase: 93-download-manager
    provides: queue actor (93-09..93-13), shell adapters and runners (93-10..93-16), downloads_* ops and validators (93-08), queue client seam (93-05)
provides:
  - The Rust actor as the only download queue, booted at shell setup
  - The seven renderer queue channels as native channels of the `downloads` slice
  - "`createRustQueueClient` as the sidecar's only way to the queue"
affects: [93-18, 98]

tech-stack:
  added: []
  patterns:
    - A native send slice with a durable FIFO worker for controls that must reach an actor before exit
    - State the renderer clears through the store is read from the store, not from an actor's copy

key-files:
  created: []
  modified:
    - src-tauri/src/downloads_dispatch.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/main.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-downloads/src/handle.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/backend/downloads/queueClient.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/sidecar/stdinEofRelease.ts
    - src/frontend/state/downloadsState.ts

key-decisions:
  - "A dead sidecar marks the queue as quitting before the EOF hooks cancel Steam runs: nothing respawns it in-process, so those runs stay queued for the next launch"
  - "The stdin-EOF hook sends no pause at all; the shell's own quit mark is what keeps the running download queued"
  - "Progress updates may fill only three quarters of the actor's command channel (capacity 1024); edges keep the rest"
  - "`finished` is read from the store on every actor write, snapshot and push, because the renderer clears it by writing the store"

patterns-established:
  - "The exit mark precedes every cancel: handle_exit, the TS quit handler and the sidecar EOF hook all mark before they kill"

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "The seven queue channels are native, validated, and registered by no sidecar module"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src-tauri/src/downloads_dispatch.rs#tests and src-tauri/src/native_router.rs#tests"
        status: pass
      - kind: unit
        ref: "src/backend/sidecar/__tests__/downloadQueueFlows.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "The sidecar reaches the queue only through the four downloads_* ops"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src/backend/downloads/__tests__/queueClient.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "Boot, exit and sidecar-EOF ordering of the Rust queue"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/tauriShellSource.test.ts#93-17 and src/backend/sidecar/__tests__/bootSourceShape.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "Offline enqueue before the startup resume holds the persisted head; a cleared history stays cleared"
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-downloads/tests/regressions.rs#enqueue_offline_before_startup_holds_the_persisted_head, #a_cleared_history_stays_cleared"
        status: pass
    human_judgment: false
  - id: D5
    description: "Install, pause, resume, cancel, quit and relaunch of a real download in the running app"
    requirement: STO-04
    verification: []
    human_judgment: true
    rationale: "No live app run was made in this plan; the actor, router and client are each tested, the assembled app is not"

actuals:
  tokens: 127906
  tasks: 2
  commits: 5
commits: 5
plan_head_before: 2cabdaf693387ddfba69271a86e42ee623acc8da
plan_head_after: 347944ccee9af5d8cd97dfc1c0e0f26e1a0e27eb

completed: 2026-12-17
status: complete
---

# Phase 93 Plan 17: Cutover to the Rust download queue Summary

**The shell boots the queue actor at setup and owns all seven download-queue channels; the sidecar's TS queue is off the production path and the sidecar reaches the queue through four `downloads_*` ops.**

## Accomplishments

- `downloads_dispatch::install(app, user_data)` opens `store/download-manager`, builds the context from `ShellRunner`, `ShellHost` and `ShellEmitter`, spawns the actor and registers the install observer.
- `install`, `updateGame`, `getDMQueueInformation` are native invokes; the four controls are sends on a durable FIFO worker. The zod entries are gone and the contract is regenerated.
- The TS queue construction, its boot step, its registration module, the 5 s TS startup timer and the stdin-EOF pause are deleted. There is no sidecar fallback and no rollback flag.
- Source gates pin the boot, exit and sidecar-EOF order.

## Task Commits

1. **Carry-forward: actor gaps** (offline enqueue, cleared history, command channel) - `be6ba640da` (fix)
2. **Carry-forward: clear one finished entry by app name and runner** - `7a81a9c267` (fix)
3. **Task 1: the ownership flip** - `c20ce2fbe0` (feat)
4. **Task 1 follow-up: fixtures of the deleted zod channels** - `d0f7cdf647` (test)
5. **Task 2: source gates** - `347944ccee` (test)

## How each carry-forward item was closed

| Item | Closed by |
| --- | --- |
| W1: swap `createTsQueueClient` at both call sites | `bootstrap.ts` `queueClientFor` and `managerDeps.ts` both build `createRustQueueClient` over the host; `createTsQueueClient` is deleted |
| W1: re-point `services.downloadQueue` users | Service field removed. Install registrations and the flow module deleted, appShell timer deleted, stdin-EOF pause deleted, `handlers.ts` wiring removed |
| W2: call `install` before frontendReady + 5 s, remove `dead_code` allows | Called at the end of the dispatch installs in `run_setup`; all `#![allow(dead_code)]` on the `downloads_*` modules removed |
| W2: route the validators, log by channel name | `install`/`updateGame` handlers use `valid_install_args`/`valid_update_args`; `downloads_enqueue` uses `valid_queue_element` (plus the `gog-redist` element's `{}` gameInfo). Rejections log the channel or op name only |
| W2: size and drain the command channel | Capacity 256 -> 1024; `try_send_progress` leaves a quarter free so `Online` and `AwaitingUser` edges are not crowded out (`progress_leaves_room_for_the_edges`) |
| W4: build `DownloadsCtx` from the shell adapters | `downloads_dispatch::install`; a missing launch context logs and leaves the channels not ready |
| W4: a shutdown `Abort` is not a user cancel | Already held by `Actor::settled`; pinned by the new `a_run_the_exit_cut_short_stays_queued` |
| W4: `BridgeSettled`, runtime, `Idle`, adapter members | `BridgeSettled` stays a no-op (93-14 settles inside the runner call). `spawn_actor` runs inside `tauri::async_runtime::block_on` with `QueueState::Idle`. `size_text`, `gog_redist_element` and `cancel_delete` were checked: all three are implemented in `downloads_host.rs` with tests |
| W5: resume waits; update adapter answers on cancel | The actor waits for the aborted run (existing regressions). gogdl/legendary/nile and Steam runs use `cancel_until_settled`; the frame hand-off sends its cancel frame once and ends on the sidecar's answer, its EOF or the shutdown token. No change needed |
| W5: cleared `finished` entries come back; `clearFinishedItem` keys on app name only | The actor reads `finished` from the store before each write and for each snapshot and push (`a_cleared_history_stays_cleared`). `clearFinishedItem(appName, runner)` filters on both |
| W5: `UnwiredHandOff` | 93-14 had already replaced it with `FrameHandOff` |
| W5: sidecar-EOF hooks cancel Steam runs | **Decision: keep the hooks, mark the quit first.** `downloads_dispatch::on_sidecar_eof()` runs before `on_sidecar_eof_cancel_jobs` and the later hooks. A sidecar is never respawned in-process (the dialog offers Restart or Quit, both end the process), so the cancelled runs settle as quitting, stay queued and resume on the next launch |
| W6: a pause before `mark_quitting` is a user pause | stdin-EOF sends no pause. The TS quit handler still awaits `markQuitting` before anything is killed, and `handle_exit` marks before its drains |
| W6: offline enqueue in the 5 s before `Startup` | The boot head is held offline until `Startup` has run, whichever command reaches it first (`enqueue_offline_before_startup_holds_the_persisted_head`) |
| W6: bridge hand-off and post-run wiring | None needed; `ShellRunner::new()` carries both |

## Deviations from Plan

**1. [Rule 1] Three queue bugs the cutover would have armed**, fixed in `be6ba640da` and `7a81a9c267` in files outside the plan's `files_modified` (the `gamelib-downloads` crate and three frontend files). All three were carry-forward items.

**2. [Rule 3] Tests and floors outside the listed files.** Deleting one registration module lowered the measured scan floors in `appShellImportGate`, `gameDetailsImportGate`, `ipcDomainCensus`, `flowRegistrationCensus`, `diPhaseGates`, `bootSourceShape` and `structuralContainment`, each by exactly what was removed and with a dated comment. `bootstrap.test.ts` lost the service field. `installArgsNativeParity.test.ts` is deleted: it compared the Rust validators with the two zod tuples that no longer exist (the Rust test still runs the shared case file). `downloadQueueFlows.test.ts` is rewritten as the "no sidecar registration" pin.

**3. [Rule 3] The TS oracle harness pauses for itself.** Its `quit` step relied on `releaseOnStdinEof` pausing the queue; the two lines moved into the harness so the recorded goldens keep their meaning.

**4. The `download-queue` boot step is renamed `boot-facts`.** It also logged the static boot facts, which stay.

## Issues Encountered

- `store.oracle.test.ts` fails on an assertion 93-13 left behind (`deltas.json` is no longer `{}`). Not fixed; logged in `deferred-items.md` for 93-18.

## Verification

- `pnpm check:ipc-contract` up to date; `pnpm codecheck` clean; `pnpm lint` both scopes PASS.
- `npx jest src/backend/__tests__ src/backend/sidecar`: 260 suites, 7920 tests pass.
- `cargo test -p gamelib-downloads`: all pass.
- `cargo test --bin gamelib-shell`: 1695 pass, 4 fail, the same four that are red on main.
- No live app run was made.

## Next Phase Readiness

- 93-18 can delete `src/backend/downloadmanager/` queue code and the TS oracle; no production module constructs the TS queue.
- Worth a live check at verify time: an install, a pause and resume, a quit mid-download and relaunch, and an auto-update (its element now passes the strict `valid_queue_element` with the library's own `gameInfo`).
- The queue's notification catalogue is loaded once at boot, so after a language change its notices keep the old language until the next launch.
- `graphify update .` was not run in this worktree; run it on main after the merge.

## Self-Check: PASSED

All five commits are ancestors of HEAD; the modified key files exist and `downloadQueueFlowRegistration.ts` does not.
