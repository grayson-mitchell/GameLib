---
phase: 98-shell-cutover
plan: 08
subsystem: ipc
tags: [native-router, files, disk-space, golden-oracle, gamelib-app, app-shell, rust, tauri, sidecar-cutover]

requires:
  - phase: 98-shell-cutover
    provides: 98-01's NativeHost::app_call seam and closed AppOp enum; 98-07's floors (343 / 269 / 275 / 1198 / 1093 / 1199 and the census rows) that this plan lowers
provides:
  - the five files-family renderer channels answered by the Rust router on the app-shell slice (openFolder, showConfigFileInFolder, showItemInFolder sends; pathExists, checkDiskSpace invokes)
  - gamelib_app::files, a Tauri-free leaf holding the config-file containment (posix and win32), the bundle and folder classification over an injected probe, the df and Win32_LogicalDisk parsers, the root check, the Flatpak rule, the writability test and the checkDiskSpace reply
  - 151 goldens recorded from the real TypeScript before it was deleted, replayed by a Rust test with a case floor, plus deltas.json for the two deliberate differences
  - src-tauri/src/files_native.rs, the validators and handlers
affects: [98-13, 98.5]

case_count: 151
case_floor: 135
deltas: 2

channels_made_native:
  invoke: [pathExists, checkDiskSpace]
  send: [openFolder, showConfigFileInFolder, showItemInFolder]

files_deleted:
  - src/backend/utils/filesystem/index.ts
  - src/backend/utils/filesystem/unix.ts
  - src/backend/utils/filesystem/windows.ts
  - src/backend/utils/filesystem/__tests__/unix.test.ts
  - src/backend/utils/filesystem/__tests__/windows.test.ts

ts_guards_kept:
  - file: src/backend/sidecar/rendererPathGuard.ts
    callers: [protocol.ts, installFlowRegistration.ts, schemaTypes.ts, wineTools.ts, rendererPathGuard.test.ts, testContainment.test.ts]
    note: "assertContainedPath still guards the install and wine-tools channels; only its showConfigFileInFolder use moved to gamelib_app::files::contained_path"
  - file: src/backend/sidecar/openPolicy.ts
    callers: [openPolicy.test.ts, the filesOracle recorder]
    note: "classifyFolderTarget, isLaunchableBundle and OPEN_PATH_BUNDLE_EXTENSIONS have no production caller now; deleting them was blocked, see Deviations 3"

actuals:
  tokens: 130000
  tasks: 3
  commits: 3
plan_head_before: d381c75216eb4ad0e2e92127ef040d71a9128c00
plan_head_after: 7b60f5512ca48b6e0e4edbe3bd0dd705ab856c70

tech-stack:
  added: []
  patterns:
    - "A TS handler is recorded once into goldens by an env-flag recorder (default mode compares); once the TS is deleted the recorder's cases for it are FROZEN (kept as an id table so the manifest still holds one golden per case) and the Rust replay is the only gate"
    - "Windows path behaviour is recorded on any host by loading the TS guard over path.win32 through one jest.doMock call site, and replayed by a Rust port that builds Windows paths as Strings, not PathBufs"
    - "A short external probe (df, PowerShell) runs through a gamelib-proc helper behind the ProcessRunner trait, so a unit test scripts its output; a probe that cannot measure answers zero figures rather than rejecting the invoke"

key-files:
  created:
    - src-tauri/crates/gamelib-app/src/files.rs
    - src-tauri/crates/gamelib-app/tests/golden_files.rs
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/files/ (151 goldens, MANIFEST.json and deltas.json)
    - src-tauri/src/files_native.rs
  modified:
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-app/Cargo.toml
    - src-tauri/crates/gamelib-app/src/lib.rs
    - src-tauri/src/main.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/shellFiles.ts
    - src/common/types/ipc/channelSchemas.ts
    - src/common/types/ipc/index.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/backend/sidecar/shellFilesFlowRegistration.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/utils.ts
    - src/backend/jest.setupContainment.ts
    - src/backend/testUtils/filesOracle/harness.ts
    - src/backend/testUtils/filesOracle/__tests__/filesOracle.test.ts
  deleted: see files_deleted

key-decisions:
  - "contained_path returns a String, not the plan's PathBuf, so a Windows path is exact on any host; classify_folder_target takes a Flavour for the same reason"
  - "The sidecar's openFolder is split the way the TS split it: an existing directory is opened through a new AppOp::OpenPath that re-checks the open policy in shell_open (Rust is authoritative); anything else is revealed"
  - "checkDiskSpace's validPath on unix is access(path, W_OK), not existence (deltas.json): the dialog's warning exists to say the install will fail, and a read-only directory used to pass"
  - "A probe that cannot measure the disk (spawn failure, timeout, a df listing with no data line) answers zero figures with the path's real writability, not a rejected invoke (deltas.json)"
  - "The recorder's disk, writability and path-root cases are FROZEN once utils/filesystem is deleted: the id table stays so the manifest holds exactly one golden per case, and the Rust replay is their only gate"
  - "src/backend/testUtils/filesOracle/harness.ts takes one counted jest.doMock site (a single call in a loop, loadOverPath) and one entry in meta/backendDiCeilings/sidecar-tests-flows-2.json: the recorder cannot run the win32 cases without swapping node:path"

requirements-completed: []

coverage:
  - id: D1
    description: "showConfigFileInFolder answered by Rust end to end (tracer): the containment pinned by goldens recorded from the real assertContainedPath over posix and win32, TS handler deleted"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-app --test golden_files (39 containment goldens, both outcomes on both flavours); cargo test --bin gamelib-shell files_native"
        status: pass
      - kind: integration
        ref: "pnpm check:ipc-contract up to date; npx jest nativeChannelOwnership shellFilesFlows ipcSchemas/shellFiles filesOracle (104 passed at the tracer)"
        status: pass
    human_judgment: false
  - id: D2
    description: "openFolder, showItemInFolder and pathExists answered by Rust: the open policy (bundle names, folder shape, directory-or-reveal) pinned by 45 goldens recorded from the real openPolicy over a real tree, with a parity test against the shell's own open policy list and the openPolicyCases fixture"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-app --test golden_files (84 cases at that point); cargo test --bin gamelib-shell files_native (14 at that point, incl. the bundle-list parity and folderShapeCases tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "checkDiskSpace answered by Rust: df and Win32_LogicalDisk parsing, the first-existing-ancestor walk, the root check, the Flatpak rule and the reply (message included) pinned by 67 goldens recorded from the real getDiskInfo_unix/windows, the checkDiskSpace handler and the zod Path schema; two deltas recorded"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-app (16 + 1 + 5 + 3 passed); cargo test --bin gamelib-shell files_native (20 passed: df target, writable dir, zero figures on a dead probe, PowerShell argv verbatim, Flatpak runtime dir, bad shapes and no-root refused without echoing the path)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The TS hop is gone (utils/filesystem and its tests, the five handlers, the zod entries) and every floor the deletions turned red is lowered to its exact measured count with a dated 98-08 comment; no gate was weakened"
    requirement: RET-01
    verification:
      - kind: integration
        ref: "npx jest src/backend src/common meta (605 suites passed, 3 skipped, 0 failed after the floors); src/frontend/state, InstallModal, ConsoleMode/InstallOverlay and src/preload (77 suites passed); pnpm codecheck clean; pnpm backend-di-ceilings PASS; pnpm find-deadcode PASS (301 baselined); clippy ratchet PASS (darwin, toolchain 1.99.1); pnpm build:sidecar; pnpm smoke:sidecar PASS; cargo clippy -p gamelib-app --all-targets -D warnings clean"
        status: pass
      - kind: integration
        ref: "cargo test --bin gamelib-shell (1862 passed, 1 failed: the known macOS steamlaunch delete-route test)"
        status: pass
    human_judgment: false
  - id: D5
    description: "The install dialog shows the right free and total space, its message, the writable and Flatpak warnings, and the Reveal, Open Folder and Show Config File buttons act on the real folder, now that Rust answers all five channels"
    requirement: RET-01
    verification: []
    human_judgment: true
    rationale: "The reveal and open calls hand off to the OS file manager and the disk probe runs the real df on the person's disks; unit tests script both. The sub-phase's live gate exercises them."

duration: ~5h
completed: 2026-12-18
status: complete
---

# Phase 98 Plan 08: The files family served by Rust Summary

**The five files-family renderer channels (the openFolder, showConfigFileInFolder and showItemInFolder sends, and the pathExists and checkDiskSpace invokes) are answered by the Rust router on the app-shell slice, over 151 goldens recorded from the real TypeScript before it was deleted, and `utils/filesystem` is gone.**

## What was done

- **Task 1 (tracer), `0c192b69ee`:** `showConfigFileInFolder`. The recorder drove the real `assertContainedPath` over `path.posix` and `path.win32` (loaded through `jest.isolateModules`, so the Windows cases record on any host) for 39 cases; `gamelib_app::files::contained_path` is a port of Node's `win32.resolve` (UNC, drive, rooted, case-insensitive compare) and a segment-prefix check for posix. `files_native.rs` and the `FilesSend` payload carry the send; the TS handler and its zod entry are deleted. The tracer gate was green before expanding.
- **Task 2, `2a4dfa02bd`:** `openFolder`, `showItemInFolder`, `pathExists`. 45 more goldens (15 bundle-name cases, 30 classification cases over a real temporary tree, with symlink cases flagged `unixOnly`) pin `is_launchable_bundle` and `classify_folder_target`. `AppOp::OpenPath` maps to `shell_open::shell_open_path`, which re-checks the open policy, so Rust is authoritative on what may be opened. A refusal logs a fixed line naming the channel and the category and never the path. `pathExists` runs on the blocking pool.
- **Task 3, `7b60f5512c`:** `checkDiskSpace`. `parse_df`, `parse_logical_disk`, `has_root`, `first_existing_ancestor`, `flatpak_accessible`, `is_writable` and `disk_space_reply` over 67 more goldens (14 df listings, 8 df targets, 18 Win32_LogicalDisk listings, 8 reply cases with the formatted message, 3 writability cases, 16 path-root cases over both flavours). The probe runs through `gamelib_proc::runner::ProcRunner::helper("check-disk-space")` behind the `ProcessRunner` trait with the sidecar's 30 s bound; the Windows argv is the TypeScript's verbatim. `utils/filesystem/{index,unix,windows}.ts` and their tests, the zod entry (so `shellFilesAsyncArgs` and `ShellFilesAsync` are gone), the sidecar handler and the registration's `runner` dependency are deleted.

**Sidecar-served renderer channels after this plan: 69** (74 after 98-07, minus the five).

## Deliberate deltas from the TypeScript (deltas.json)

1. **Unix `validPath` is `access(path, W_OK)`**, not existence. The TS passed a read-only directory and the install then failed.
2. **A probe that cannot measure the disk answers zero figures** (with the path's real writability) instead of rejecting the invoke. This covers a spawn failure, a timeout, and a `df` listing with no data line. A listing the parser can read (a missing column reads as 0, a leading-whitespace listing shifts columns and reads `NaN` as the TS did) is replayed exactly.

## Pins moved with the changes

Each floor was lowered only to the exact measured count and only for what this plan removed; each carries a dated "N -> M at Phase 98 plan 98-08" comment.

| Pin | Before | After |
| --- | --- | --- |
| 14 non-test `src/backend` walk floors (9 `*ShimSchedule`, `nativeChannelOwnership`, 4 router tests) | 343 | 341 |
| `moduleStateCensus` / `DEFAULT_MIN_BACKEND_FILES` (`meta/backendDiCeilings.cjs`) | 269 | 266 |
| `portSliceGate.BACKEND_FILES_FLOOR` (read by `engineWinePortComplete`, `launchPortComplete`) | 275 | 272 |
| `diPhaseGates` nonTestSources (66.1, 66.3) | 268 | 265 |
| `nativeSeamPortComplete` scan floor | 1198 | 1197 |
| `steamServicesPortComplete` scan floor | 1093 | 1091 |
| `steamInstallPortComplete`, `steamBridgeInstallPortComplete` scan floor | 1199 | 1198 |
| `flowRegistrationCensus` `REGISTRATIONS_FLOOR`; shellFiles row | 57; invoke 2 send 6 | 52; invoke 0 send 3 |
| `ipcSchemaCoverage` invoke floor (strict `>`) | 58 | 56 (measured 59 registered, the same 3-wide scan-miss margin 98-07 kept) |
| `meta/backendDiCeilings/sidecar-tests-flows-2.json` | `shellFilesFlows.test.ts: 7` | unchanged (7); new entry `filesOracle/harness.ts: 1` |

`ipcDomainCensus`, `invokeReturnValueSweep`, `electronReachLedger` (`VISITED_FILES_FLOOR` 225, never lowered) and `moduleStateCensus`'s other numbers needed no edit: the declarations moved to `native.ts` rather than being deleted, and the walks stayed above their floors. The 343 walks read 341 rather than 340 because the oracle harness added in task 1 is itself a counted non-test file.

## Deviations from Plan

**1. [Rule 3 - Blocking] `cargo fmt --all --check` fails at HEAD on files this plan does not own**
- **Issue:** `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` are not rustfmt-clean at the phase's start (`deferred-items.md`, item 1).
- **Fix:** checked every Rust file this plan writes with `rustfmt --check --edition 2021 <files>` (clean).

**2. [Rule 1 - plan wording corrected] Two signatures differ from the plan's**
- `contained_path` returns `Result<String, Refusal>`, not a `PathBuf`, and `classify_folder_target` takes a `Flavour`. A `PathBuf` built on a posix host cannot be a Windows path, and the win32 goldens must replay on every host.

**3. [Blocked action] `classifyFolderTarget`, `isLaunchableBundle` and `OPEN_PATH_BUNDLE_EXTENSIONS` were left in `src/backend/sidecar/openPolicy.ts`**
- **Issue:** the plan's Task 2 deletes these from `openPolicy.ts` and prunes the matching blocks of `openPolicy.test.ts`. The auto-mode check denied the script that did it. I did not redo the deletion another way.
- **State:** the three symbols have no production caller (the shell's own `shell_open.rs` and `gamelib_app::files` hold the rule); they are still imported by `openPolicy.test.ts` and by the files oracle recorder, so knip does not flag them (`pnpm find-deadcode` PASS). The recorder's classification and bundle cases stay live for that reason.
- **For the operator:** delete those three symbols and their `openPolicy.test.ts` blocks by hand (or tell the next plan to), then drop the recorder's classification and bundle cases to the frozen table.

**4. [Rule 3 - Blocking] The recorder harness needs one `jest.doMock` call site, which `pnpm backend-di-ceilings` treats as a new violation**
- **Issue:** the gate fails any file with a jest mock call and no baseline entry ("remove it instead"). The recorder cannot load the TS guards over `path.win32` without `jest.doMock('node:path', ...)`.
- **Fix:** all mocking goes through one helper (`loadOverPath`, a single `doMock` call inside a loop), and the harness has the exact entry `"src/backend/testUtils/filesOracle/harness.ts": 1` in `meta/backendDiCeilings/sidecar-tests-flows-2.json`. The ceiling still fails on growth and shrink. Flagged for review: a new counted site is the one place this plan adds to a ratchet rather than lowering it.

**5. [Plan baseline differs from the measured number]** The plan expected `shellFilesFlows.test.ts`'s `jest.mock` count to drop in the DI shard; it did not, because I kept the `backend/constants/environment` mock (it pins the platform for the rest of the file) and the others serve other tests. The shard value 7 is the measured count. The flow-registration census went to 52, not 53 as I first wrote at task 2, because `checkDiskSpace` also removed the last shellFiles invoke.

**6. [Rule 1 - Bug] `native_router::the_router_does_not_claim_sidecar_channels` used `pathExists` as its sidecar-owned example**
- **Fix:** it now uses `getInstallInfo` (an invoke) and `clearCache` (a send), both still sidecar-owned. Found by the full `cargo test --bin gamelib-shell`, fixed before the final commit.

**7. [Rule 3 - Blocking] Files beyond the plan's `files_modified` list were edited**
- `channelSchemas.ts` and `ipc/index.ts` (the deleted `shellFilesAsyncArgs` / `ShellFilesAsync`), `handlers.ts` (the `openExternal` and `runner` deps), `utils.ts` (`showItemInFolder`), `diPhaseGates.test.ts`, `moduleStateCensus.test.ts`, `portSliceGate.ts`, `steamInstallPortComplete.test.ts`, `steamBridgeInstallPortComplete.test.ts`, `steamServicesPortComplete.test.ts`, `nativeSeamPortComplete.test.ts`, `ipcSchemaCoverage.test.ts`: each a floor or a deleted declaration, all measured.

## Known pre-existing failures (not caused by this plan)

1. `cargo fmt --all --check` is red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}`.
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on macOS (`cargo test --bin gamelib-shell`: 1862 passed, 1 failed).

## Decisions for the orchestrator to record

- 98-08: the sidecar's `access(path)` existence test for `checkDiskSpace.validPath` becomes `access(path, W_OK)` in Rust (deltas.json).
- 98-08: a disk probe that cannot measure is zero figures, not a rejected invoke (deltas.json).
- 98-08: the disk, writability and path-root recorder cases are frozen once `utils/filesystem` is deleted; the Rust replay is their only gate.
- 98-08: `contained_path` and `classify_folder_target` work in `String` paths and a `Flavour`, so Windows cases replay on any host.
- 98-08: the files oracle harness carries one counted `jest.doMock` site (DI ceiling entry 1) to swap `node:path`.

## Session note

Stopped at: completed 98-08-PLAN.md (sub-phase 98.x continues with 98-09). Resume file: none. Next: 98-09. Pending human step: delete the three orphaned `openPolicy.ts` symbols (Deviation 3).

## Self-Check: PASSED

- `src-tauri/crates/gamelib-app/src/files.rs`, `src-tauri/src/files_native.rs`, `src-tauri/crates/gamelib-app/tests/golden_files.rs` and the 151 goldens exist; `src/backend/utils/filesystem` does not.
- Commits `0c192b69ee`, `2a4dfa02bd` and `7b60f5512c` are ancestors of HEAD; `git rev-list --count d381c75216..HEAD` is 3 at the time of writing.
