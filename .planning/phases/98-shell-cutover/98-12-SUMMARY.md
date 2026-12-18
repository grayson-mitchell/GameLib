---
phase: 98-shell-cutover
plan: 12
subsystem: ipc
tags: [native-router, game-details, gamelib-app, app-shell, rust, tauri, sidecar-cutover, goldens, ts-deletion, schedule-census]
status: complete

requires:
  - phase: 98-shell-cutover
    provides: 98-10's game oracle (140 goldens recorded from the real TS routers), `gamelib_app::game` shaping, the `game_native.rs` courier over `RunnerReads`, the frozen-id-table convention; 98-11's three read channels and `deltas.json`; 98-03's rows left at 98 for this plan
provides:
  - isNative answered by Rust for every runner (tracer): the four store rules, Steam through `gamelib_steamlaunch::route::is_native` over its metadata entry
  - isGameAvailable answered by Rust (installed with an existing install path; sideload by platform or executable; Steam enrichment trigger kept)
  - changeInstallPath answered by Rust (Epic and Amazon record the path in process; GOG, sideload and Steam change nothing and log it); it leaves LONG_RUNNING_CHANNELS
  - changeGameVersionPinnedStatus served by Rust as an `app-shell` send (GOG and Amazon through their crates, Epic and sideload log, Steam nothing)
  - the TS these channels orphaned is deleted: the four handlers, dispatch bodies and zod entries, the router members only the native channels reached (getExtraInfo, getLaunchOptions, changeGameInstallPath, changeVersionPinnedStatus, steamExtraInfo), the nine shims behind them and their schedule rows, the game-details oracle recorder; the goldens stay
  - every Phase 98 game channel is native

channels_made_native:
  invoke: [isNative, isGameAvailable, changeInstallPath]
  send: [changeGameVersionPinnedStatus]

golden_case_counts:
  total: 140
  floor: 130
  isNative: 39
  isGameAvailable: 26
  changeInstallPath: 7
  changeGameVersionPinnedStatus: 8
  deltas: 9

new_rust_invoke_channels: []

coverage:
  isNative: "39 goldens: 32 store cases replayed in gamelib-app (golden_game.rs), 7 Steam cases replayed in the shell (game_native tests, reads the goldens through CARGO_MANIFEST_DIR); every runner has one on every host it decides by"
  isGameAvailable: "26 goldens replayed in gamelib-app against a tree-based exists closure, available and not-available per runner, Steam enrichment trigger held"
  changeInstallPath: "7 goldens replayed, 5 of them as deltas (see Deltas)"
  changeGameVersionPinnedStatus: "8 goldens replayed (op table and warning lines)"

rows_left_at_98: "none: the nine rows 98-03 left at 98 for 98-10, 98-11 and 98-12 (legendaryGameInfo, legendaryExtraInfo, gogExtraInfo, legendaryLaunchOptions, gogLaunchOptions, steamExtraInfo, legendaryChangeInstallPath, nileChangeInstallPath, nileChangeVersionPinnedStatus, gogChangePinnedStatus) are gone with their exports, none re-dated. The two Steam member reads that stay (isSteamGameAvailable, isNativeFromMirror) were never dated 98"

rust_invoke_channels_left_without_a_ts_caller_for_98_13:
  - RUST_LEGENDARY_CHANGE_INSTALL_PATH (legendary_change_install_path)
  - RUST_LEGENDARY_EXTRA_INFO (legendary_extra_info)
  - RUST_LEGENDARY_GAME_INFO (legendary_game_info)
  - RUST_LEGENDARY_LAUNCH_OPTIONS (legendary_launch_options)
  - RUST_GOG_CHANGE_PINNED_STATUS (gog_change_pinned_status)
  - RUST_GOG_EXTRA_INFO (gog_extra_info)
  - RUST_GOG_LAUNCH_OPTIONS (gog_launch_options)
  - RUST_NILE_CHANGE_INSTALL_PATH (nile_change_install_path)
  - RUST_NILE_CHANGE_VERSION_PINNED_STATUS (nile_change_version_pinned_status)

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-app/src/game.rs
    - src-tauri/crates/gamelib-app/tests/golden_game.rs
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json
    - src-tauri/src/game_native.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/main.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/gameDetails.ts
    - src/common/types/ipc/settings.ts
    - src/common/types/ipc/schemaTypes.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/common/types/game_manager.ts
    - src/backend/gamedetails/dispatch.ts
    - src/backend/sidecar/gameDetailsFlowRegistration.ts
    - src/backend/sidecar/settingsFlowRegistration.ts
    - src/backend/storeManagers/{gog,legendary,nile,sideload,steam}/router/*.ts
    - src/backend/{gogrust,legendaryrust,nilerust}/libraryShims.ts
  deleted:
    - src/backend/testUtils/gameDetailsOracle/harness.ts
    - src/backend/testUtils/gameDetailsOracle/__tests__/gameDetailsOracle.test.ts

key-decisions:
  - "The `Finished changing the install path` line is written only by a runner that moved the path and names the runner (Epic, Amazon), never the app or the path (T-98-36); the TS wrote one for every runner"
  - "GOG, sideload and Steam changeInstallPath log one fixed 'not routed / not implemented / not supported' warning and change nothing, as the TS routers did; Steam gains one line the TS no-op did not write (deltas)"
  - "Pinned-status warnings keep the golden text (the app id plus the crate's error under the runner's prefix); a failed write never rejects the send"
  - "A library not ready answers the fixed `game page: not ready` (as 98-10 and 98-11)"
  - "isNative decides Steam from the metadata entry through route::is_native (no entry is native); GOG reads first so a miss logs on every host"
  - "changeInstallPath leaves LONG_RUNNING_CHANNELS: it is no sidecar invoke now"
  - "isGameAvailable and the router isNative members STAY: storeManagers autoUpdate calls game.isGameAvailable() and the launch hooks, gameCommandFacts, winetricksTarget and engineWineResolvers call isNative()"
  - "The nine freed RUST_* constants join the gog and nile shimless lists (the 93-21 precedent); 98-13 retires the constants and zod tuples"

session_note: "98-12 done: every Phase 98 game channel is native and the TS they orphaned is deleted. Next is 98-13 (rustInvoke census; the nine channels above have no TS caller)."

metrics:
  tasks: 3
  files_changed: 68
  insertions: 2147
  deletions: 2378

actuals:
  tokens: 45000
  tasks: 3
  commits: 3

commits: 3
plan_head_before: 241b6c98143c0902b3962516b8072b774f1a63df
plan_head_after: dc306e66ab4bc074d15d36f918becbb45ba924d6
requirements-completed: [RET-01]
---

# Phase 98 Plan 12: isNative, isGameAvailable, changeInstallPath and changeGameVersionPinnedStatus native Summary

The last four game-ops channels are served by Rust on the `app-shell` slice, replaying the 80 goldens 98-10 recorded from the real TS routers, and the TS they orphaned (handlers, dispatch bodies, router members, shims, schedule rows, the recorder) is deleted. RET-01 is deliberately not marked complete by this plan.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | d4f9faeb98 | isNative native for every runner; the pure shaping and replays for all four channels land here too |
| 2 | 83dff99cba | isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus native; sidecar registrations, dispatch bodies and zod entries deleted; `changeInstallPath` leaves `LONG_RUNNING_CHANNELS` |
| 3 | dc306e66ab | router members, shims, schedule rows, recorder deleted; every pin moved |

## What changed

- `gamelib_app::game` (pure): `HostOs`, `native_needs_read`, `read_install_platform`, `is_native`; `Availability`, `availability_check`, `stage_availability`, `finish_availability`; `change_install_path_op`, `shape_change_install_path`; `pinned_status_op`, `shape_pinned_status`. Twelve new unit tests.
- `golden_game.rs`: replays for the four channels with per-family floors (39, 26, 7, 8); `deltas.json` gains five `changeInstallPath/*` entries (total 9).
- `game_native.rs`: `is_native`, `is_game_available`, `change_install_path` handlers and the `changeGameVersionPinnedStatus` send over the `RunnerReads` seam (`path_exists`, `change_install_path` added) and a `PinOps` seam; strict decoders (`{appName, runner}`, `{appName, path, runner}` with a 1..4096 UTF-16 absolute path, three positional send args). Blocking reads and the pin write hold a `gamelib_core::shutdown::global()` registrant; no child is spawned here.
- Manifest: four `nativeChannels.json` entries with valid and invalid vectors; `native.ts` types; `ipc_contract.rs` and `ipcSchemaSnapshot.json` regenerated (`pnpm check:ipc-contract` clean).
- TS deleted: `isNative` handler (`settingsFlowRegistration.ts`), `isGameAvailable`/`changeInstallPath`/`changeGameVersionPinnedStatus` registrations and dispatch bodies, their zod entries; the router `getExtraInfo` (all five runners), `getLaunchOptions`, `changeGameInstallPath`, `changeVersionPinnedStatus` members and `steamExtraInfo`; `legendaryChangeInstallPath`, `legendaryLaunchOptions`, `legendaryExtraInfo`, `legendaryGameInfo`, `gogExtraInfo`, `gogLaunchOptions`, `gogChangePinnedStatus`, `nileChangeInstallPath`, `nileChangeVersionPinnedStatus`; the `LibraryManager`/`Game` interface members no router serves; `absolutePathArg` (dead); the recorder `testUtils/gameDetailsOracle/` (harness and test; `test ! -e` holds). The sha256 pin of `settingsFlowRegistration.ts` and the settings channel set (seven to six) were re-pinned deliberately in `gameDetailsImportGate.test.ts`.

## Measured counts (re-measured at HEAD; plan baselines were stale)

- `flowRegistrationCensus`: settings entry `{invoke 6 -> 5}`, gameDetails `{invoke 5 -> 3, send 1 -> 0}`; `REGISTRATIONS_FLOOR` 47 -> 43 (one dated line).
- `ipcSchemaCoverage`: invoke floor 51 -> 48 (51 registered, 3-wide margin kept); send floor 26 -> 25 (26 registered, 1-wide margin kept).
- Backend file-count walks: `BACKEND_FILES_FLOOR`/`FILES_FLOOR` 338 -> 337 in the nine `*ShimSchedule` tests, `nativeChannelOwnership` and the four router suites; `SCANNED_FILES_FLOOR` 1195 -> 1194 (nativeSeamPortComplete), 1196 -> 1195 (steamBridgeInstallPortComplete, steamInstallPortComplete), 1087 -> 1086 (steamServicesPortComplete). The harness was the one non-test file this plan deleted. `moduleStateCensus` (263), `portSliceGate` (269) and `meta/backendDiCeilings.cjs` (263) do not count `testUtils` and stayed.
- `nileShimSchedule` `SCHEDULE_ROWS_FLOOR` 20 -> 18; gog schedule holds 26 rows (floor 26), 22 -> 19 shims.
- `PHASE_97_ROWS_FLOOR`: the plan's node check differed at HEAD (floor 236, tree 240, since 98-10). This plan deleted no own-line `deletedBy: \d` row (the rows it removed are `routerShim(...)`, `libraryShim(...)` or generated `relocated` rows), so the floor is set to the measured tree: 236 -> 240; the plan's one-liner prints `7 files, equal 240`.
- `meta/backendDiCeilings`: the `gamedetails.json` (4) and `sidecar-tests-flows-2.json` (`gameDetailsFlows` 8) counts equal the measured `jest.mock` counts, so no shard moved; `pnpm backend-di-ceilings` PASS (jestMock=862). The `filesOracle/harness.ts: 1` entry is untouched, as instructed.
- Sidecar-served renderer channels: 54 invoke registered at the start of this plan, 51 now (3 invoke left); send 27 -> 26.
- Golden manifest unchanged at 140 (floor 130).

## Verification

- `cargo test -p gamelib-app`: all pass (49 unit, golden_game 17 tests).
- `cargo test --bin gamelib-shell` (whole binary, once at the end): 1929 passed, 1 failed (the known pre-existing `steamlaunch_dispatch` failure below).
- Clippy ratchet (`cargo +1.99.1 clippy --workspace --all-targets` then `meta/clippyRatchet.cjs`): PASS (darwin).
- `npx jest src/backend src/common meta` and the touched suites: green (385 suites in the last full run of `src/backend/__tests__`, `storeManagers`, `testUtils`, `nativeChannelOwnership`, `meta`; 10515 tests passed, 30 skipped).
- `pnpm codecheck`, `pnpm lint` (no errors), `pnpm check:ipc-contract`, `pnpm backend-di-ceilings`, `pnpm find-deadcode` (PASS, 301 baselined), `pnpm build:sidecar`, `pnpm smoke:sidecar`: PASS.
- `npx prettier --check` over every TS/JSON path written (the generated `ipcSchemaSnapshot.json` is prettier-ignored, so it is omitted): clean. `rustfmt --check --edition 2021` on `game.rs`, `golden_game.rs`, `game_native.rs`, `native_router.rs`: clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The tracer commit carries the pure shaping and replays for all four channels**
- **Found during:** Task 1
- **Issue:** the four channels share `game.rs` helpers, so the pure shaping and golden replays for the three Task 2 channels were written with the tracer.
- **Fix:** they landed in the Task 1 commit (d4f9faeb98); Task 2 (83dff99cba) carries the native wiring, manifests and the TS deletion for those three. The Rust router wiring for Task 2's channels was held out of the Task 1 commit so every commit builds and passes.

**2. [Rule 3 - Blocking] Pins beyond the plan's list**
- **Found during:** Tasks 1 to 3
- **Issue:** these tests turned red once the channels and members left, or named a deleted member: `gameDetailsImportGate` (sha256 and the seven-channel set), `longRunningChannels` (`changeInstallPath` member test), `steamAuthSessionPolicy` Rule J (retired with `steamExtraInfo`), `steamLaunchShimSchedule`, `steamServicesShimSchedule` (`noteSteamAuthTrigger` no longer used by `memberReads.ts`), the three `library.shims` tests (nile distinct-channel count 15 -> 13), `gameDetailsFlows`/`gameDetailsModules`/`ipcSchemas/gameDetails`/`ipcSchemas/settings`/`settingsFlows`, and the nile/gog shimless lists.
- **Fix:** each updated with a dated comment naming 98-12.

**3. [Rule 1 - Bug] Dead exports and imports my deletions left**
- **Found during:** Task 2 and 3 lint and knip
- **Issue:** `absolutePathArg` had no caller (knip new finding); `installPlatform`/`optionalArg` in `gameDetails.ts` and `createTestHostServices`/`writeSend` in `gameDetailsFlows.test.ts` were unused (eslint errors); router files kept unused imports.
- **Fix:** deleted or removed.

**4. [Rule 3 - Blocking] `PHASE_97_ROWS_FLOOR` raised, not lowered**
- **Issue:** the floor sat 4 under the tree at HEAD (98-10's note said it measured 236; the plan's own check reads 240); the plan's acceptance wants `equal`.
- **Fix:** set to the measured 240 with a dated comment (above).

**5. [Rule 3 - Blocking] The plan's `cargo fmt --all --check` verify step cannot go green**
- **Issue:** `cargo fmt --all --check` is red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` before this phase.
- **Fix:** checked my own Rust files with `rustfmt --check --edition 2021` instead.

### Deltas (deltas.json, deliberate Rust differences)
- `changeInstallPath/legendary-ok`, `nile-ok`: the TS wrote `Finished changing install path of <app> to <path>` for every runner; Rust writes one line naming the runner only, never the app or the path (T-98-36).
- `changeInstallPath/gog-not-routed`, `sideload-not-implemented`: the same fixed warning text, replayed against the delta's stated runner prefix.
- `changeInstallPath/steam-no-op`: the TS no-op wrote nothing; Rust writes one fixed 'not supported for Steam: the install folder is Steam's' warning.

## Pre-existing failures (not caused by Phase 98, left alone)

- `cargo fmt --all --check` is red on `src-tauri/src/{ipc_contract.rs, main.rs, downloads_dispatch.rs}`.
- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine.
- Left on purpose: the dead helpers `classifyFolderTarget`, `isLaunchableBundle` and `OPEN_PATH_BUNDLE_EXTENSIONS` in `src/backend/sidecar/openPolicy.ts`, and the `"src/backend/testUtils/filesOracle/harness.ts": 1` entry in `meta/backendDiCeilings/sidecar-tests-flows-2.json`.

## Judgment calls worth a second look

- **isGameAvailable and isNative members stay in the routers.** `storeManagers/index.ts` (`autoUpdate`) awaits `game.isGameAvailable()`; four TS callers read `isNative()`. The plan told me to keep a member while any TS caller outside the four channels reads it; both stay and their `isSteamGameAvailable` and `isNativeFromMirror` rows keep their dates (98.2).
- **getExtraInfo and getLaunchOptions members were deleted here, not in 98-11.** 98-11 made the channels native but left the router members and the rows dated 98; no TS caller reads them, so I removed them with this plan's four.
- **The app-shell slice worker blocks up to 2 s (`MIRROR_REPLY_BOUND`) for a GOG or Nile pin write** that changes the library, since the crate waits for the mirror reply; a slow crate delays the next app-shell send by at most that bound.
- **The freed `RUST_*` constants stay** (listed in the frontmatter) and sit in the gog and nile shimless lists until 98-13 retires them and their zod tuples; the legendary schedule has no such list, so the four legendary constants have no census entry yet.
- **Steam `noteSteamAuthTrigger('game-page')` is now only noted by Rust** (`note_game_page`); the TS caller in `steamExtraInfo` is gone and `memberReads.ts` left that survivor row's `usedBy`.

## Decisions (STATE bookkeeping skipped per the operator: `state.add-decision` not run)

Listed in `key-decisions` above.

## Auth gates

None.

## Known Stubs

None.

## Threat Flags

None. The new decoders reject unknown keys, over-long strings, NUL and non-absolute paths before any crate call; log lines name the runner and never the path or app name for the install path.

## Self-Check: PASSED

- Files: `src/backend/testUtils/gameDetailsOracle` is gone; `src-tauri/src/game_native.rs`, `src-tauri/crates/gamelib-app/src/game.rs`, `src-tauri/crates/gamelib-app/tests/golden_game.rs`, `src/common/types/ipc/nativeChannels.json` exist.
- Commits d4f9faeb98, 83dff99cba and dc306e66ab are ancestors of HEAD; `git rev-list --count 241b6c98143c0902b3962516b8072b774f1a63df..HEAD` is 3 before this SUMMARY's own commit.
- Acceptance greps: the comment-stripped `gameDetailsFlowRegistration.ts` count for the three channels is 0; `settingsFlowRegistration.ts` count for `'isNative'` is 0; `"isNative": {` appears once in `nativeChannels.json`.
