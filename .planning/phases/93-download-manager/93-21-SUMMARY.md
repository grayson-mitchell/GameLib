---
phase: 93-download-manager
plan: 21
subsystem: download-manager
tags: [deletion, download-queue, shims, routers, delete-gate]

requires:
  - phase: 93-15
    provides: the Rust post-run steps (shortcuts, GOG macOS arch check) the deleted router members used to run
  - phase: 93-17
    provides: the Rust queue as the only download manager
  - phase: 93-18
    provides: the retired TS-side frames
provides:
  - 'no TypeScript download queue, no oracle harness, gated by downloadPortComplete.test.ts'
  - 'backend/downloads/updateElement.ts (relocated)'
  - '`Game` without install/update; SteamRouterGame keeps both with SteamUpdateOverwrites (D-17, until 98)'
affects: [93-22, 98]

actuals:
  tokens: 116000
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 43eaf14de0
plan_head_after: 69e8404f7d9499a13a23bd875795301fb58720b6

tech-stack:
  added: []
  patterns:
    - 'a shim schedule names the channels whose TS shim is gone in SHIMLESS_CHANNELS, so channel coverage stays an equality'

key-files:
  created:
    - src/backend/__tests__/downloadPortComplete.test.ts
    - src/backend/downloads/updateElement.ts
  modified:
    - src/common/types/game_manager.ts
    - src/backend/stores/createStores.ts
    - src/backend/storeManagers/gog/router/gogRouterGame.ts
    - src/backend/storeManagers/legendary/router/legendaryRouterGame.ts
    - src/backend/storeManagers/nile/router/nileRouterGame.ts
    - src/backend/storeManagers/sideload/router/sideloadRouterGame.ts
    - src/backend/storeManagers/steam/router/steamRouter.ts
    - src/backend/__tests__/gogShimSchedule.test.ts
    - src/backend/__tests__/legendaryShimSchedule.test.ts
    - src/backend/__tests__/nileShimSchedule.test.ts
    - meta/genStoreTable.ts

key-decisions:
  - 'rustInvoke channel constants with no TS sender stay: the Rust queue calls the ops in process and decodes their arguments with types generated from the zod tuples'
  - 'runnerAbort stays, rescheduled to 98: the sidecar abort forward in bootstrap.ts still calls it'
  - 'the Epic progress listener has its own relocated schedule row, since the install shim row it was wiring of is gone'

requirements-completed: [STO-04]

duration: ~30min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 21: Delete the TypeScript download queue Summary

**The TypeScript download queue, the shims only it called and the four non-Steam TS install/update paths are deleted, behind a port-complete gate; the Rust queue is the only installer for GOG, Epic, Amazon.**

## Task commits

1. **Task 1: delete the TS download queue behind a port-complete gate** - `0084c99362`. `backend/downloadmanager/`, the queue oracle harness and the TS `downloadManager` store registration are gone; `updateElement.ts` moved to `backend/downloads/`. The gate ran red before the deletion (22 failed, 33 passed) and green after. `store/download-manager` stays in the store table through an `EXTRA_ROWS` entry.
2. **Task 2: delete the shims only the TS queue called** - `7e5f42ec26`. `gogRedistQueueElement`, `steaminstallDeleteCancelled`, `steaminstallQueueHeadInstalled` with their two reply parsers, and `fetchRemoteKnownFixes` (with `launchrust/knownFixes.ts`, which held nothing else).
3. **Task 3: drop install/update from the non-Steam routers and `Game`** - `0203b319cd`. The three store `flows.ts` files, the GOG router's `checkMacArch` and the `gogApplyMacArch` shim it alone called are gone, with their tests and rows.
4. **Follow-up** - `69e8404f7d`. `isRunner` lost its only caller with `finishedList.ts` and is deleted.

## Verification

- `npx jest src/backend src/common`: 528 suites passed, 1 skipped; 12781 tests passed, 4 skipped.
- `pnpm codecheck`: clean. `pnpm check:ipc-contract`: up to date. `gameinfo-narrowing-ceiling` and `steam-line-ceiling`: pass.
- `npx jest meta`: one failure, `rustTestWorkflow.test.ts` "rejects a workflow whose step is conditional"; the test and `.github/` are identical to main.
- `pnpm backend-di-ceilings` and `pnpm find-deadcode` are red for reasons that predate this plan; recorded in `deferred-items.md`.
- One bridge `helperIntegration` case failed once inside a wide run and passed on re-run, alone and in the final full run.
- No Rust file is changed, so no cargo run. No live app run.

## Deviations from Plan

**1. [Rule 3 - Blocking] Channel constants kept, schedules list them as shimless.** Deleting a `RUST_*` constant would remove the generated argument decode the in-process Rust ops use. The gog and nile schedules gained `SHIMLESS_CHANNELS`; retirement is carried to 93-22.

**2. [Rule 1 - Dead code] Three removals beyond the named list.** `launchrust/knownFixes.ts` (empty without its shim), `gogApplyMacArch` (only caller was `checkMacArch`) and `isRunner` (only caller was `finishedList.ts`).

**3. [Rule 3 - Blocking] `runnerAbort` not deleted.** `sidecar/bootstrap.ts` still calls it; its row is now `deletedBy: 98`.

**4. [Rule 3 - Blocking] Tests and fixtures outside the listed files.** Store registration fixtures and counts, `genStoreTable.ts` `EXTRA_ROWS`, watchdog cases in `installProgressFrames.test.ts` and `steamInstallProgressWire.test.ts`, the legendary detector case that assumed the install row's wiring, and the walk floors, each lowered to the measured count with a dated comment. `createStores.ts` is under `backend/stores/`, not `backend/services/` as the plan wrote.

## Carry-forward

- 93-22: retire on both sides, or leave by name for 98, the channels with no TS sender: `gog_redist_queue_element`, `steaminstall_delete_cancelled`, `steaminstall_queue_head_installed`, `knownfix_fetch_remote`, `gog_install`, `gog_update`, `gog_apply_mac_arch`, `legendary_install`, `legendary_update`, `nile_install`, `nile_update`. Drop retired ones from the `SHIMLESS_CHANNELS` lists.
- 93-22: `steamInstallProgressWire.test.ts` goes with `installProgressFrames.ts` when the watchdog-only frames are deleted.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: `src/backend/__tests__/downloadPortComplete.test.ts`, `src/backend/downloads/updateElement.ts`
- FOUND as ancestors of HEAD: `0084c99362`, `7e5f42ec26`, `0203b319cd`, `69e8404f7d`
