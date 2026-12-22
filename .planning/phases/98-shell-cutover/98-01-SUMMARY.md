---
phase: 98-shell-cutover
plan: 01
subsystem: ipc
tags: [native-router, app-shell, clipboard, app-management, rust, tauri, sidecar-cutover]

requires:
  - phase: 98-shell-cutover
    provides: plans 98-02 and 98-03 re-dated the schedule rows, so the walk floors this plan lowers are exact (neither left a row or floor for 98-01)
provides:
  - NativeHost::app_call(AppOp, args) seam and a closed AppOp enum (ClipboardRead, ClipboardWrite) that later 98 plans extend
  - src-tauri/src/app_shell_native.rs with five native app-shell channels
  - clipboardReadText, clipboardWriteText, getMaxCpus, getAppManagementStatus and openAppManagementSettings answered by the Rust router; the sidecar registers none of them
affects: [98-05, 98-06, 98-07, 98-08, 98-09, 98.1, 98.5]

channels_made_native:
  invoke: [clipboardReadText, getMaxCpus, getAppManagementStatus]
  send: [clipboardWriteText, openAppManagementSettings]
appop_variants_added: [ClipboardRead, ClipboardWrite]
files_kept_with_reason: []
sidecar_served_renderer_channels_after_plan: 100

actuals:
  tokens: 34000
  tasks: 3
  commits: 2
plan_head_before: 33fcc2f863b89e05125cac22a02900fea3270523
plan_head_after: bedb2ccfb32c7324ad88c0b9676cd77214dc6b50

tech-stack:
  added: []
  patterns:
    - "Native handlers reach the app only through NativeHost::app_call with a closed AppOp enum; the default body answers app:not-ready so existing fakes compile unchanged"
    - "A probe that touches the machine is a pure function generic over injected resolve/write/unlink/log closures, so each TS test case is one Rust test with no CrossOver"

key-files:
  created:
    - src-tauri/src/app_shell_native.rs
    - .planning/phases/98-shell-cutover/deferred-items.md
  modified:
    - src-tauri/src/native_router.rs
    - src-tauri/src/main.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/common/types/ipc/appShell.ts
    - src/common/types/ipc/settings.ts
    - src/common/types/ipc/channelSchemas.ts
    - src/common/types/ipc/index.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/sidecar/appShellFlowRegistration.ts
    - src/backend/sidecar/settingsFlowRegistration.ts
  deleted:
    - src/backend/sidecar/clipboardFlowRegistration.ts
    - src/backend/sidecar/__tests__/clipboardFlows.test.ts
    - src/backend/appshell/appManagement.ts
    - src/backend/appshell/__tests__/appManagement.test.ts
    - src/common/types/ipc/clipboard.ts

key-decisions:
  - "clipboardReadText runs its host call on spawn_blocking (the plugin's read must not run on the main thread); getAppManagementStatus runs the whole probe on one plain thread because the engine's cx-resolve op refuses a tokio runtime context"
  - "A clipboard write failure surfaces as one fixed error string; the plugin's error text is dropped so clipboard text can never reach a log line"
  - "The App Management log lines carry the POSIX error code word only (EPERM, EACCES, ...), never a path"
  - "openAppManagementSettings decides macOS with cfg!(target_os) passed into a function that takes is_macos, so both arms are tested on any host"
  - "appshell/appManagement.ts was deleted: the raw importer pass (git grep) found only appShellFlowRegistration.ts and its own test"

requirements-completed: [RET-01]

coverage:
  - id: D1
    description: "NativeHost::app_call seam with a closed AppOp enum; clipboardReadText answered natively and absent from the sidecar (tracer)"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell app_shell_native native_router (64 passed); npx jest nativeChannelOwnership flowRegistrationCensus (green)"
        status: pass
    human_judgment: false
  - id: D2
    description: "clipboardWriteText, getMaxCpus, getAppManagementStatus and openAppManagementSettings answered natively, case for case with the deleted TS tests"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "app_shell_native::tests (one test per appManagement.test.ts case, write/cap/open/cpu tests) and the manifest vector test over all five channels"
        status: pass
    human_judgment: false
  - id: D3
    description: "The tree builds, the sidecar boots with the remaining registrations, and every pin the deletions moved is green"
    requirement: RET-01
    verification:
      - kind: integration
        ref: "pnpm build:sidecar; pnpm smoke:sidecar (PASS); npx jest src/backend/__tests__ src/backend/sidecar/__tests__ + router dirs; npx jest --selectProjects Meta (3009 passed); pnpm backend-di-ceilings (PASS); cargo clippy ratchet (PASS)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A real clipboard read, clipboard write, App Management probe against a real CrossOver bundle, and the System Settings link behave as before in the running app"
    requirement: RET-01
    verification: []
    human_judgment: true
    rationale: "The plugin and OS calls (clipboard, TCC, System Settings) cannot run under unit tests; the sub-phase's live gate exercises them."

duration: ~35min
completed: 2026-12-18
status: complete
---

# Phase 98 Plan 01: Five app-shell pass-through channels go native Summary

**A closed `AppOp` seam on `NativeHost::app_call` lets the Rust router reach the app, and `clipboardReadText`, `clipboardWriteText`, `getMaxCpus`, `getAppManagementStatus` and `openAppManagementSettings` are now answered by `app_shell_native.rs` with no sidecar registration.**

## What was done

- **Task 1 (tracer), `b515576596`:** `AppOp` enum and `NativeHost::app_call` (default answers `app:not-ready`), `AppNativeHost::app_call` mapping `ClipboardRead` / `ClipboardWrite` to the existing `rpc_clipboard_*` bodies. `app_shell_native::clipboard_read_text` answers `""` for a failed read or any non-string answer and logs one fixed native-path line once per boot. Manifest entry, `NativeAsync` type, regenerated contract, TS handler and zod entry deleted, `clipboardFlows.test.ts` reduced to an absence test. Verified end to end before expansion.
- **Task 2, `bedb2ccfb3`:** the other four channels, in `app_shell_native.rs`:
  - `clipboardWriteText` (send, one string, capped at 1,000,000 UTF-16 units like the zod schema) reaches `AppOp::ClipboardWrite` on the `app-shell` slice worker.
  - `getMaxCpus` answers `available_parallelism`, or 1 when the OS cannot say.
  - `getAppManagementStatus` is a pure probe generic over resolve/write/unlink/log closures; one Rust test per `appManagement.test.ts` case (not-needed off macOS and with no CrossOver, granted at the exact probe path, denied for EPERM, unknown for other errors with no unlink, granted when only the unlink fails with a warning).
  - `openAppManagementSettings` hands exactly `APP_MANAGEMENT_SETTINGS_URL` to the host's `open_url` on macOS (through the same short-lived thread `openExternalUrl` uses) and records nothing elsewhere.
  - TS side deleted: the four handlers, their zod entries, `clipboardFlowRegistration.ts` (and its `handlers.ts` call), `appshell/appManagement.ts` and its test, `ipc/clipboard.ts`.
- **Task 3, no commit (nothing left to change):** `pnpm build:sidecar`, `pnpm smoke:sidecar` PASS, Meta project (3009 passed, 0 failed), backend and sidecar jest, `pnpm backend-di-ceilings` PASS, clippy ratchet PASS.

**Sidecar-served renderer channels after this plan: 100** (237 renderer channels minus 118 native invokes minus 19 native sends; 105 before).

## Pins moved with the deletions

| Pin | Before | After |
| --- | --- | --- |
| `electronReachLedger` `ENTRY_POINTS` | held `clipboardFlowRegistration.ts` | entry dropped (visited floor 225 held, never lowered) |
| `ipcDomainCensus` registration files / declaration total | 13 / 294 | 12 / 294 (five channels moved to `native.ts`, net 0) |
| `flowRegistrationCensus` rows | clipboard 1+1, appShell 6+14, settings 7+1 | clipboard row gone, appShell 5+13, settings 6+1 |
| `flowRegistrationCensus` registrations floor / module floor | 84 / 13 | 82 / 12 (measured: 87 -> 82) |
| `testContainment` | listed `clipboardFlows.test.ts` | entry dropped |
| DI shards | `appshell.json` and `sidecar-tests-flows-4.json` had entries for the deleted tests | entries deleted; `settingsFlows` (6) and `appShellFlows` (10) unchanged |
| 14 non-test `src/backend` walk floors | 351 | 350 (the walk read 352 at HEAD: 98-04's `onlineMonitorOracle/harness.ts` joined it first) |
| `moduleStateCensus` / `DEFAULT_MIN_BACKEND_FILES` | 278 | 276 |
| `portSliceGate.BACKEND_FILES_FLOOR` | 284 | 282 |
| `nativeSeamPortComplete` / `steamServicesPortComplete` scan floors | 1205 / 1103 | 1204 / 1101 |
| `diPhaseGates` nonTestSources (66.1 and 66.3) / flow registrations | 277 / 15 | 275 / 14 |
| `bootSourceShape` registrations / `structuralContainment` os-mock declarers | 15 / 18 | 14 / 17 |
| `appShellImportGate`, `gameDetailsImportGate` sidecar file floor | 39 | 38 |
| `gameDetailsImportGate` settings sha256 and channel set | 8 channels | 7 channels (`getMaxCpus` left; digest re-pinned with a history line) |

Every floor was lowered only to the exact measured count and only for the files this plan deleted.

## Deviations from Plan

**1. [Rule 3 - Blocking] `cargo fmt --all --check` fails at HEAD on files this plan does not own**
- **Found during:** Task 1 verify
- **Issue:** the chain `pnpm gen:ipc-contract && ... && cargo fmt --all --check` cannot go green: rustfmt wants to rewrite the generated `ipc_contract.rs`, `main.rs` and `downloads_dispatch.rs`, and formatting the generated file makes `check:ipc-contract` stale. Not caused by this plan.
- **Fix:** ran `rustfmt --check --edition 2021` on the two Rust files this plan writes (clean) and left the others as they were; logged in `deferred-items.md`.
- **Commits:** `b515576596`, `bedb2ccfb3`

**2. [Rule 3 - Blocking] Pins the plan did not list turned red and were moved in the same commit**
- **Found during:** Task 2 jest runs
- **Issue:** `flowRegistrationCensus` (registrations and module floors, the appShell and settings rows), `gameDetailsImportGate` (settings sha256 and the channel set), `appShellImportGate` and `gameDetailsImportGate` (sidecar file floor), `bootSourceShape`, `structuralContainment`, `diPhaseGates`, `nativeSeamPortComplete`, `steamServicesPortComplete`, `portSliceGate` and the `main.rs` `SHELL_SOURCE_FILES` lists (which must name `app_shell_native.rs`; Task 1 had missed this, so the fix landed in Task 2's commit).
- **Fix:** each updated to the measured value with a dated comment naming 98-01 (see the table above).
- **Commit:** `bedb2ccfb3`

**3. [Rule 3 - Blocking] `ipc/clipboard.ts`, `channelSchemas.ts` and `ipc/index.ts` edited**
- **Issue:** removing the last two clipboard zod entries left `clipboard.ts` empty and its imports dangling.
- **Fix:** deleted `clipboard.ts` and its two imports (the plan listed `clipboard.ts` but not these two); `dialogClipboard.test.ts` keeps its name and now covers the dialog schema only.
- **Commit:** `bedb2ccfb3`

**4. [Rule 3 - Blocking] `cargoFeatures.test.ts` lockfile crate-name pin lacked `gamelib-app`**
- **Issue:** 98-04 added the in-repo `gamelib-app` crate and did not add it to `EXPECTED_LOCKFILE_CRATE_NAMES`, so `src/backend/__tests__` was red before this plan touched anything. It is a workspace member, not a new external crate, so there is no supply-chain question.
- **Fix:** added `"gamelib-app"` in alphabetical order, the same one-name edit 93-02 made for `gamelib-downloads`.
- **Commit:** `bedb2ccfb3`

**Total deviations:** 4 (all Rule 3). **Impact:** no design change; the extra edits are pins and floors that track the files this plan deleted, plus 98-04's missed lockfile pin.

## Issues Encountered

- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine (1759 shell tests pass, this one fails). The file is untouched by this plan and the test does not reach 98 code. Logged in `deferred-items.md`.

## Things to know for the next plans

- `appState.writeClipboardText` (`backend/host/appState.ts`) and the `RUST_CLIPBOARD_*` rustInvoke channels now have no sidecar caller. They were left in place (their own tests and the generated rust_dispatch arms still reference them); the sub-phase that retires the sidecar's `appState` (98.5) should delete them with the `clipboard_write_text` / `clipboard_read_text` dispatch arms.
- `AppOp` currently has two variants. 98-05 onwards add theirs (store embed, dialogs, notify, relaunch, wake lock) and an arm in `AppNativeHost::app_call`; a handler that runs the host call must do it off the main thread.
- The engine op behind the App Management probe (`engine_cx_resolve_bin_dir`) refuses a tokio runtime context: run it on `on_plain_thread`, never `spawn_blocking`.
- Floors: the non-test `src/backend` walk reads 350 now; the census walk reads 276; `meta/backendDiCeilings.cjs` `DEFAULT_MIN_BACKEND_FILES` is 276.

## Known Stubs

None.

## Threat Flags

None. The five channels were already renderer-reachable through the sidecar; the renderer allow-list is unchanged and no Tauri capability was added (T-98-01 to T-98-03 mitigations are in `app_shell_native.rs` and its tests).

## Self-Check: PASSED

- FOUND: src-tauri/src/app_shell_native.rs; ABSENT as intended: clipboardFlowRegistration.ts, appshell/appManagement.ts
- FOUND commits: b515576596, bedb2ccfb3
- Acceptance criteria re-run: clipboardReadText manifest entry 1, `fn app_call` 2, no `getAppManagementStatus` / `openAppManagementSettings` / `getMaxCpus` registrations in the two flow files, electronReachLedger has no clipboard entry
