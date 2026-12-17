---
phase: 93-download-manager
plan: 22
subsystem: downloads
tags: [rust, tauri, sidecar, ipc, deletion, install-observer, easydl]

requires:
  - phase: 93-download-manager
    provides: 'the Rust download manager and its in-process install observer (93-04, 93-17); the TypeScript queue deletion (93-21)'
provides:
  - 'no progress or awaiting-user frame from a runner crate to the sidecar; the install observer is the only progress path the stall watchdog has'
  - 'no deletedBy-93 schedule row, no downloadFile, no easydl dependency'
  - 'the three gates left red by wave 9 are green'
affects: [98]

tech-stack:
  added: []
  patterns:
    - 'runner-crate golden replays assert progress and awaiting-user through gamelib_engine::testing::observe_installs_on_this_thread'

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-engine/src/testing.rs
    - src-tauri/crates/gamelib-gog/src/progress_sink.rs
    - src-tauri/crates/gamelib-gog/src/setup.rs
    - src-tauri/crates/gamelib-legendary/src/progress_sink.rs
    - src-tauri/crates/gamelib-nile/src/game/progress_sink.rs
    - src-tauri/crates/gamelib-nile/src/setup.rs
    - src-tauri/src/steaminstall_dispatch.rs
    - src/backend/sidecar/handlers.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/utils.ts
    - package.json
    - pnpm-lock.yaml

key-decisions:
  - 'Every retired frame had only the watchdog listener as its subscriber, so all six were deleted with their schemas, bus events and listeners (T-93-44); the observer call in each crate stays.'
  - 'Channels that have no TypeScript sender were not retired here. They are named below and left for Phase 98.'
  - 'removeFolder and resolveFolderToRemove had no production caller left and were deleted, so nonSteamDeleteGate now has no allowlist.'

patterns-established:
  - 'A crate test that needs install events installs a thread-local RecordingInstallObserver and runs on a current-thread runtime.'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'the watchdog-only progress and awaiting-user frames are gone on both sides and the runner crates still report to the install observer'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-gog -p gamelib-legendary -p gamelib-nile -p gamelib-engine; pnpm check:ipc-contract; rendererAllowList.test.ts'
        status: pass
    human_judgment: false
  - id: D2
    description: 'downloadFile, easydl and the cancel-delete helper are gone'
    requirement: STO-04
    verification:
      - kind: unit
        ref: 'npx jest src/backend src/common meta (620 suites passed, 3 skipped); pnpm find-deadcode; pnpm codecheck'
        status: pass
    human_judgment: false
  - id: D3
    description: 'installs still show progress and are still stopped by the stall watchdog in the running app'
    requirement: STO-04
    verification: []
    human_judgment: true
    rationale: 'needs a real install; covered by the phase live-checks todo, not run by this plan'

duration: 38min
completed: 2026-12-17
status: complete
commits: 3
plan_head_before: 4b58b8f24973cb86cd26aca5191a5a9c40e0c234
plan_head_after: 1fa35aa884658b38bf79304ab2c298ce2782a5e2
actuals:
  tokens: 75908
  tasks: 2
  commits: 3
---

# Phase 93 Plan 22: Delete the watchdog-only frames, downloadFile and easydl Summary

**The runner crates and the Steam install dispatcher now report progress only to the in-process install observer, and the last of the TypeScript download path (six sidecar frames, `downloadFile`, `easydl`) is deleted.**

## Performance

- Started 2026-12-17T06:18Z, finished 2026-12-17T06:57Z
- 2 tasks plus the three carried red gates
- 98 files changed, 456 insertions, 3624 deletions (before this summary)

## Task Commits

1. **Task 1: retire the watchdog-only frames and close the deletedBy-93 rows** - `fc18fede10`
2. **Task 2: `downloadFile`, easydl, the cancel-delete helper** - `7b1af63e60`
3. **Carry-forward: the three gates left red by wave 9** - `1fa35aa884`

## Verification

- `npx jest src/backend src/common meta`: 620 suites passed, 3 skipped, 15624 tests passed, 32 skipped. One earlier run of the same tree had a single failure in `depotPortComplete.test.ts` (forbidden-symbol scan); it passed alone and in the following full run, and the cause was not found.
- `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm backend-di-ceilings`, `pnpm find-deadcode`: pass.
- `cargo test` for gamelib-engine, gamelib-gog, gamelib-legendary, gamelib-nile, gamelib-steaminstall and gamelib-downloads: pass.
- `cargo test --bin gamelib-shell`: 1717 passed, 4 failed. The four are the failures already red on main (`2026-12-17-three-shell-test-reds-left-by-97-3.md`) and were not touched.
- `meta/knip-baseline.txt` needed no change: find-deadcode passes against it once the three findings were fixed in code.

## Deviations from Plan

### Auto-fixed Issues

1. **[Rule 3 - Blocking] Runner-crate tests asserted on the deleted frames.** The golden replays and stub tests of the three crates counted sidecar frames. Added `observe_installs_on_this_thread` and `RecordingInstallObserver` to `gamelib-engine/src/testing.rs`, converted the tests, and renamed the `*-sidecar-frames` delta keys to `*-observer-calls`. One nile stub test moved to a current-thread runtime so the thread-local observer sees its events. Commit `fc18fede10`.
2. **[Rule 1 - Bug] `sendProgressUpdate` would have kept emitting a bus event with no listener.** Removed the emit and the `progressUpdate-*` and `installAwaitingUser-*` event keys. `legendaryrust/__tests__/flows.shims.test.ts` tested only the deleted listener and was deleted. Commit `fc18fede10`.
3. **[Rule 3 - Blocking] File-walk floors.** Four deleted backend modules took several anti-vacuity walks below their floors; each floor was lowered to the measured count with a dated comment. Commits `fc18fede10`, `1fa35aa884`.
4. **[Rule 3 - Blocking] Gates tied to the deleted helpers.** `nonSteamDeleteGate.test.ts` allowlisted `removeFolder`; it now asserts no raw recursive delete at all. `utils.test.ts` lost its `removeFolder` cases, the oracle harness lost its `stubDownloadFile` cases, and three jestMock baselines were lowered. Commit `7b1af63e60`.

Files outside the plan's `files_modified` list were touched for these four reasons and for the carry-forward gates.

## Left for Phase 98

These sidecar rustInvoke channels have no TypeScript sender. They were not retired here and are still in the contract:

- From wave 8: `steaminstall_update_prompt_plan`, `steaminstall_update_prompt_answer`, `steamlaunch_route`
- From wave 9: `gog_redist_queue_element`, `steaminstall_delete_cancelled`, `steaminstall_queue_head_installed`, `knownfix_fetch_remote`, `gog_install`, `gog_update`, `gog_apply_mac_arch`, `legendary_install`, `legendary_update`, `nile_install`, `nile_update`

Phase 98 should retire them on both sides and drop them from the `SHIMLESS_CHANNELS` lists. The D-17 bridge hand-off (`downloadsBridgeRun`, `downloadsBridgeCancel`, `downloads_run_settled`) stays scheduled for 98.

## Carry-forward closed

- `steamInstallProgressWire.test.ts` deleted with `installProgressFrames.ts`.
- `rustTestWorkflow.test.ts`: the mutation anchored on the old step name, which 93-02 had extended with `gamelib-downloads`.
- `downloadHandOff.test.ts` needs none of its five module mocks; the stale `downloadQueueFlows.test.ts` baseline entry is dropped.
- `hostSteamDepotOs` and `sideloadGameInfoFixture` deleted; `DownloadQueueInfo` is no longer exported.
- 93-VALIDATION.md rows for 93-18, 93-19, 93-21 and 93-22 turned green.

## User Setup Required

None.

## Next Phase Readiness

The last plan of Phase 93. The live checks in `.planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md` were not run by this plan.

## Self-Check: PASSED

The three commits are ancestors of HEAD and this file exists.
