---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 19
subsystem: steam-bridge
tags: [steam-bridge, boot, sidecar, helper-registry, di, test-services]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-17: every production read of the TS helper registry moved to the Rust steambridge_helper_* shims; the quit dialog's hosting read is steambridgeHelperHosting"
provides:
  - "bootstrap.ts without the bridge-helper-registry boot step, requireBridgeHelpers and the createSteamApiPinResolver wiring"
  - "BootServices, ManagerDeps (and the managerDeps pick) and the store-manager deps without bridgeHelpers"
  - "testServices.ts without the bridgeHelpers default; testUtils/testBridgeHelpers.ts deleted"
affects: [96-21 (deletes the helper TS files and retires the two helper oracles), 96-26 (rig dead-export cleanup)]

actuals:
  tokens: 3400
  tasks: 2
  commits: 2
plan_head_before: 1f8ef03316cb55288f5abefc203e95930b72f178
plan_head_after: a9200a773ba9140af5642f7dcedaee9564f154f2
commits: 2

tech-stack:
  added: []
  patterns:
    - "A removed boot service leaves the BOOT_STEP_NAMES literal, the step, its require-helper, the destructure/missing-name lists in both services builders and the boot test's field census in one change"

key-files:
  created: []
  modified:
    - src/backend/sidecar/bootstrap.ts
    - src/backend/services/types.ts
    - src/backend/services/managerDeps.ts
    - src/backend/storeManagers/index.ts
    - src/backend/sidecar/__tests__/bootstrap.test.ts
    - src/backend/testUtils/testServices.ts
    - src/backend/sidecar/__tests__/playtimeQueueBootDrain.test.ts
    - src/backend/storeManagers/__tests__/createStoreManagers.test.ts
  deleted:
    - src/backend/testUtils/testBridgeHelpers.ts

key-decisions:
  - "No other boot step moved: the removed step sat between steam-anonymous-client and stores, so the remaining order is unchanged"
  - "The two residual `bridgeHelpers` greps outside storeManagers/steam/bridge/ are intentional and stay: the helper-spawn oracle's own private registry (retired in 96-21 with the helper files) and bridgeHelperStops.test.ts's negative guard (`not.toContain('bridgeHelpers')`)"

requirements-completed: [STM-04]

duration: 12 min
completed: 2026-12-10
---

# Phase 96 Plan 19: Take the TS bridge-helper registry out of the sidecar Summary

**The sidecar boots without the TS helper registry: the `bridge-helper-registry` step, `requireBridgeHelpers`, the pin-resolver wiring and every `bridgeHelpers` service/dep member are gone, so the Rust registry (96-04) is the only one and 96-21 can delete the helper files outright.**

## Importer pass (D-03, run first)

`grep -rn "bridgeHelpers\|createBridgeHelperRegistry\|requireBridgeHelpers\|createTestBridgeHelpers\|createSteamApiPinResolver\|BridgeHelperSlice\|BridgeHelperRegistry" src meta`, hits outside `storeManagers/steam/bridge/helper*.ts`, `bridge/steamApiPin.ts` and their own `__tests__`:

- `sidecar/bootstrap.ts` (imports, `requireBridgeHelpers`, step name, the step, the service destructures and missing-name lists, the `createStoreManagers` call): changed.
- `services/types.ts` (imports, ManagerDeps and BootServices members), `services/managerDeps.ts` (pick and builder), `storeManagers/index.ts` (deps type and pass-through): changed.
- `testUtils/testServices.ts` (two defaults + import), `testUtils/testBridgeHelpers.ts`: changed / deleted.
- `sidecar/__tests__/bootstrap.test.ts` (field census; title "thirty-seven" to "thirty-six"), `sidecar/__tests__/playtimeQueueBootDrain.test.ts`, `storeManagers/__tests__/createStoreManagers.test.ts`: changed.
- `__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts` (builds its own registry to drive the real helper code, `bridgeHelpers: registry` is a helper-deps field), `testUtils/steamBridgeOracle/helperRig.ts` (comment only): helper family, retired/deleted by 96-21 and 96-26; not edited here.
- `storeManagers/steam/__tests__/bridgeHelperStops.test.ts:187`: a negative guard that the three stop sites never name `bridgeHelpers`; kept.

## Accomplishments

- Task 1 (tracer): boot without the registry. `bootstrap.test.ts`'s census loses exactly the `bridgeHelpers` field. The quit handler still answers its hosting question through `steambridgeHelperHosting` (`quitHandler.test.ts`, `quitTeardownWiring.test.ts`, `diPhaseGates.test.ts` green). Tracer verified end-to-end before the expansion task.
- Task 2: test services and the two tests that named the registry no longer carry it; `testBridgeHelpers.ts` is deleted.
- Extra check: `pnpm build:sidecar` + `pnpm smoke:sidecar` PASS (built, started, READY, exited 0 on stdin EOF).

## Verification

- Task 1 jest (4 suites, 192 tests) passed; `pnpm codecheck` clean; prettier clean (bootstrap.ts needed one `prettier --write` after the deletion).
- Task 2: the three named suites passed; `pnpm exec jest src/backend`: 592 suites passed, 4 skipped, 13850 tests passed, 0 failed; `pnpm codecheck` clean; prettier clean.
- Acceptance: `grep -c bridgeHelpers bootstrap.ts` = 0; `grep -c helperRegistry services/types.ts` = 0; `testBridgeHelpers.ts` absent. The plan's second Task 2 grep (`bridgeHelpers` in `src/backend` outside `storeManagers/steam/bridge/`) lists two lines, the intentional ones named above (the retired-in-96-21 oracle's private registry and the negative guard); no production file and no test service names the registry.

## Deviations from Plan

**1. [Process] `testBridgeHelpers.ts` deletion landed in the Task 1 commit**
- **Found during:** Task 1 commit. The `git rm` was staged in the working tree before Task 1 was committed, so it rode along in `e1f8d5d1bb`; `testServices.ts` (Task 2 file) was therefore still importing the deleted file at that one intermediate commit. Task 2's commit restores a compiling tree. No behaviour impact.

Otherwise: None - plan executed as written. No auto-fixes, no auth gates.

## Known Stubs

None.

## Threat Flags

None. T-96-46 (quit path) mitigated: the quit tests run green; T-96-47 (two registries) mitigated by the importer pass above.

## Self-Check: PASSED

- `src/backend/testUtils/testBridgeHelpers.ts` absent; commits `e1f8d5d1bb` and `a9200a773b` are ancestors of HEAD.
