---
phase: 98-shell-cutover
plan: 11
subsystem: ipc
tags: [native-router, game-details, gamelib-app, gamelib-i18n, app-shell, rust, tauri, sidecar-cutover, goldens, launch-options]
status: complete

requires:
  - phase: 98-shell-cutover
    provides: 98-10's game oracle (140 goldens recorded from the real TS routers), the `gamelib_app::game` shaping crate, the `game_native.rs` courier over a `RunnerReads` seam, and the frozen-id-table convention
provides:
  - getExtraInfo answered by Rust for every runner (tracer; Epic and GOG read in their crate, Amazon from the library entry, sideload canned, Steam default), the Steam game-page trigger noted in process
  - getInstallInfo answered by Rust and gone from LONG_RUNNING_CHANNELS and its jest pin
  - getLaunchOptions answered by Rust, with the basic Default option named by gamelib-i18n `gamepage:launch.default` in the language read fresh from the profile
  - gamelib-i18n loads the `gamepage` namespace
  - the three TS handlers, zod entries, dispatch functions and their tests deleted; the three goldens families frozen (15 + 11 + 13 cases)

channels_made_native:
  invoke: [getExtraInfo, getInstallInfo, getLaunchOptions]
  send: []

golden_case_counts:
  total: 140
  floor: 130
  getExtraInfo: 15
  getInstallInfo: 11
  getLaunchOptions: 13
  deltas: 4

new_rust_invoke_channels: []

key-files:
  created:
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json
    - src-tauri/crates/gamelib-i18n/tests/gamepage.rs
  modified:
    - src-tauri/crates/gamelib-app/src/game.rs
    - src-tauri/crates/gamelib-app/tests/golden_game.rs
    - src-tauri/crates/gamelib-i18n/src/lib.rs
    - src-tauri/src/game_native.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/main.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/gameDetails.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/backend/gamedetails/dispatch.ts
    - src/backend/sidecar/gameDetailsFlowRegistration.ts
    - src/backend/testUtils/gameDetailsOracle/__tests__/gameDetailsOracle.test.ts

decisions:
  - "Rust golden deltas live in `golden/game/deltas.json` (map `channel/id` -> reason): a delta case replays against a stated, deliberate difference instead of byte equality"
  - "getInstallInfo: a failed read of a non-Epic runner logs under its own category (Nile, not Gog); the TS logged every non-Epic failure under GOG (delta `getInstallInfo/nile-rust-rejects`)"
  - "getExtraInfo and getLaunchOptions: an answer the crate gives that is not the expected shape is refused with a fixed Rust text (deltas for the three goldens where the TS zod reply check refused)"
  - "The launch Default name is read per call from the profile language; the catalog is cached per language and reloaded only on a language change; before `game_native::install` runs the English text answers"
  - "Prefix \"\" maps to Prefix::General in game_native (the TS wrote some lines unprefixed)"

session_note: "98-11 done: getExtraInfo, getInstallInfo, getLaunchOptions native; next is 98-12 (isGameAvailable, changeInstallPath, changeGameVersionPinnedStatus, isNative) with their goldens already recorded."

metrics:
  tasks: 3
  files_changed: 23
  insertions: 2032
  deletions: 962

actuals:
  tokens: 150000
  tasks: 3
  commits: 3

commits: 3
plan_head_before: 723b27c8757dbda4f2c5cefd102c859d8632c3b3
plan_head_after: 2c9cc102dbc89ecd401ed314fc673388ff1aa1fc
---

# Phase 98 Plan 11: getExtraInfo, getInstallInfo and getLaunchOptions native Summary

The game page's three read channels (`getExtraInfo`, `getInstallInfo`, `getLaunchOptions`) are served by Rust on the `app-shell` slice, replaying the 39 goldens 98-10 recorded from the real TS routers; the TS handlers, zod entries and `dispatch.ts` functions are deleted.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | cd15b6940c | getExtraInfo native for every runner, replaying the goldens |
| 2 | 7897e8317c | getInstallInfo native; leaves `LONG_RUNNING_CHANNELS` and its jest pin |
| 3 | 2c9cc102db | getLaunchOptions native with the translated Default option; `gamepage` namespace |

## What changed

- `gamelib_app::game` (pure): `extra_info_op`/`shape_extra_info`, `install_info_op`/`shape_install_info`, `launch_options_op`/`with_default_launch_option`/`shape_launch_options`, with unit tests for each.
- `game_native.rs`: three handlers over `RunnerReads` (production `ProdReads`; `FakeReads` in tests). Runner ops run on a plain thread holding a `gamelib_core::shutdown::global()` registrant (`game-runner-op`). `install(app)` stores the locales folder once; the launch Default name is looked up per call from the profile language through a per-language catalog cache.
- Manifest: `getExtraInfo`, `getInstallInfo` (args appName, runner, installPlatform enum of 9, optional/nullable build and branch at 1024 UTF-16 units) and `getLaunchOptions` entries with valid/invalid vectors; `native.ts` types; `ipc_contract.rs` and `ipcSchemaSnapshot.json` regenerated.
- gamelib-i18n: `NAMESPACES` gains `gamepage`; `tests/gamepage.rs` proves the key renders in every shipped language and falls back to English/inline default.
- TS deleted: the three handlers in `gameDetailsFlowRegistration.ts`, the zod entries and return types in `gameDetails.ts`, the three functions in `dispatch.ts`, their tests (`gameDetailsFlows`, `gameDetailsModules`, `ipcSchemas/gameDetails`), and the oracle case tables (ids frozen in `FROZEN_IDS`, channels in `FROZEN_CHANNELS`, the oracle's i18next setup removed).

## Measured counts (re-measured at HEAD; plan baselines were stale)

- `flowRegistrationCensus`: gameDetails entry `{invoke: 8, send: 1}` -> `{invoke: 5, send: 1}`; `REGISTRATIONS_FLOOR` 50 -> 47 (one dated line per task).
- `ipcSchemaCoverage` invoke floor 56 -> 51 (54 registered, 3-wide margin).
- `plainTextInterpolationCensus`: `{files:4,plain:1,escaped:1,inert:3}` -> `{files:3,plain:1,escaped:1,inert:2}` (`gamedetails/dispatch.ts` launch.default entry removed; dated history line names 98-11).
- `meta/backendDiCeilings`: measured `gameDetailsFlows.test.ts` 8 and `gameDetailsModules.test.ts` 4 jest.mock counts equal the ceilings, so neither json changed (`pnpm backend-di-ceilings` PASS, jestMock=862).
- Backend file-count walk floors unchanged (338/263/269/262): this plan deleted and added no backend source file.
- Golden manifest unchanged at 140 (floor 130); `PHASE_97_ROWS_FLOOR` untouched.

## Verification

- `cargo test -p gamelib-app` (37 unit + golden_game), `cargo test -p gamelib-i18n`: all pass.
- `cargo test --bin gamelib-shell` (whole binary, once at end): 1913 passed, 1 failed (the known pre-existing `steamlaunch_dispatch` failure below).
- Clippy ratchet (`cargo +1.99.1 clippy --workspace --all-targets` + `meta/clippyRatchet.cjs`): PASS. `pnpm find-deadcode`: PASS.
- `npx jest src/backend src/common src/preload meta`: 616 suites passed (3 skipped), 15632 tests passed.
- `pnpm codecheck`, `pnpm check:ipc-contract`, `npx prettier --check` over every TS/JSON path written, `rustfmt --check --edition 2021` on own Rust files: clean.
- `pnpm build:sidecar` and `pnpm smoke:sidecar`: PASS.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Census floors beyond the plan's list**
- **Found during:** Task 1 and 2 verification
- **Issue:** `ipcSchemaCoverage` and `flowRegistrationCensus` floors failed once channels left the sidecar; the plan listed only the interpolation census and ceilings.
- **Fix:** lowered each to the re-measured count with a dated comment.
- **Commits:** cd15b6940c, 7897e8317c, 2c9cc102db

**2. [Rule 1 - Bug] Log category for non-Epic install-info failures**
- **Found during:** Task 2 golden replay
- **Issue:** the TS logged a Nile `getInstallInfo` failure under GOG; copying that would mislabel the runner.
- **Fix:** Rust logs under the runner's own category; recorded as delta `getInstallInfo/nile-rust-rejects` (not a TS-parity quirk todo, per the fix-as-you-go rule).

**3. [Rule 3 - Blocking] `the_router_does_not_claim_sidecar_channels` test used `getInstallInfo`**
- **Fix:** now uses `kill`.

### Deltas (deltas.json, deliberate Rust differences)
- `getExtraInfo/gog-answer-without-reqs-rejects`, `getExtraInfo/legendary-answer-without-reqs-rejects`: the TS zod reply check refused an answer with no reqs; the Rust crate answer is typed and cannot fail it.
- `getInstallInfo/nile-rust-rejects`: log category (above).
- `getLaunchOptions/legendary-answer-not-a-list-rejects`: the TS rejected with a zod message; Rust refuses with a fixed text. Both refuse.

## Auth gates

None.

## Pre-existing failures (left alone)

1. `cargo fmt --all --check` red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` (own files checked with `rustfmt --check --edition 2021`).
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine.

## For 98-13 (TS left without a caller)

With the three channels native, these appear to have no non-test TS caller (verify before deleting): the router library members `getLaunchOptions` (every runner's `*RouterLibrary`, `steam/library/index.ts`, `steamRouter.ts`, `memberReads.ts`), the game member `getExtraInfo`, and the `legendary_launch_options` / `gog_launch_options` / `legendary_extra_info` / `gog_extra_info` rustInvoke wrappers they use. `getInstallInfo` stays live: `macArch/recovery.ts` still calls `manager.getInstallInfo`. The oracle `harness.ts` still names the three channels (frozen goldens).

## Known Stubs

None.

## Threat Flags

None. The new native channels decode their arguments strictly (manifest vectors plus Rust validators); no new network, auth or file surface beyond the existing runner ops.

## Self-Check: PASSED

- Commits cd15b6940c, 7897e8317c, 2c9cc102db all ancestors of HEAD.
- Files present: `src-tauri/crates/gamelib-i18n/tests/gamepage.rs`, `src-tauri/crates/gamelib-app/tests/fixtures/golden/game/deltas.json`.
