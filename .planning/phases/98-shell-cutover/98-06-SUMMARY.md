---
phase: 98-shell-cutover
plan: 06
subsystem: ipc
tags: [native-router, dialogs, in-app-dialog, open-dialog, dialog-displayed, hidden-by-gamelib, rust, tauri, sidecar-cutover]

requires:
  - phase: 98-shell-cutover
    provides: 98-01's NativeHost::app_call seam and closed AppOp enum (app_shell_native.rs); 98-05's RelaunchLatch pattern and the 348 / 274 / 280 floors this plan lowers
provides:
  - openDialog answered by the Rust router over a new AppOp::DialogOpen (rpc_dialog_open on the blocking pool), no longer a long-running sidecar channel
  - dialogDisplayed answered by the Rust router, routing an engine ack and a head ack to their handlers in process
  - src-tauri/src/in_app_dialog.rs, the one Rust frame builder and raise rule for an in-app dialog (DialogFrame, RaisePolicy, show, raise_effect, raise_count)
  - the hidden-by-GameLib flag in app_lifecycle.rs (set by every rpc_main_window_hide, cleared by rpc_main_window_raise)
affects: [98.1, 98.2, 98.3, 98.4, 98.5]

channels_made_native:
  invoke: [openDialog]
  send: [dialogDisplayed]
emitter_sites_moved:
  engine: "engine_dispatch.rs ShellEngineUi::show_dialog (5 elements with the ack id; RaisePolicy::Never, the crate raises first)"
  downloads: "downloads_host.rs Dialog (buttons as {text, action?}; keeps its own explicit raise, RaisePolicy::Never)"
  shortcuts: "shortcuts_dispatch.rs dialog_sink (RaisePolicy::Never; dialog_frame deleted)"
  steam_services: "steamsvc_dispatch.rs token_notice (notice_frame returns a DialogFrame; RaisePolicy::Never)"
  steam_bridge: "steambridge_dispatch.rs head raise_for_in_app_dialog -> in_app_dialog::raise_effect(IfHiddenByGameLib); the head's frame is still built inside the gamelib-steambridge crate"
bridge_raise_change: "raise_for_in_app_dialog raised unconditionally; it now raises only when GameLib hid the window, and counts the raise (a quirk fixed in the port, not a parity copy)"
files_deleted:
  - src/backend/sidecar/dialogFlowRegistration.ts
  - src/backend/utils/openDialog.ts
  - src/common/types/ipc/dialog.ts
  - src/backend/sidecar/__tests__/ipcSchemas/dialogClipboard.test.ts
  - src/backend/dialog/displayAck.ts
  - src/backend/dialog/__tests__/displayAck.test.ts
files_kept_with_reason:
  - "src/backend/host/dialogs.ts showOpenDialog: no production caller left (only dialogs.test.ts), kept because the plan keeps host/dialogs.ts and knip raises nothing; its RUST_DIALOG_OPEN rustInvoke arm still exists in Rust. Candidate for the 98.5 sidecar-deletion sweep."
  - "RUST_ENGINE_DIALOG_DISPLAYED and RUST_STEAMBRIDGE_DIALOG_DISPLAYED in sidecarTransport.ts and the two rust_dispatch arms: now unused by TypeScript but owned by 98-13 (tauriShellSource.test.ts)"
sidecar_served_renderer_channels_after_plan: 84

actuals:
  tokens: 24000
  tasks: 3
  commits: 3
plan_head_before: ac71614bc72ae8a3493607938be9920592e48f0d
plan_head_after: 072d55a2a5bfdee7b62af408db713ee9c8251dd3

tech-stack:
  added: []
  patterns:
    - "A native modal call (the OS picker) runs on spawn_blocking over the app_call seam, holds no shutdown registrant (an exit must not wait on a person), and turns every host failure into the renderer's cancel value"
    - "A routing send is a pure function generic over injected owner closures and a logger, so the prefix routing, the drop line and the failure lines are Rust tests with no AppHandle"
    - "A process-wide UI flag is a small struct with an over-the-flag helper per rpc, so the real rpc is pinned by source order and the logic by tests over a local flag"

key-files:
  created:
    - src-tauri/src/in_app_dialog.rs
  modified:
    - src-tauri/src/app_shell_native.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/app_lifecycle.rs
    - src-tauri/src/main.rs
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/engine_dispatch.rs
    - src-tauri/src/downloads_host.rs
    - src-tauri/src/shortcuts_dispatch.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/common/types/ipc/appShell.ts
    - src/common/types/ipc/channelSchemas.ts
    - src/common/types/ipc/index.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/sidecar/appShellFlowRegistration.ts
    - src/backend/host/dialogs.ts
    - src/backend/dialog/dialog.ts
    - src/backend/enginewine/launch.ts
    - src/backend/storeManagers/steam/session/bridgeShims.ts
    - src/backend/testUtils/portSliceGate.ts
    - meta/backendDiCeilings.cjs
  deleted: see files_deleted

key-decisions:
  - "openDialog takes exactly one options object (the sidecar's z.tuple([z.strictObject]) refused [] and the renderer type requires the object), not an optional one as the plan text said; the Rust validator ports the strict key set and every cap, and its accept/reject vectors moved into nativeChannels.json"
  - "The Rust open dialog answers the first path or false; an empty string, an empty list, a cancel, a failed picker and a host that is not ready are all false (as openDialogCallback turned every failure into a cancel); it never rejects once the args are valid"
  - "The picker holds no shutdown registrant: it is open for as long as a person deliberates and an exit must not wait on them"
  - "Engine and download-manager dialogs keep their own explicit raise (the engine crates call raise_main_window before show_dialog; the download host calls it before its frame), so the service is called with RaisePolicy::Never there. Only the Steam bridge head's raise changed to IfHiddenByGameLib. See Deviation 2."
  - "The hidden flag is set only when the hide worked, and cleared at the start of a raise (even one that fails for lack of a window)"
  - "An ack id for no known dialog is dropped with one fixed Info line; the id is never logged, and an owner that refuses is one fixed Warning naming the owner"

requirements-completed: []

coverage:
  - id: D1
    description: "openDialog answered by Rust end to end (tracer): options validated strictly, picker shown on the blocking pool, first path or false, absent from the sidecar and from LONG_RUNNING_CHANNELS"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell app_shell_native (71 incl. 9 openDialog cases) and native_router (42, manifest vectors over the new channel)"
        status: pass
      - kind: integration
        ref: "pnpm check:ipc-contract; npx jest longRunningChannels nativeChannelOwnership flowRegistrationCensus ipcDomainCensus; pnpm build:sidecar; pnpm smoke:sidecar (PASS)"
        status: pass
    human_judgment: false
  - id: D2
    description: "dialogDisplayed answered by Rust: engine: ack to the engine handler, head: ack to the Steam bridge handler in process, any other ack dropped with one fixed line; the TS ack table, its handler, both shims and their schedule rows deleted"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "app_shell_native::tests dialog_displayed cases (routing, drop line without the id, refusing owner, argument shape, source pin of the two in-process callers)"
        status: pass
      - kind: integration
        ref: "npx jest src/backend (engineWineShimSchedule, steamServicesShimSchedule, engineWinePortComplete, steamLaunchPortComplete, launchPortComplete green); pnpm find-deadcode PASS"
        status: pass
    human_judgment: false
  - id: D3
    description: "One Rust in-app dialog service builds the showDialog frame and applies the raise rule; the hidden-by-GameLib flag is set by every rpc_main_window_hide and cleared by rpc_main_window_raise"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "in_app_dialog::tests (7), app_lifecycle::tests (7, incl. a source pin that the real hide and raise go through the process flag)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The engine, downloads, shortcuts, Steam services and Steam bridge emitters go through the service with their frames unchanged"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell engine_dispatch (37), downloads_host (33), shortcuts_dispatch (24), steamsvc_dispatch (52), steambridge_dispatch (87): every pre-existing frame assertion unchanged and green; grep of the five files for a showDialog emit prints 0"
        status: pass
    human_judgment: false
  - id: D5
    description: "Every pin the deletions turned red is lowered to its exact measured count with a dated comment, and no gate was weakened; the clippy ratchet and the whole shell test binary hold"
    requirement: RET-01
    verification:
      - kind: integration
        ref: "npx jest src/backend/__tests__ src/backend/sidecar/__tests__ src/common src/backend/host meta (11620 passed, 0 failed); pnpm backend-di-ceilings PASS; pnpm codecheck clean; clippy ratchet PASS; cargo test --bin gamelib-shell (1822 passed, 1 failed: the known macOS steamlaunch delete-route test)"
        status: pass
    human_judgment: false
  - id: D6
    description: "A real OS file or folder picker held open for minutes answers the chosen path, an in-app dialog raises a window GameLib hid for a launch and not one the user hid, and an engine or head dialog's on-screen ack is logged in the running app"
    requirement: RET-01
    verification: []
    human_judgment: true
    rationale: "The OS picker, a hidden window and a live renderer ack cannot run under unit tests; the sub-phase's live gate exercises them."

duration: ~1h
completed: 2026-12-18
status: complete
---

# Phase 98 Plan 06: The dialogs service served by Rust Summary

**`openDialog` and `dialogDisplayed` are now answered by the Rust router, and one `in_app_dialog.rs` service builds every Rust `showDialog` frame and holds the single raise rule (raise only when GameLib hid the window, counted), with the hide flag set by every Rust and renderer hide.**

## What was done

- **Task 1 (tracer), `e3dbd71077`:** `openDialog` end to end. `AppOp::DialogOpen` dispatches to the existing `rpc_dialog_open`; `app_shell_native::open_dialog` validates the strict options object (the seven known keys, each text at its UTF-16 cap, at most 64 filters of at most 256 extensions, at most 16 known properties), runs the picker under `spawn_blocking`, answers the first path or `false`, and logs the native-path line once. `dialogFlowRegistration.ts`, `utils/openDialog.ts`, `ipc/dialog.ts` and the zod fixture file are deleted; `openDialog` left `LONG_RUNNING_CHANNELS` and the jest pin together (a native invoke has no transport bound, so a picker left open for minutes is no longer dropped by the 60 s bound). The tracer gate (gen and check ipc-contract, cargo tests, jest, codecheck, DI ceilings, prettier) was green before expanding.
- **Task 2, `b8f621e1f1`:**
  - `in_app_dialog.rs`: `DialogFrame` (title, message, kind, buttons as `{text, action?}`, optional ack id; four elements, five with an ack), `RaisePolicy { IfHiddenByGameLib, Never }`, `show` (raise first, then emit, as the TS did), `raise_effect` (the policy as a stored closure) and `raise_count()`.
  - `app_lifecycle.rs`: `HiddenByGameLib` flag; `rpc_main_window_hide` sets it when the hide worked (for the renderer's call and the Rust launch path alike), `rpc_main_window_raise` clears it.
  - `dialogDisplayed` is a native `app-shell` send: an `engine:` id goes to `engine_dispatch::rpc_dialog_displayed`, a `head:` id to `steambridge_dispatch::rpc_steambridge_dialog_displayed`, both in process as `[{ackId}]`; any other id is dropped with one fixed Info line. The TS handler, zod entry, `displayAck.ts` and its test, the `displayAcks` member of `host/dialogs.ts`, the two prefix constants, the two shims (`engineDialogDisplayed`, `steambridgeDialogDisplayed`) with their schedule rows, the bridge-shims case, the survivor row and `appShellFlowRegistration.ts`'s `LAUNCH_SHIM_IMPORTERS` entry are deleted, with the five `appShellFlows.test.ts` cases that drove them.
- **Task 3, `072d55a2a5`:** the engine, download manager, shortcuts and Steam services emitters build their frame with `DialogFrame` and `show` (every existing frame assertion is unchanged and green); `shortcuts_dispatch::dialog_frame` is deleted and `steamsvc_dispatch::notice_frame` returns a `DialogFrame`. The bridge head's `raise_for_in_app_dialog` is `in_app_dialog::raise_effect(IfHiddenByGameLib, ..)`. `in_app_dialog.rs` was added to `main.rs`'s `SHELL_SOURCE_FILES` / `SHELL_SOURCE_PARTS` (a guard test failed without it), and the clippy ratchet was brought back to green (see Deviation 5).

**Sidecar-served renderer channels after this plan: 84** (86 after 98-05, minus `openDialog` and `dialogDisplayed`).

## Pins moved with the changes

Every floor was lowered only to the exact measured count and only for what this plan removed; each carries a dated comment naming 98-06.

| Pin | Before | After |
| --- | --- | --- |
| 14 non-test `src/backend` walk floors (9 `*ShimSchedule`, `nativeChannelOwnership`, 4 router tests) | 348 | 346 after Task 1 (`dialogFlowRegistration.ts`, `utils/openDialog.ts`), 345 after Task 2 (`dialog/displayAck.ts`) |
| `moduleStateCensus` / `DEFAULT_MIN_BACKEND_FILES` | 274 | 272, then 271 |
| `portSliceGate.BACKEND_FILES_FLOOR` | 280 | 278, then 277 |
| `nativeSeamPortComplete` scan floor | 1202 | 1199 |
| `steamServicesPortComplete` scan floor | 1099 | 1096, then 1095 |
| `diPhaseGates` nonTestSources (66.1, 66.3) / flow registrations | 273 / 13 | 271 then 270 / 12 |
| `bootSourceShape` registration files | 13 | 12 |
| `appShellImportGate`, `gameDetailsImportGate` sidecar file floor | 37 | 36 |
| `ipcDomainCensus` `FILES_FLOOR` and the on-disk file count | 12 | 11 (declaration total stays 290: `openDialog` moved to `native.ts`, net 0) |
| `flowRegistrationCensus` | `dialogFlowRegistration.ts` row 1+0; appShell 4+7; floor 69; modules floor 12 | row deleted; appShell 4+6; floor 67; modules floor 11 |
| `steamLaunchPortComplete` `PHASE_97_ROWS_FLOOR` | 243 | 241 (the `engineDialogDisplayed` and `steambridgeDialogDisplayed` rows) |
| `engineWinePortComplete` survivor table / channel calls | 43 rows / 26 | 42 / 25 |
| `launchPortComplete` launch shim schedule rows | 19 | 18 |
| `longRunningChannels` expected set | with `openDialog` | without (the Rust `LONG_RUNNING_CHANNELS` lost the entry in the same commit) |
| `nativeChannelOwnership` `MULTI_REGISTRATION.openDialog` | entry | deleted |
| `meta/backendDiCeilings/sidecar-tests-flows-4.json` | `appShellFlows.test.ts` 10 | 10 (the rewrite removed cases, not `jest.mock` calls; `pnpm backend-di-ceilings` PASS) |

## Deviations from Plan

**1. [Rule 3 - Blocking] `cargo fmt --all --check` fails at HEAD on files this plan does not own**
- **Issue:** `src-tauri/src/ipc_contract.rs` (generated), `main.rs` and `downloads_dispatch.rs` are not rustfmt-clean at the phase's start (`deferred-items.md`, item 1). The plan's verify chains `cargo fmt --all --check`.
- **Fix:** checked every Rust file this plan writes with `rustfmt --check --edition 2021 <files>` (clean) and did not chain the workspace check.

**2. [Rule 1 - plan inconsistency, behaviour kept] Engine and download-manager dialogs keep their unconditional raise**
- **Found during:** Task 3.
- **Issue:** Task 3's `<behavior>` block says "engine and downloads raise through `RaisePolicy::IfHiddenByGameLib`", while its action says "keep each site's raise choice except the bridge". Measured at HEAD, both sites raise unconditionally and through their own explicit call (the engine crates call `ui.raise_main_window()` before `ui.show_dialog(..)` at several call sites, one of them before a native prompt; the download host calls it before its frame), and the existing tests assert that raise ("a dialog raises the main window first and then pushes the error frame"; the engine's `notify, raise, notify` sequence). Making that raise conditional would also change launch prompts that are not in-app dialogs.
- **Fix:** followed the action text: the service is called with `RaisePolicy::Never` at the engine, download, shortcuts and Steam services sites (frames only), and only the bridge head's raise moved to `IfHiddenByGameLib`. The rule lives in the service and is available to every later caller; T-98-16's "applied to every Rust emitter" holds for the in-app raise the service owns, not for the engine crates' separate `raise_main_window` calls. If the owner wants the engine's raise conditional too, the change is one line in `ShellEngineUi::for_app`'s raise sink (`in_app_dialog::raise_effect`).
- **Files:** `engine_dispatch.rs`, `downloads_host.rs`, `shortcuts_dispatch.rs`, `steamsvc_dispatch.rs`.

**3. [Rule 1 - plan text corrected] `openDialog` requires its options object**
- **Issue:** the plan says "one optional options object"; the sidecar's schema was `z.tuple([z.strictObject(...)])` (its fixtures listed `[]` as invalid) and the renderer's type requires the object.
- **Fix:** kept the sidecar's behaviour: exactly one object, `[]` refused, so the move changes no accepted input. The vectors (including the three ported valid ones and the four ported invalid ones) are in `nativeChannels.json`.

**4. [Rule 3 - Blocking] Files beyond the plan's `files_modified` list were edited**
- `src/common/types/ipc/channelSchemas.ts` and `index.ts` (the deleted `dialog.ts` declaration), `src/backend/testUtils/portSliceGate.ts`, `bootSourceShape.test.ts`, `appShellImportGate.test.ts`, `gameDetailsImportGate.test.ts`, `diPhaseGates.test.ts`, `launchPortComplete.test.ts`, `nativeSeamPortComplete.test.ts`, `steamServicesPortComplete.test.ts` (floors each turned red by the deletions, all measured), `engineWinePortComplete.test.ts` beyond the survivor count (the channel-call floor 26 -> 25), `src-tauri/src/main.rs` (the `LONG_RUNNING_CHANNELS` entry and comment, and `SHELL_SOURCE_FILES` / `SHELL_SOURCE_PARTS` for the new module: a guard test requires every shell module there), `ipcSchemas/dialogClipboard.test.ts` (deleted: its only table was `openDialog`'s) and `ipcSchemas/appShell.test.ts` (the `dialogDisplayed` fixture).

**5. [Rule 3 - Blocking] The clippy ratchet had five findings in `app_shell_native.rs`**
- **Issue:** `cargo clippy` produced `redundant_closure` x2, `type_complexity`, `useless_format` and `cloned_ref_to_slice_refs`, none with a ceiling; three were left by 98-05's tests and closure (`app_shell_native.rs` lines from `6c2741c504`) and two were this plan's own.
- **Fix:** fixed all five in the file this plan owns (`log_backend` passed directly, a `Validator` type alias, a plain `to_string`, `slice::from_ref`); the ratchet now passes.

**6. [Deliberate behaviour change] The Steam bridge head's dialog raise is conditional**
- `raise_for_in_app_dialog` raised unconditionally (97.3's port); it now raises only when GameLib hid the window and counts the raise, so a dialog no longer raises a window the user hid themselves. This is a fix in the port, not a parity copy (the TS rule it came from had the condition). The head's own `showDialog` frame is still built inside `gamelib-steambridge` (`head/prod.rs`), outside this plan's scope.

## Known failures (pre-existing at HEAD, not from this plan)

1. `cargo fmt --all --check` red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` (Deviation 1; `deferred-items.md`).
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine (re-confirmed at this plan's HEAD: 1822 passed, 1 failed in the whole `cargo test --bin gamelib-shell`; `deferred-items.md`, item 2).

## Carry-forward

- `in_app_dialog::raise_count()` has no reader yet and carries `#[cfg_attr(not(test), allow(dead_code))]`; the 98.4 quit and boot work reads it.
- `Dialogs.showOpenDialog` in `backend/host/dialogs.ts` has no production caller now; remove it (and its `RUST_DIALOG_OPEN` arm, if nothing else uses it) with the 98.5 sidecar deletion.
- `RUST_ENGINE_DIALOG_DISPLAYED`, `RUST_STEAMBRIDGE_DIALOG_DISPLAYED` and their `rust_dispatch` arms are now unreferenced by TypeScript; 98-13 owns `tauriShellSource.test.ts`, which names them.
- TS dialog callers that 98.1 to 98.4 port (`showDialogBoxModalAuto`) have `in_app_dialog::show` as their one landing place.

## Issues Encountered

- A scripting slip in Task 2 mangled `app_lifecycle.rs`; I restored it with `git checkout` of that one file, which ran the `.husky/post-checkout` hook (`pnpm i` and the helper-binary check). It finished clean and the working tree and `node_modules` were verified intact (jest, tsc and knip all ran afterwards).

## Self-Check: PASSED

- Created: `src-tauri/src/in_app_dialog.rs`, this SUMMARY (verified present).
- Deleted and absent: `dialogFlowRegistration.ts`, `utils/openDialog.ts`, `ipc/dialog.ts`, `dialog/displayAck.ts` and the two deleted tests.
- Commits `e3dbd71077`, `b8f621e1f1`, `072d55a2a5` are ancestors of HEAD; acceptance greps (`"openDialog",` in `main.rs` 0, the TS `'dialogDisplayed'` registration 0, `PHASE_97_ROWS_FLOOR` 241, no `showDialog` emit literal in the five emitter files) hold.
