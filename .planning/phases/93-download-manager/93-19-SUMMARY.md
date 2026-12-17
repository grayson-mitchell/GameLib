---
phase: 93-download-manager
plan: 19
subsystem: download-manager
tags: [rust, tauri, steam, bridge, download-queue, launch]

requires:
  - phase: 93-download-manager
    provides: the Rust queue as the only download queue, its snapshot and its `downloads_enqueue` arm (93-17)
provides:
  - The bridge pre-launch update gate in Rust, in front of the `steamlaunch_play` op
  - "`gamelib_downloads::element::build_update_element`"
  - "`Owner::native_in_flight_live` (a native run in flight that has not been stopped)"
affects: [93-20, 93-22, 98]

tech-stack:
  added: []
  patterns:
    - A pre-step of a rustInvoke arm that asks the user a question races the op registry's session token

key-files:
  created:
    - src-tauri/src/downloads_launch_gate.rs
  modified:
    - src-tauri/src/steamlaunch_dispatch.rs
    - src-tauri/src/main.rs
    - src-tauri/crates/gamelib-downloads/src/element.rs
    - src-tauri/crates/gamelib-steamlib/src/session.rs
    - src/backend/storeManagers/steam/router/steamRouter.ts
    - src/backend/storeManagers/steam/session/installShims.ts
    - src/backend/storeManagers/steam/session/installReplies.ts
    - src/backend/storeManagers/steam/session/launchShims.ts
    - src/backend/storeManagers/steam/session/launchReplies.ts
    - src/backend/storeManagers/steam/gameSessionState.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts

key-decisions:
  - "A gate whose session was cancelled (sidecar EOF or exit) answers Stop; every other gate failure launches"
  - "The queue's live run for an app is the head of a running queue when that head is the app's Steam element"
  - "The steamlaunchRoute TS shim is deleted: the gate was its last caller and the schedule refuses a shim row with no caller"

patterns-established: []

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "A bridged launch with a pending update asks; Update now queues one attended update element and the play arm answers not launched"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src-tauri/src/downloads_launch_gate.rs#update_now_queues_one_attended_update_and_the_play_arm_answers_not_launched"
        status: pass
    human_judgment: true
    rationale: "Proved over scripted ports. The native dialog over a real bridged game with a real pending update has not been run."
  - id: D2
    description: "A dismissal and any gate failure launch; concurrent plays of one app share one gate; a non-bridge route and a launch-without-Steam title skip it"
    requirement: STO-04
    verification:
      - kind: unit
        ref: "src-tauri/src/downloads_launch_gate.rs#tests (21 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "In-flight excludes a native run that was stopped"
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs#native_in_flight_live_excludes_a_stopped_run"
        status: pass
    human_judgment: false
  - id: D4
    description: "No TypeScript gate, prompt shim or prompt parser remains, and the schedules hold"
    verification:
      - kind: unit
        ref: "npx jest src/backend/__tests__ src/backend/sidecar (7919 passed, 1 skipped); pnpm codecheck"
        status: pass
    human_judgment: false

duration: 10min
completed: 2026-12-17
status: complete
actuals:
  tokens: 29105
  tasks: 3
  commits: 4
plan_head_before: 213c5f72d34f049347b0bd011c97992fe935cb48
plan_head_after: 154215a67bb2eb8f511dce7188d662bb40eea76c
---

# Phase 93 Plan 19: Bridge launch update gate in Rust Summary

**The "update before you play" check for bridged Steam games runs in the shell in front of `steamlaunch_play`, reading and enqueueing into the Rust download queue, and the TypeScript gate is deleted.**

## Accomplishments

- `downloads_launch_gate.rs` decides from the queue snapshot and the native in-flight mirror, runs the existing prompt plan and answer ops in process, shows the three-button question through the funnel's dialog port and queues the update on Update now.
- Deleted `bridgeLaunchUpdateGate.ts`, its test, the two prompt shims, the two reply parsers, `updateGatesInFlight` and the gate's schedule rows.

## Task Commits

1. **Task 1: the gate in Rust** - `7e2f49ca2f` (feat)
2. **Task 2: delete the TS gate** - `c576a3fe5e` (refactor)
3. **Task 3: close the schedule rows** - `c3807c3d77` (test)
4. **Shell source-file list** - `154215a67b` (fix)

## Decisions Made

- A cancelled session stops the launch. The TS gate could not reach Play once its sidecar was gone; in Rust the registry opens a fresh session after a sidecar EOF, so "dismissal means Play anyway" alone would have launched for nobody.
- `build_update_element` takes the queue time as a fourth argument, so its output is fixed in tests.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A read for a live, un-aborted native run**
- `Owner::native_in_flight` is true for a stopped run too. Added `Owner::native_in_flight_live` with a test (`session.rs`, `golden_poll_events.rs`). The mirror already carried the aborted mark, so no TS push change was needed. Commit `7e2f49ca2f`.

**2. [Rule 3 - Blocking] `steamlaunchRoute` lost its last caller**
- The schedule refuses a shim row with no `usedBy`. Deleted the shim, `parseRouteAnswer` and its schemas, rows and cases. The one-shim-per-op assertion is now eight ops (all but `steamlaunch_route`), and the two bridge floors dropped by exactly what was deleted (9 to 8 files, 8 to 6 rows). Commit `c3807c3d77`.

**3. [Rule 3 - Blocking] Tests and lists outside `files_modified`**
- `steamFlows` and `skeletonFlows` no longer answer a route read before Play, `steamInstallPortComplete` no longer lists the deleted file, a comment in `golden_launch.rs` names the new owner (`c576a3fe5e`), and `main.rs`'s shell source-file list names the new module (`154215a67b`).

**Total deviations:** 3 auto-fixed, all blocking. No change of scope beyond code orphaned by the deletion.

## Issues Encountered

- Four shell bin tests fail, the same four that fail on main (todo `2026-12-17-three-shell-test-reds-left-by-97-3`). 1716 pass.
- Cargo ran in the worktree's own target dir, per the executor brief, instead of the plan's `CARGO_TARGET_DIR`.

## Known Stubs

None.

## Not verified live

No real bridged game with a pending update was launched. The native dialog, the notice and the queued update running to completion belong with the D-09 live checks 93-20 records.

## Next Phase Readiness

- `steaminstall_update_prompt_plan`, `steaminstall_update_prompt_answer` and `steamlaunch_route` are still in the sidecar's `rustInvoke` contract with no TS sender.
- The `93` member of the schedules' `deletedBy` union is left for 93-22, as planned.

## Self-Check: PASSED

- `src-tauri/src/downloads_launch_gate.rs` exists; `bridgeLaunchUpdateGate.ts` is absent.
- Commits `7e2f49ca2f`, `c576a3fe5e`, `c3807c3d77`, `154215a67b` are ancestors of HEAD.
