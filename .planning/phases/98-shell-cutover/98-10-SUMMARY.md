---
phase: 98-shell-cutover
plan: 10
subsystem: ipc
tags: [native-router, game-details, gamelib-app, app-shell, rust, tauri, sidecar-cutover, oracle, goldens, metadata-overrides]
status: complete

requires:
  - phase: 98-shell-cutover
    provides: 98-08's recorder pattern (filesOracle) and frozen-id-table convention; 98-09's AppNativeHost seam and the walk floors it left (339 / 265 / 264 / 271 / 1088 / 240) that this plan lowers
provides:
  - getGameInfo answered by Rust for all five runners (Legendary, GOG, Nile, sideload, Steam), with the metadata overrides attached in process and the Steam background enrichment started off the answer path
  - setGameMetadataOverride a native app-shell send: the in-process override write, then metadataChanged pushed once with the whole map
  - a recorder + oracle that drives the REAL TS over the five production library managers (createStoreManagers) for eight game channels and records 140 goldens, so 98-11 and 98-12 can port the other six against bytes
  - gamedetails/overrides.ts, info/gameOverrides.ts (and its test) and the metadataOverrides runtime slice deleted

channels_made_native:
  invoke: [getGameInfo]
  send: [setGameMetadataOverride]

golden_case_counts:
  total: 140
  getGameInfo: 21
  getExtraInfo: 15
  getInstallInfo: 11
  getLaunchOptions: 13
  isGameAvailable: 26
  changeInstallPath: 7
  changeGameVersionPinnedStatus: 8
  isNative: 39
  floor: 130
  deltas: 0

new_rust_invoke_channels: []

files_created:
  - src-tauri/crates/gamelib-app/src/game.rs
  - src-tauri/crates/gamelib-app/tests/golden_game.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/game/ (MANIFEST.json + eight channel directories, 140 case files)
  - src-tauri/src/game_native.rs
  - src/backend/testUtils/gameDetailsOracle/harness.ts
  - src/backend/testUtils/gameDetailsOracle/__tests__/gameDetailsOracle.test.ts

files_deleted:
  - src/backend/gamedetails/overrides.ts
  - src/backend/info/gameOverrides.ts
  - src/backend/info/__tests__/gameOverrides.test.ts

left_for_98_13:
  - "The four RUST_INFO_OVERRIDES_* rustInvoke channels now have NO TS caller: RUST_INFO_OVERRIDES_GET ('info_overrides_get'), RUST_INFO_OVERRIDES_GET_ALL ('info_overrides_get_all'), RUST_INFO_OVERRIDES_SET ('info_overrides_set'), RUST_INFO_OVERRIDES_ATTACH ('info_overrides_attach'). Each still has a constant (src/common/types/sidecarTransport.ts), a zod entry (src/common/types/ipc/rustInvoke.ts) and a Rust arm (info_dispatch.rs rpc_info_overrides_*). The arms stay alive: game_native.rs calls rpc_info_overrides_set / rpc_info_overrides_get_all in process and run_info_op('info_overrides_attach') for the attach. 98-13 deletes the four rustInvoke channels, their constants and their zod entries (info_overrides_get has had no caller since 86-11)."

measured_numbers:
  sidecar_served_renderer_channels: "66 -> 64 (RENDERER_CHANNELS 232 minus 168 manifest entries)"
  flow_registration_census_floor: "52 -> 50 (gameDetails invoke 9 -> 8, send 2 -> 1)"
  PHASE_97_ROWS_FLOOR: "240 -> 236 (the four info/gameOverrides.ts own-line rows)"
  walk_floors_339_to_338: "nine *ShimSchedule BACKEND_FILES_FLOOR (engineWine, gog, humbleShortcuts, info, legendary, nile, sideload, steamLib, steamServices), nativeChannelOwnership BACKEND_FILES_FLOOR, four router FILES_FLOOR (gog, legendary, nile, sideload)"
  moduleStateCensus_BACKEND_FILES_FLOOR: "265 -> 263"
  meta_DEFAULT_MIN_BACKEND_FILES: "265 -> 263"
  diPhaseGates_nonTestSources_66_1_and_66_3: "264 -> 262"
  portSliceGate_BACKEND_FILES_FLOOR: "271 -> 269 (engineWinePortComplete survivors walk)"
  steamServicesPortComplete_SCANNED_FILES_FLOOR: "1088 -> 1087"
  gameDetailsImportGate_GAMEDETAILS_FILES_FLOOR: "2 -> 1"
  jest_mock_ceilings: "gamedetails.json gameDetailsModules.test.ts 5 -> 4; sidecar-tests-flows-2.json gameDetailsFlows.test.ts unchanged at 8"
  VISITED_FILES_FLOOR: "225, not touched (the electronReachLedger walk stayed above it)"

decisions:
  - "getGameInfo's decisions live in the pure gamelib_app::game (stage_game_info / finish_game_info split so the async attach stays outside the crate); game_native.rs is the courier over a RunnerReads seam. The replay of all 21 getGameInfo goldens runs through shape_game_info, so a divergence is a test failure in the crate."
  - "getGameInfo goldens are FROZEN in the oracle test (an id table; the recorder no longer drives them because the TS is deleted) and the recorder's getGameInfo-only prototype spies were removed from the harness, so the router *Game files are not importers of the shim-schedule rows. The goldens stay byte for byte."
  - "The Steam once-per-app-id miss warning keeps its memory in a process-wide set capped at 10,000 ids; past the cap the answer is unchanged and no further warning is written (T-98-30/DoS bound)."
  - "Nile's read in Rust is the in-memory library only (ctx.library().lock().library), as the TS mirror read it; the crate's get_game_info reloads from disk and logs the Loading/Could not find lines itself, which would double-log against gamelib_app::game's stage lines."
  - "setGameMetadataOverride logs fixed lines with no app name, title or art value, under the Backend prefix (Rust has no GameOverrides prefix; the TS wrote Saved overrides for <app> under GameOverrides). A write that fails (Err or false) logs one fixed error line and emits nothing; the TS pushed metadataChanged anyway after a failed write. A map that cannot be read after a good write logs one warning and pushes nothing. This is a deliberate fix, not a parity quirk (see the project rule: fix as you go)."
  - "The metadataOverrides runtime slice is deleted; miscRuntime keeps only macArchPrompts, and MiscRuntimeDeps is now an empty Record so the boot and the test factory keep one construction shape."
  - "Plan baselines were stale (351/278 at 5578e7789e): every floor was re-measured at HEAD and lowered only to the exact measured count, only for deletions this plan made. The new recorder harness is a counted non-test file in the testUtils walks (339 + 1 - 2 = 338) and is not counted in the 265/264 walks."

session_note: "98-10 executed sequentially on phase/98-shell-cutover. State bookkeeping per operator decision: no state.add-decision / record-session / record-metric; the decisions above and this note are for the orchestrator's batch."

actuals:
  tokens: 65000
  tasks: 3
  commits: 3
commits: 3
plan_head_before: f650686c104b74f6999b9e3e6febcb277c4cb8e8
plan_head_after: 1e61436ce8a52e69b4ab748e755045b7c0e6a735
---

# Phase 98 Plan 10: Game info and the metadata override from Rust, with every game channel recorded as goldens first Summary

**getGameInfo (all five runners) and setGameMetadataOverride are native app-shell channels in `game_native.rs` over the pure `gamelib_app::game`, pinned by 140 goldens recorded from the real TS routers, and the overrides shims and their runtime slice are gone.**

## What was built

- **The oracle (Task 1, tracer).** `src/backend/testUtils/gameDetailsOracle/harness.ts` builds a world with the production `createStoreManagers` (so every case is answered by the real GogRouterLibrary / LegendaryRouterLibrary / NileRouterLibrary / SideloadRouterLibrary / SteamLibraryManager, asserted by instance), scripts only what those routers read from outside (the Rust-fed mirrors and stores, the `requestRustInvoke` answers, a temp tree and the host OS flags), registers the real `registerGameDetailsFlows` and `registerSettingsFlows` (`isNative`) on a fake registry, and records reply, rustInvoke calls and log lines. `GAMELIB_WRITE_GAME_GOLDEN=1` writes, the default mode compares. Eight channels, 140 goldens (counts in the frontmatter), floor 130.
- **`gamelib_app::game`.** Pure shaping of `getGameInfo`: the per-runner miss stubs and their fixed log lines, the Steam once-per-id miss warning, the empty-info check, the attach fallback with its warning, and the Steam enrichment need test (no art_cover, or depot signal never captured, and not delisted). 8 unit tests plus `tests/golden_game.rs` (6 tests: manifest/shape integrity, a replay of all 21 getGameInfo goldens, per-runner present/absent coverage, the Steam enrichment trigger parity over getGameInfo/getExtraInfo/isGameAvailable Steam goldens, and that attach changes the reply).
- **`game_native.rs`.** `getGameInfo` over a `RunnerReads` seam (production: the four runner crates' in-memory reads, the Steam owner's `get` and `metadata_entry`, the in-process `info_overrides_attach`; test: a fake). Steam enrichment runs on a spawned task holding a shutdown registrant only while in flight and never delays the answer. `setGameMetadataOverride` is a strict-object send validator plus `set_and_push` over an `OverrideOps` seam (the installed InfoCtx in production), run on the app-shell slice worker holding a shutdown registrant. 16 unit tests.
- **Cutover.** `nativeChannels.json` (two entries with vectors), `native.ts`, the regenerated `ipc_contract.rs` and `ipcSchemaSnapshot.json`; the TS handlers, zod entries, the dispatch body and the `MULTI_REGISTRATION.setGameMetadataOverride` entry are deleted.
- **Deletion (Task 3).** `gamedetails/overrides.ts`, `info/gameOverrides.ts`, `info/__tests__/gameOverrides.test.ts`, the four `infoShimSchedule` rows, the `metadataOverrides` slice (`miscRuntime.ts`, `testMiscRuntime.ts`, the boot's misc-runtime step, `handlers.ts` wiring, `GameDetailsFlowDeps`), the `gamedetails/overrides.ts` entry in `electronReachLedger`, and the module tests of the deleted file.

## Task commits

| Task | Commit | Summary |
| ---- | ------ | ------- |
| 1 (tracer) | 70e63c5e90 | getGameInfo native for every runner; the TS game channels recorded as goldens first |
| 2 | da3747edd9 | setGameMetadataOverride native send with the metadataChanged push |
| 3 | 1e61436ce8 | overrides shims and the metadataOverrides slice deleted; floors lowered to measured counts |

The tracer feedback gate: `<verify>` re-run end to end (oracle compare mode, `cargo test -p gamelib-app`, `game_native` tests, contract check, codecheck) passed before any expansion; interactive human checkpoint not required (automated-only verify, default `end-of-phase` mode).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] MSRV-incompatible `Option::is_none_or`**
- **Found during:** Task 1 (clippy on gamelib-app)
- **Issue:** `is_none_or` is stable since 1.82; the workspace MSRV is 1.77.2 (`clippy::incompatible_msrv`).
- **Fix:** `map_or(true, ...)` in `game.rs` (two sites); a `manual_map` in `golden_game.rs` rewritten with `.map`.
- **Files modified:** `src-tauri/crates/gamelib-app/src/game.rs`, `src-tauri/crates/gamelib-app/tests/golden_game.rs`
- **Commit:** 70e63c5e90

**2. [Rule 1 - Bug] Recorder cross-case contamination and a case-insensitive id collision**
- **Found during:** Task 1 (oracle manifest check and golden review)
- **Issue:** the sideload and Steam metadata stores persist across worlds under one per-process user-data dir, so later cases saw earlier cases' state; `sideload-linux-linux` and `sideload-linux-Linux` collided on case-insensitive file systems.
- **Fix:** the world builder resets both stores before seeding; the capital variant was renamed `...-capitalised`. Goldens re-recorded and spot-checked (enrichment present in the never-captured and residue cases, absent in complete and delisted).
- **Commit:** 70e63c5e90

**3. [Rule 3 - Blocking] Recorder spies made router files importers of scheduled shims**
- **Found during:** Task 1 (six ShimSchedule tests went red)
- **Issue:** the harness's getGameInfo-only prototype spies imported the five router Game classes, which the shim schedules list as having exact callers.
- **Fix:** with getGameInfo's TS deleted its cases are frozen (an id table; goldens untouched), so the spies and imports were removed from the harness.
- **Commit:** 70e63c5e90

**4. [Rule 3 - Blocking] Stale pins and comments for the two deleted channels**
- **Found during:** Tasks 1-3
- **Issue:** `flowRegistrationCensus` (row and registrations floor), `infoShimSchedule` caller list, `gameDetailsFlows.test.ts` / `gameDetailsModules.test.ts` / `ipcSchemas/gameDetails.test.ts` cases for the deleted TS, `handlers.ts` and `bootstrap.ts` wiring of the deleted slice, `gameDetailsImportGate`'s file-count floor, and the walk floors in the "Measured numbers" list.
- **Fix:** updated each the same way and recorded the real numbers (frontmatter).
- **Commits:** 70e63c5e90, da3747edd9, 1e61436ce8

### Deliberate behaviour changes (not parity)

- `setGameMetadataOverride`: a failed write logs one fixed error line and pushes nothing (the TS pushed anyway); no log line names the app, a title or art (the TS logged the app id). See Decisions.
- The two log prefixes the TS used for the overrides (`GameOverrides`) are `Backend` in Rust.

No `deltas.json` was needed for the getGameInfo goldens (replay parity is exact).

## Known pre-existing failures (not caused by this plan, not fixed)

1. `cargo fmt --all --check` is red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}`; verified with `rustfmt --check --edition 2021` on this plan's own Rust files (`game_native.rs`, `game.rs`, `golden_game.rs`, `lib.rs`), which is clean. The generated `ipc_contract.rs` was not formatted.
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine. `cargo test --bin gamelib-shell` once over the whole binary: 1899 passed, 1 failed (that test), 2 ignored.

## Verification

- `GAMELIB_WRITE_GAME_GOLDEN=1` write run then the compare run of the oracle: green (143 cases incl. the manifest, instance and coverage tests); after freezing getGameInfo the compare run covers the other seven channels (119 goldens) and the manifest counts all 140.
- `cargo test -p gamelib-app` green; `cargo test --bin gamelib-shell` 1899 / 1 pre-existing; `cargo +1.99.1 clippy --workspace --all-targets` + `node meta/clippyRatchet.cjs`: PASS (darwin, toolchain 1.99.1); `cargo clippy -p gamelib-app --all-targets -- -D warnings` clean.
- `pnpm gen:ipc-contract` / `pnpm check:ipc-contract` up to date; `pnpm codecheck` clean; `pnpm backend-di-ceilings` PASS (jestMock 862, 230 files); `pnpm find-deadcode` PASS (301 baselined); `pnpm build:sidecar` and `pnpm smoke:sidecar` PASS; `npx jest src/backend src/common src/preload meta` green (11658 + 4060 tests, nothing failing); `npx prettier --check` over every changed TS/JSON path clean (the golden fixtures are prettier-ignored, so no check is carried for them).

## Known Stubs

None.

## Threat Flags

None. T-98-28 (closed runner enum in the validator and the manifest), T-98-29 (strict override object in the Rust validator and the manifest vectors, then the crate validates again), T-98-30 (enrichment on a spawned task off the answer path, bounded miss memory) and T-98-31 (fixed log lines; no app name in an error string returned to the renderer) are mitigated as planned.

## Self-Check: PASSED

- FOUND: src-tauri/src/game_native.rs, src-tauri/crates/gamelib-app/src/game.rs, src-tauri/crates/gamelib-app/tests/golden_game.rs, src-tauri/crates/gamelib-app/tests/fixtures/golden/game/MANIFEST.json, src/backend/testUtils/gameDetailsOracle/harness.ts
- MISSING (by design, deleted): src/backend/gamedetails/overrides.ts, src/backend/info/gameOverrides.ts, src/backend/info/__tests__/gameOverrides.test.ts
- FOUND commits: 70e63c5e90, da3747edd9, 1e61436ce8 (ancestors of HEAD)
