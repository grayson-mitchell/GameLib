---
phase: 93-download-manager
plan: 14
subsystem: downloads
tags: [rust, tauri, steam, sidecar, one-way-frames, bridge]

requires:
  - phase: 93-08
    provides: "the `ShellFrontend::bus` install-observer tap the watchdog reads bridge progress through"
  - phase: 93-12
    provides: "`downloads_steam::{SteamRunner, BridgeHandOff, outcome_of_result}` and `ShellRunner::with_steam`"
provides:
  - "`downloads_handoff::FrameHandOff`, the production `BridgeHandOff`, wired into `SteamRunner::new`"
  - "one-way frames `downloadsBridgeRun` and `downloadsBridgeCancel`, rustInvoke op `downloads_run_settled`"
  - "`downloadHandOff.ts` (`registerSteamDownloadHandOff`, `reportDownloadRunSettled`), scheduled `deletedBy: 98`"
affects: [93-17 cutover, 98 shell cutover]

actuals:
  tokens: 23000
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 862c200897537291bfa90321112e7be444ba62a9
plan_head_after: 0cde3953bae59ab8825da3c23a7a4acb8e837897

tech-stack:
  added: []
  patterns:
    - "a request in two halves: a one-way frame out with a per-run token, a TS-to-Rust settled op back, the token removed by settle, sidecar EOF or the drop of the run's future"

key-files:
  created:
    - src-tauri/src/downloads_handoff.rs
    - src/backend/storeManagers/steam/downloadHandOff.ts
    - src/backend/storeManagers/steam/__tests__/downloadHandOff.test.ts
  modified:
    - src-tauri/src/downloads_steam.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/main.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/sidecarInternal.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/backend/sidecar/handlers.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts

key-decisions:
  - "The router's stop(false) follows a handed-off run only where it is owed: any cancelled run, every install-mode run, and a failed router or settle run. It ends a running game and a delegated install wait, so it does not follow an uncancelled update or a finished native install"
  - "The Rust Steam stop is skipped through `BridgeHandOff::owns_stop(app)` (a run is live, or the last one was answered by the TS), cleared by `run_begins(app)` when a new Steam run of the app starts; `RunOutcome` is unchanged"
  - "`steam_abort` cancels the hand-off run and a registered native run both, because a handed-off run can have a native install run of its own registered"
  - "The TS repeats a cancelled run's abort every 250 ms (unref'd, cleared when the run ends), because the drivers register or replace their abort controller part-way through a run"

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "A run frame goes out with a fresh token and the settled op resolves the run; unknown, replayed and malformed settles are refused"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_handoff"
        status: pass
    human_judgment: false
  - id: D2
    description: "Router, install, update and settle modes run the existing TS drivers, with the attended marker clear in update mode"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/downloadHandOff.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "A queue cancel and a stall trip send one cancel frame; sidecar EOF ends waiting runs as errors; frames before READY are held and bounded"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell downloads_handoff (trip_during_hand_off_sends_cancel among them)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Every new listener and op caller has a schedule row deleted in Phase 98"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLaunchShimSchedule.test.ts"
        status: pass
    human_judgment: false
  - id: D5
    description: "A real bridge install, update and cancel from the Rust queue in the running app"
    verification: []
    human_judgment: true
    rationale: "The queue is dark until the cutover (93-17); Rust and TS are tested on their own sides of the frames and no test spawns the two together"

duration: 11min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 14: Bridge hand-off Summary

**A Rust-queued bridge install or update runs in the existing TS bridge drivers over two one-way frames (`downloadsBridgeRun`, `downloadsBridgeCancel`) and reports back through the `downloads_run_settled` op, with cancel, stall trip and sidecar death handled.**

## Performance

- **Duration:** about 11 min (2026-12-17T04:43Z to 04:54Z)
- **Tasks:** 3
- **Files:** 3 created, 14 modified

## Accomplishments

- `FrameHandOff` implements `BridgeHandOff`; `UnwiredHandOff` is gone and `SteamRunner::new` uses the process's one hand-off.
- A stall trip on a handed-off run sends exactly one cancel frame with the run's token (`trip_during_hand_off_sends_cancel`, paused clock, through `ShellRunner`).
- Sidecar EOF ends every waiting run as `error`, and a run that begins afterwards ends at once. Frames before READY are held, at most 16.
- The hand-off is scheduled for deletion in Phase 98 with the drivers it calls.

## Task Commits

1. **Task 1: tracer, one bridge install hand-off** - `e4d3c51039` (feat)
2. **Task 2: router, update and settle modes, cancel, stall trip, sidecar death** - `ea42cbb11e` (feat)
3. **Task 3: schedule rows** - `0cde3953ba` (test)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The router's Stop is not run after every handed-off run**
- **Found during:** Task 2
- **Issue:** The plan's truth has the listener call `stop(false)` after the driver settles, without a condition. `stop(false)` ends a running bridged or Steam-launched game and cancels a delegated-install wait, so an auto-update that finished while the game was being played would have closed the game, and a settled `handedOffToSteam` install would have lost its wait.
- **Fix:** `owesStop` in `downloadHandOff.ts`: stop after a cancelled run, after every install-mode run (as Task 1's behaviour specifies), and after a router or settle run that did not finish. No stop after an uncancelled update (the TS queue never stopped there) or a router or settle run that finished.
- **Verification:** jest cases for each arm in `downloadHandOff.test.ts`
- **Committed in:** `ea42cbb11e`

**2. [Rule 2 - Missing critical] A cancel can precede the driver's abort controller**
- **Found during:** Task 2
- **Issue:** A bridge install into a ready bottle creates its controller after the lease and the engine settings, and replaces any earlier one, so one abort at the cancel frame can reach nothing.
- **Fix:** the listener repeats the abort every 250 ms until the run ends, on an unref'd interval that is cleared with the run.
- **Committed in:** `ea42cbb11e`

**3. [Rule 3 - Blocking] Tables outside `files_modified` had to follow the new channel and frames**
- `rustInvokeSchemas.test.ts` and `tauriShellSource.test.ts` (channel count 297 to 298, the proven-arm list), `sidecarInternal.test.ts` (fixtures for both frames, channel count 25 to 27), and the `SteamRouterGame` schedule row (the listener constructs it).
- **Committed in:** `e4d3c51039`, `0cde3953ba`

---

**Total deviations:** 3 auto-fixed (1 bug, 1 missing critical, 1 blocking).
**Impact on plan:** the first narrows a stated truth; the verifier should read it against D-17.

## Issues Encountered

- `cargo test --bin gamelib-shell`: 1664 passed, 4 failed. The four are the ones already red on main (`2026-12-17-three-shell-test-reds-left-by-97-3.md`).
- `npx jest src/backend/sidecar`: `appRootResolution` and `bootstrap` each have one red arm in this worktree, which has no `public/bin` helper binaries. `npx jest src/backend/__tests__` is green.
- In a fresh worktree `vite build` refuses to run while `build/bin` exists and `public/bin` does not; it was built first and the two win32 exes copied in afterwards.

## User Setup Required

None.

## Next Phase Readiness

- 93-17 gets the hand-off with `ShellRunner::new()`; nothing more has to be wired for it. READY and EOF are already hooked in `sidecar.rs`.
- Phase 98 deletes `downloads_handoff.rs`, `downloadHandOff.ts`, both frames, the op, the two `sidecar.rs` hooks and the `BridgeHandOff` port with the bridge drivers.

## Self-Check: PASSED

- The three created files exist; commits `e4d3c51039`, `ea42cbb11e` and `0cde3953ba` are ancestors of HEAD.
- `pnpm codecheck` clean, `pnpm check:ipc-contract` up to date, shell `downloads_` tests 109 passed, `npx jest src/backend/__tests__` 5066 passed.
