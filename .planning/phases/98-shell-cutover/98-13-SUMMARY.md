---
phase: 98-shell-cutover
plan: 13
subsystem: ipc
tags: [sidecar-ledger, rustinvoke, orphan-census, row-census, generated-contract, rust, tauri, ts-deletion, phase-close]
status: complete

requires:
  - phase: 98-shell-cutover
    provides: 98-01 to 98-12 (every channel native in 98, the TS each orphaned deleted, the native and sidecar-served channel lists in the generated contract); 98-02 and 98-03 (the Phase 99 todo for check 4; the schedule rows re-dated off 98)
provides:
  - the sidecar-served ledger (tracer): the 57 channels left on the sidecar, each owned by 98.1 (32), 98.2 (13), 98.3 (5) or 98.4 (7), proved equal to the generated contract in both directions
  - 33 rustInvoke channels retired on both sides (constant, zod schema, unbounded entry, shell arm, generated variant and Args struct): 299 to 266 channels and arms, 314 to 281 transport constants
  - the rustInvoke orphan census (a channel constant with no non-test caller and no owner fails; a stale owner entry fails), with 47 pre-existing orphans owned by 98.1, 98.2, 98.3 and 98.5
  - the 98 row census: no schedule row in 35 schedule and port-complete files is dated 98 (one planted fixture allowed)
  - the three Phase 98 todos name their 98.x owners
  - D-01 to D-13 recorded below

ledger_by_owner:
  "98.1": 32
  "98.2": 13
  "98.3": 5
  "98.4": 7
  total: 57

retired_channels: 33
orphans_owned_later:
  "98.1": 2
  "98.2": 18
  "98.3": 20
  "98.5": 7
  total: 47

new_rust_invoke_channels: []

key-files:
  created:
    - src-tauri/src/sidecar_served_ledger.rs
    - src-tauri/src/inprocess_args.rs
    - src/backend/__tests__/rustInvokeOrphanCensus.test.ts
    - src/backend/__tests__/phase98RowCensus.test.ts
  modified:
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/main.rs
    - src/backend/__tests__/tauriShellSource.test.ts

key-decisions:
  - "The orphan census treats common/types/sidecarTransport.ts, common/types/ipc/rustInvoke.ts and backend/sidecar/sidecarRpc.ts as declaring files, so a constant named only there is an orphan; the plan's twelve launch-path orphans are visible only that way"
  - "In-process decodes the native handlers still need moved verbatim into src-tauri/src/inprocess_args.rs when the generated XArgs structs went with their channels; a handler nothing calls was deleted, not kept"
  - "Owners for the 47 pre-existing orphans were assigned by family: the todo's twelve to 98.2 and fourteen to 98.3 as it names them, the same-family leftovers beside them, the wine ones to 98.1, and the Humble, wiki, steamlib enrichment and Steam window ones to 98.5 (removing the sidecar ends the rustInvoke wire)"
  - "The ledger and the store-embed wire fixture were kept: the Rust store_embed_wire_contract_* tests still guard the parsers the native handlers use"
  - "No floor was lowered: no schedule row, registration or walked backend file was deleted by this plan"

session_note: "98-13 done: phase 98 is fully executed (13 of 13 plans) and awaits verification. The sidecar serves 57 channels (98.1 x32, 98.2 x13, 98.3 x5, 98.4 x7). 33 rustInvoke channels retired; 47 pre-existing orphans are owned by 98.1, 98.2, 98.3 and 98.5. Pre-existing red: cargo fmt on three shell files and the steamlaunch delete-route test."

metrics:
  tasks: 3
  files_changed: 39
  insertions: 1334
  deletions: 1683

actuals:
  tokens: 24000
  tasks: 3
  commits: 3

commits: 3
plan_head_before: 00c077622640bd250270e679260a930dae8dd883
plan_head_after: ba275078d6aec99ead4d875a3ddb329d8d93d21e
requirements-completed: []
---

# Phase 98 Plan 13: Sidecar-served ledger, rustInvoke orphan retirement and the 98 row census Summary

The close of Phase 98 proves what the sidecar still serves (57 channels, each with a 98.x owner, equal to the generated contract in both directions), retires the 33 rustInvoke channels the cutover left with no sender, and holds the rest (47 pre-existing orphans) behind an owned-later census so a new orphan cannot appear unannounced.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | 88ca4bb96a | `sidecar_served_ledger.rs`: 57 owned rows, six tests (set equality both ways, owner vocabulary, no duplicates, D-08 and D-13 owners, a planted extra and a dropped row both fail) |
| 2 | e86b57833e | 33 channels retired on both sides, `inprocess_args.rs`, host wrappers and handlers nothing calls deleted, `rustInvokeOrphanCensus.test.ts`, every pin moved |
| 3 | ba275078d6 | `phase98RowCensus.test.ts`, the three todos' owner sections, `PHASE_97_ROWS_FLOOR` note |

## The ledger (Task 1, tracer)

`RENDERER_CHANNELS` (232) minus `NATIVE_INVOKE_CHANNELS` (138) minus `NATIVE_SEND_CHANNELS` (37) is 57. The measured set equals the plan's owner table exactly (98.1 x32, 98.2 x13, 98.3 x5, 98.4 x7), so there is no reconciliation difference. `SIDECAR_SERVED` is a `(channel, owner)` table in `src-tauri/src/sidecar_served_ledger.rs`; the test reads the generated contract and fails if a channel is on one side only.

## Retired channels (33)

`RUST_CLIPBOARD_READ_TEXT`, `RUST_CLIPBOARD_WRITE_TEXT`, `RUST_DIALOG_OPEN`, `RUST_DIALOG_SAVE`, `RUST_ENGINE_DIALOG_DISPLAYED`, `RUST_STEAMBRIDGE_DIALOG_DISPLAYED`, `RUST_ENGINE_SET_ONLINE`, `RUST_INFO_OVERRIDES_{GET,GET_ALL,SET,ATTACH}`, the ten `RUST_STORE_EMBED_*`, `RUST_GOG_{CHANGE_PINNED_STATUS,EXTRA_INFO,LAUNCH_OPTIONS}`, `RUST_LEGENDARY_{GAME_INFO,EXTRA_INFO,LAUNCH_OPTIONS,CHANGE_INSTALL_PATH}`, `RUST_NILE_{CHANGE_INSTALL_PATH,CHANGE_VERSION_PINNED_STATUS}`, `RUST_INFO_RECENT_ADD`, `RUST_INFO_RECENT_REMOVE`, `RUST_INFO_UMU_GET`.

Counts: rustInvoke channels 299 to 266, shell arms 299 to 266, transport `RUST_*` exports 314 to 281. The generated contract and snapshot were regenerated (`pnpm check:ipc-contract` clean).

## ORPHANS_OWNED_LATER (47)

Pre-existing channels with no non-test caller that stay on the wire until their owner removes the code behind them:

- **98.1 (2):** `RUST_WINE_VALID`, `RUST_WINE_DISCOVER_CROSSOVER`.
- **98.2 (18):** the twelve launch-path channels the todo names (`RUST_ENGINE_LAUNCH_SELECT`, `RUST_ENGINE_LAUNCH_END`, `RUST_KNOWNFIX_LAUNCH_OVERRIDES`, `RUST_LAUNCH_SETUP_ENV_VARS`, `..._WRAPPER_ENV_VARS`, `..._WRAPPERS`, `..._KNOWN_FIX_ENV`, `RUST_LAUNCH_VERIFY_WINE_PREFIX`, `RUST_LAUNCH_PREPARE`, `..._PREPARE_WINE_BEGIN`, `..._PREPARE_WINE_FINISH`, `RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH`) plus `RUST_KNOWNFIX_APPLY_REGISTRY`, `RUST_KNOWNFIX_REPORT_DETECTED`, `RUST_KNOWNFIX_RESOLVE_OVERLAY_ENV`, `RUST_LEGENDARY_APPLY_MAC_ARCH`, `RUST_LEGENDARY_GAMES_LIST`, `RUST_LEGENDARY_LIBRARY_INIT`.
- **98.3 (20):** the fourteen hand-off channels (`STEAMINSTALL_UPDATE_PROMPT_PLAN`, `..._ANSWER`, `STEAMLAUNCH_ROUTE`, `GOG_REDIST_QUEUE_ELEMENT`, `STEAMINSTALL_DELETE_CANCELLED`, `..._QUEUE_HEAD_INSTALLED`, `KNOWNFIX_FETCH_REMOTE`, `GOG_INSTALL`, `GOG_UPDATE`, `GOG_APPLY_MAC_ARCH`, `LEGENDARY_INSTALL`, `LEGENDARY_UPDATE`, `NILE_INSTALL`, `NILE_UPDATE`) plus `STEAMINSTALL_HANDOFF`, `..._PRESCREEN`, `..._READ_ACF_INSTALLDIR`, `..._RESUME`, `..._UNINSTALL_NATIVE`, `..._UPDATE_NATIVE`.
- **98.5 (7):** `RUST_HUMBLE_ACTION_OPEN`, `..._POST`, `..._CLOSE`, `RUST_INFO_WIKI_GET`, `RUST_STEAMLIB_APPLY_ENRICHMENT`, `RUST_STEAMLIB_INSTALL_SET`, `RUST_STEAM_WINDOW_RAISE`.

`rustInvokeOrphanCensus.test.ts` (9 tests) fails when a constant gains no caller and has no entry, or an entry has a caller or no longer exists (stale).

## Decision record (D-01 to D-13)

- **D-01, D-02, D-03:** not implemented in 98; owned by 98.4 (quit path, download prompt, running-game choices). `git diff --stat 5578e7789e` over `quitHandler.ts`, `terminate_veto.rs` and the quit flow is empty.
- **D-04, D-05, D-06, D-07:** not implemented in 98; owned by 98.4 (links). `protocol.ts`, `single_instance.rs` and `single_instance/` unchanged since `5578e7789e` (the same diff is empty).
- **D-08:** not implemented in 98. The release check and changelog, login background and Snap warning are 98.4's and Reset GameLib is 98.2's; the ledger holds `getLatestReleases`, `getCurrentChangelog`, `getLoginBackground`, `frontendReady` and `resetHeroic` with those owners (a test pins it).
- **D-09:** no feature was dropped in 98. Deliberate behaviour changes: the notify log line no longer echoes the renderer's title (98-05); `checkDiskSpace` on unix tests writability, not existence, and a probe that cannot measure answers zero figures with the real writability (98-08); a failed `getInstallInfo` read logs under the runner's own category, Nile not Gog (98-11); the Steam bridge head's dialog raise happens only when GameLib hid the window (98-06); the online monitor refuses an unknown status string by a closed enum (98-04); changeInstallPath for Steam logs one fixed warning the TS no-op did not (98-12); `setGameMetadataOverride` logs fixed lines under the Backend prefix with no app name, title or art value (98-10).
- **D-10:** implemented by 98-05 (the five dead channels deleted on both sides); the ledger and contract hold none.
- **D-11:** honoured: every plan frontmatter says `autonomous: true`; the one live gate is 98.5's.
- **D-12:** implemented by 98-02 (check 4 re-homed to the Phase 99 todo `2026-12-17-phase-99-finished-list-survives-an-upgrade.md`).
- **D-13:** not implemented in 98; owned by 98.3 (Steam Move and Verify as they are). Kill and repair are on the ledger with owner 98.3.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The plan's acceptance grep counts 56 ledger rows, the file holds 57**
- **Found during:** Task 1. The pattern `[A-Za-z-]+` for a channel name excludes digits, so `toggleVKD3D` is missed. The real count, and the contract's, is 57. No change to the ledger; the grep, not the ledger, was wrong.

**2. [Rule 3 - Blocking] `sidecarRpc.ts` is a declaring file for the orphan census**
- **Found during:** Task 2. With it counted as a live caller the census found 54 orphans and missed the twelve launch-path ones the plan names; excluding it (as the plan intends) gives 77 before retirement. `RUST_INVOKE_KIND` is not a channel and is excluded explicitly (`NOT_A_CHANNEL`).

**3. [Rule 3 - Blocking] The generated `XArgs` structs went with their channels, native handlers still decode them**
- **Found during:** Task 2 (cargo errors in `gog_dispatch.rs`, `legendary_dispatch.rs`, `nile_dispatch.rs`, `game_native.rs`, `dialogs.rs`). Fix: `src-tauri/src/inprocess_args.rs` holds 27 hand-owned copies of the strict decodes, wired into `SHELL_SOURCE_FILES` and `SHELL_SOURCE_PARTS`.

**4. [Rule 1 - Bug] More went than the plan listed**
- `RUST_DIALOG_SAVE` and the clipboard write wrapper (`appState.writeClipboardText`, `dialogs.showOpenDialog` and `showSaveDialog`) had no caller once their channels went, so they were deleted with them; handlers nothing called (`rpc_dialog_save`, `rpc_info_recent_add`, `rpc_info_umu_get`, `rpc_info_overrides_get`, `rpc_info_overrides_attach`) were deleted rather than kept dead.

**5. [Rule 3 - Blocking] Tests that pinned retired channels moved with them**
- `tauriShellSource.test.ts` (arm count 299 to 266 with a dated comment, the retired arms removed from `preExistingArms`, the clipboard arm tests now assert the arm is gone), `rustInvokeSchemas.test.ts` (channel count), `rustInvokeChannel.test.ts` (second sample is `RUST_MAIN_WINDOW_HIDE`), `dialogOptionForwarding.test.ts`, `gog/legendary/nile ChannelParity` (retired ops added to the native-only and in-process-only tables; counts 26 to 23 and 17 to 15), `gog/nile ShimSchedule` (shimless lists), `steamFlows.test.ts` (Test D, which drove the retired recent-add channel, removed with a note), `steamRouter.test.ts` (the recent-add branch). The store-embed wire fixture is kept, only its header was rewritten.

**6. [Judgment] Owners of the 47 pre-existing orphans were assigned by family**
- Listed in the section above; the 98.5 default reasoning is "removing the sidecar ends the rustInvoke wire". Review if a different owner is wanted.

**7. [Note] Floors unchanged**
- `PHASE_97_ROWS_FLOOR` re-measured 240 (seven files); walk floors (`BACKEND_FILES_FLOOR` 337 in ten files) and `REGISTRATIONS_FLOOR` 43 are not lowered because this plan deleted no walked backend file, schedule row or registration. A dated 98-13 line was added to the `PHASE_97_ROWS_FLOOR` comment.

## Check results

- `cargo test --bin gamelib-shell`: 1935 passed, 1 failed, 2 ignored. The failure is pre-existing (below).
- `cargo test -p gamelib-app`: all binaries ok (49, 1, 5, 17, 3 passed).
- Full jest (`npx jest`): 1033 suites passed, 1 failed, 3 skipped; 22669 tests passed, 1 failed, 30 skipped. The one failure, `steam/bridge/__tests__/helperIntegration.test.ts` ("REPORT_VERSION logs NOVER ..."), is a 100 ms stderr-timing assertion that fails under full-suite load; it passes alone (67/67), and this plan changed nothing under `steam/bridge`.
- `pnpm codecheck` clean; `pnpm check:ipc-contract` clean; `pnpm backend-di-ceilings` PASS (jestMock=862, 230 files); `pnpm find-deadcode` PASS (301 baselined findings); clippy ratchet PASS; `pnpm planning-gates` 13/13; `pnpm build:sidecar` and `pnpm smoke:sidecar` PASS; `rustfmt --check --edition 2021` clean on every Rust file this plan wrote or edited; prettier `--check` clean over the TS and JSON paths written.

## Pre-existing failures (not from this plan, not touched)

1. `cargo fmt --all --check` is red on `src-tauri/src/{ipc_contract.rs, main.rs, downloads_dispatch.rs}` (the generated file and two shell files); the files this plan wrote are checked with `rustfmt --check --edition 2021`.
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine.

## Left alone on purpose

- `classifyFolderTarget`, `isLaunchableBundle` and `OPEN_PATH_BUNDLE_EXTENSIONS` in `src/backend/sidecar/openPolicy.ts` are dead helpers; owned by 98.5 or the operator, not deleted here.
- `"src/backend/testUtils/filesOracle/harness.ts": 1` in `meta/backendDiCeilings/sidecar-tests-flows-2.json` stays as instructed (the oracle harness file still exists; its ceiling entry is not this plan's to change, listed here for 98.5 or the operator).
- `src/backend/__tests__/steamLaunchPortComplete.test.ts` is the one file that keeps a planted `deletedBy: 98` literal (the 97 census's negative fixture).
- Three stale comments naming deleted store-embed TypeScript remain in `StoreEmbedSuppressionContext.tsx` and `useStoreEmbedHost.ts`; comment-only, left.

## Decisions (for STATE; not recorded by the executor by operator instruction)

- The 57 sidecar-served channels are owned 98.1 x32, 98.2 x13, 98.3 x5, 98.4 x7, pinned by `sidecar_served_ledger.rs`.
- 33 rustInvoke channels retired; the in-process decodes native code still needs live in `inprocess_args.rs`.
- 47 pre-existing orphans are listed with owners in `rustInvokeOrphanCensus.test.ts`; a new orphan fails the census.
- No schedule row is dated 98; `phase98RowCensus.test.ts` holds it.

## Known Stubs

None.

## Threat Flags

None. The plan removed wire surface (33 channels) and added none.

## Self-Check: PASSED

Files found: `src-tauri/src/sidecar_served_ledger.rs`, `src-tauri/src/inprocess_args.rs`, `src/backend/__tests__/rustInvokeOrphanCensus.test.ts`, `src/backend/__tests__/phase98RowCensus.test.ts`. Commits found: `88ca4bb96a`, `e86b57833e`, `ba275078d6`.
