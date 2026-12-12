# Phase 97 (sub-phase 97 only): Pattern Map

**Mapped:** 2026-12-13
**Scope:** sub-phase 97 (D-13): Wave 0 recorders, four verdict writers, D-10/D-12/D-16 delta mechanism, known-fix applier, env/settings composition, TCP engine selection, head notices, connectivity, dark `head::run`, D-11 wine-log confinement, shutdown tests. NOT `drm/`, `overlay/`, cutover (97.1-97.3).
**Analogs found:** 11 / 12 groups (all paths below are git-tracked source; verified via `git ls-files`)

All Rust paths are under `src-tauri/crates/`. TS recorders live under `src/backend/`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts` (launch_head) | test (oracle recorder) | batch/record | `src/backend/__tests__/oracle/steamBridgeVerdict.oracle.test.ts` | exact |
| `.../steamBridgeKnownFixes.oracle.test.ts` (known_fixes) | test (recorder) | transform | same + `bridgeKnownFixes` unit test | role |
| `.../steamBridgeDirectVerdict.oracle.test.ts` (direct_bridge_verdict) | test (recorder) | request-response | same | role |
| `.../steamBridgeNotices.oracle.test.ts` (notices) | test (recorder) | transform | same | role |
| `gamelib-steambridge/tests/fixtures/golden/{launch_head,known_fixes,direct_bridge_verdict,notices}/` + `MANIFEST.json` | fixture | n/a | `tests/fixtures/golden/verdict/` | exact |
| `gamelib-steambridge/src/verdict.rs` (+4 writers: clear scan, notice ack, limited-notice-shown, identity fallback) | service | CRUD (sub-record write) | same file `set_steam_api_prescreen`, `write_mode_verdict` | exact |
| `gamelib-steambridge/tests/golden_verdict.rs` (drop `DEFERRED_OPS`, `DEFERRED_STEPS`) | test | replay | itself | exact |
| `gamelib-steamlaunch/src/route.rs` (D-10/D-12 rows 2, 5) | service | request-response | itself + `golden_route.rs` DELTAS | exact |
| `gamelib-steamlaunch/src/direct.rs` (bridge arm) | service | request-response | itself (`Verdict`, `KnownFixDrm`) | role |
| `gamelib-steamlaunch/tests/fixtures/golden/{route,install_route,direct_launch}/deltas.json`, `golden_route.rs`, `golden_install_route.rs`, `golden_direct_launch.rs`, `bottled_no_widening.rs` | test/config | delta | `golden_route.rs` DELTAS/`expected_case` | exact |
| `gamelib-steambridge/src/head/{mod,notices,update_gate,known_fixes,connectivity,input}.rs` | service | request-response | `src/session/launch.rs` (`LaunchInput`), `gamelib-launch/src/prepare/install_fixes.rs` | role |
| `gamelib-steambridge/tests/golden_{launch_head,known_fixes,direct_bridge_verdict,notices}.rs` | test | replay | `tests/golden_launch_flow.rs` | exact |
| `gamelib-steambridge/tests/shutdown_head.rs` | test | event | `tests/shutdown_session.rs` | exact |
| wine-log path builder (D-11) in `head/` | utility | file-I/O | `src/prod.rs` wine log (`WineLog`, cap/symlink guard) | role |
| `bottled_no_widening`-style log hygiene test for head | test | capture | `tests/bottle_log_hygiene.rs` | exact |
| TCP engine selection (`selectLaunchEngine` port) | service | request-response | `gamelib-engine` decision/fallback (not re-read; planner reads `selectLaunchEngine` TS + engine crate) | role |

## Pattern Assignments

### Wave 0 TS recorders (`*.oracle.test.ts`)
**Analog:** `src/backend/__tests__/oracle/steamBridgeVerdict.oracle.test.ts` (L1-61 docblock + imports; L856-996 body).
**Imports** (L50-61): `assertManifest, expectEmptyCasesToFail, goldenCase, recordStep, seedFiles, steamBridgeGoldenMode, syncManifest, withSteamBridgeOracleProfile, writeOrCompareGolden` from `backend/testUtils/steamBridgeOracle/harness` (it exports `GATE_TAGS`, `PINNED_NOW_MS`, `GOLDEN_ROOT`, `recordDelta`, `retiredCases`).
**Core shape:** `await withSteamBridgeOracleProfile(async (p) => { ... recordStep(p, op, input, {returned, ...snapshot}) ... writeOrCompareGolden(..., goldenCase(p, {...})) })` (L856-960); `describe('steam bridge oracle: <family>')` ends with `syncManifest(FAMILY, CASE_IDS, FLOOR, MODE); assertManifest(...)` and `expectEmptyCasesToFail(FAMILY, FLOOR)` (L973-996). Write mode is `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`; recorded from real TS only, fresh fake HOME per case, `MANIFEST.json {count, floor}` with a floor in the Rust test too (82 D-05).
**Note:** the deleted launch rigs (`launchRig`, `sessionRig`) must be recreated; the old `golden_launch_flow.rs` docblock describes what a `launch` step records (`rust`, `emits`, `wineLaunches`, `monitorStarts`) and is the recorded-shape spec for `launch_head`. Check `git log --diff-filter=D` for the deleted rig to resurrect rather than rewrite.
**Caution:** `tests/gate_tags.rs` reads `GATE_TAGS` out of `harness.ts` by literal `export const GATE_TAGS = [`; do not reformat that line. Recorders for deleted-after-97.3 work stay until 97.3.

### `gamelib-steambridge/src/verdict.rs` (four missing writers)
**Analog:** same file, `set_steam_api_prescreen` (L430-441) and `write_mode_verdict`/`write_drm_verdict` (L461-490):
```rust
pub fn write_mode_verdict(store: &dyn BridgeStore, app_id: &str, mode: BridgeMode) -> Result<bool, String> {
    write_bridge_record(store, "writeBridgeModeVerdict", app_id, |record| {
        record.insert("mode".to_string(), member(mode)?);
        Ok(())
    })
}
```
Removal form (`set_user_route`, L445-458): `None => record.remove("userRoute")`. Doc rules: no write when unchanged; no entry answers `Ok(false)`; writes only the `.bridge` sub-record (Pitfall 5). `clearBridgeScanVerdict` retains the version pool and fingerprints (see oracle docblock L11-13): derive from `write_scan_verdict` (L409) and the golden steps, not by hand.

### `gamelib-steambridge/tests/golden_verdict.rs`
**Analog:** itself. Remove the writers from `DEFERRED_OPS` (L63-69), add match arms beside the L317-340 arm:
```rust
"setBridgeUserRoute" => set_user_route(&store, id, enum_input::<UserRoute>(&input["userRoute"])),
```
then `check_store(&mut out, &at, &store, &app, recorded_entry(step), recorded_writes(step))` and the non-`.bridge` key-equality check (L342-357). Delete the `deferred` accounting and `assert_eq!(deferred, DEFERRED_STEPS)` (L563-569); keep `replayed >= 115` raised by the 10 steps. Imports at L52-57 gain the new fns.

### D-10/D-12/D-16 deltas: `golden_route.rs`, `golden_install_route.rs`, `golden_direct_launch.rs`, `deltas.json`, `bottled_no_widening.rs`
**Analog:** `gamelib-steamlaunch/tests/golden_route.rs`.
**Table** (L71-92):
```rust
struct Delta { id: &'static str, quick: &'static str }
const DELTAS: &[Delta] = &[ Delta { id: "route--row5-x64-scan-miss-carries-symbols", quick: "95-07" }, ... ];
```
**Derivation** (L849-902): `expected_case(mut case)` returns the case untouched unless in `DELTAS`; otherwise `match case.case.as_str()` mutates the recorded step (assert the recorded shape first, then patch `step.result["answer"]...`). Unknown id panics: `other => panic!("{other} is in DELTAS but expected_case has no derivation for it")`. Expected values are derived from the recording (donor case or recorded field passed through the Rust helper), never typed by hand.
**Reason record:** `tests/fixtures/golden/route/deltas.json`, map `caseId -> prose` naming the phase/todo, what the recorded TS did, what Rust does, which step fields differ, and "the recorder was deleted, this delta is the record". Copy that prose shape for D-10 (`installPath` is the game folder; forced-Windows nested verdict) and D-12 (rows 2 and 5 answer bridge-retry not Bottle).
**Pairing:** `bottled_no_widening.rs` pins the four reasons and must change in the same plan as `route.rs` ("Do not edit one without the other"). Ensure `golden_install_route.rs` gets the same DELTAS treatment (D-12 changes `InstallRoute::SetupRequired`/`Bottle`). `golden_direct_launch.rs` + its `deltas.json` for the `dl--bridge-install-handoff` installPath fix. Also `verdict/deltas.json` + `DELTAS` const in `golden_verdict.rs` L72-75 is the same mechanism for the verdict family.

### `gamelib-steambridge/src/head/*` (dark Rust launch head; `head::run`)
**Analog 1 (output contract):** `src/session/launch.rs` L183-230: `LaunchInput` is `#[serde(rename_all = "camelCase", deny_unknown_fields)]` with `app_id, offline, title, exe_path, install_root, helper, settings: GameSettingsView, redist_settings, command_parts, start_folder, facts, arms: LaunchArms, wine_log: Option<WineLog>`; `WineLog { path }`. The head builds this struct directly (no JSON hop in Rust); the doc comment "derives no formatting trait (T-28-04): it holds paths" must be kept on any new input struct.
**Analog 2 (head behaviour source):** `golden_launch_flow.rs` docblock L1-60: the replay drops TS-head calls (`op_start`) and holds the op from the first of `OP_CHANNELS`; `head::run` goldens (`launch_head`) now cover exactly those head calls. Reuse its `Scripted` ports, `launch_input_of`, paused current-thread tokio runtime, and "never read `result.answer`" rule; decode through `decode_launch_input` to exercise the strict wire decode.
**Existing callees** (RESEARCH L203): `launch_exe`, `place`, `drm_stamp`, `verdict`, `helper`, engine crate. Put ports in `ports.rs`/`prod.rs` style (traits + `Prod*` impls; see `prod.rs` header table).
**Scope limit:** only TCP, no-steam-api, withheld, without-Steam arms; DRM arm stays a typed "not yet" until 97.1.

### `head/known_fixes.rs` (applier)
**Analog (non-Steam twin):** `gamelib-launch/src/prepare/install_fixes.rs` L1-50: reads fix via `gamelib_knownfix::reader::read_known_fixes`, status pushes `gameStatusUpdate {status: "winetricks"}` / `{status: "redist", context: "FIXES"}`, verbs and programs through `gamelib-wine` as Helper spawns ("D-21: nothing here spawns"), helpers `strings(&Value)`, `push_status(...)`. Its header says it cannot be reused as is (it resolves the game's own settings, not the bridge bottle): copy structure, change the prefix/settings source.
**Already in Rust to call:** `gamelib-knownfix` `registry.rs` (`validate_registry_fixes` L266, `dll_overrides_to_registry_fixes` L405, `profile_registry_fixes` L498, `command_parts` L509, `value_is_set` L532; wine imports L31-33), `launch.rs` (`resolve_exe_override` L101, `read_launch_overrides` L149; realpath containment, fixed-text logs, relative override named not absolute), `overlay/env.rs` (`resolve_known_fix_overlay_env`). Golden family `known_fixes` replays `applySteamBridgeKnownFixes`.

### Head notices / connectivity / update gate (`head/notices.rs`, `connectivity.rs`, `update_gate.rs`)
**Analog:** copy-heavy transforms; closest are `golden_route.rs` expected-emits handling (`terminal`, `route_answer` helpers L779-830) for emitted frames, and `session/effects.rs` for session notices. Notice copy must match the `notices` golden byte for byte (recorded from `bridgeLaunchNotices.ts`, 527 lines). Catalog usage: `gamelib_i18n::Catalog` + `CatalogCopies` in `prod.rs` ("profile-language catalog with inline default fallback"; test `the_catalog_copies_fall_back_to_the_inline_default_without_a_catalog`).

### D-11 wine-log confinement
**Analog:** `src/prod.rs` wine log (test at ~L1537 `the_wine_log_appends_stops_at_its_cap_with_a_marker_and_refuses_a_symlink_or_a_relative_path`) and `WineLog { path }` in `session/launch.rs` L183. Rust builds the path itself under a fixed confined dir; refuse relative paths, symlinks, `..`. Do not accept a path from TS in the head.

### Shutdown contract tests (`tests/shutdown_head.rs`)
**Analog:** `tests/shutdown_session.rs` (one test per binary: a cancelled `global()` token cannot reset). Header L1-24 states the contract: drain spawns nothing after cancel, no frames/dialogs, `drain(Duration::ZERO)` holds no `steambridge-*` registrant, ops after quit answer `steambridge:shutting-down`. Imports (L26-45): `gamelib_core::shutdown::{global, ExitBudget}`, `gamelib_proc::kill_tree::StampedPid`, `gamelib_steambridge::ops`, `session_rig::{launch_json, make_game, wait_for, Launcher, Rig}`, `install_ports::bridge_ctx`. Stand-ins are `/bin/sleep 60` with `gamelib_proc::probe::start_time` stamps; `#![cfg(unix)]`. Head must hold a `global()` Registrant for in-flight work and bound boot work; spawn only through `gamelib-proc` (`SpawnClass::Helper`).

### Log hygiene for head
**Analog:** `tests/bottle_log_hygiene.rs`: process-wide capturing `log::Log` (`static RECORDS`, `struct Capture`), plant secrets (fake HOME, engine path, settings path) in every input, assert no captured line carries one, assert capture non-empty and sees the app id. One test in its own binary.

## Shared Patterns

### Golden replay loader and floor
`tests/common/mod.rs::load_family`/`load_family_in`, `report("family", cases.len(), FLOOR)`; each test file carries its own `*_FLOOR` const next to the manifest floor (golden_verdict.rs L60, L545-553).

### Delta, never re-record
Add id to `DELTAS` + reason in `deltas.json` + derivation in `expected_case`; unknown id panics. Applies to route, install_route, direct_launch, verdict families.

### Sub-record store write (Pitfall 5)
Writers touch only `.bridge` via `write_bridge_record`; the replay asserts `non_bridge(before) == non_bridge(after)`.

### Secret hygiene (T-28-04)
Fixed-code failures, no paths/settings in logs or error strings (`prod.rs` header, `launch.rs` knownfix header).

### Rust process rules (CLAUDE.md)
`gamelib-proc` for spawns, `global()` Registrant, 5 s `ExitBudget::DEFAULT`, `createFakeHomeProfile()` for any TS child spawn in tests.

## No Analog Found

| File | Role | Reason |
|---|---|---|
| `launch_head` TS rig (`launchRig`) | test rig | Deleted in 96.2/96.3; resurrect from git history, not from the tree |
| TCP engine selection (`selectLaunchEngine`) | service | Not mapped in detail: read the TS source and `gamelib-engine` decision/fallback modules directly; planner should add a plan-time read |

## Metadata

**Analog search scope:** `src/backend/__tests__/oracle`, `src/backend/testUtils/steamBridgeOracle`, `gamelib-steambridge`, `gamelib-steamlaunch`, `gamelib-knownfix`, `gamelib-launch/src/prepare`.
**Pattern extraction date:** 2026-12-13
