---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 11
subsystem: steam-bridge
tags: [steam-bridge, oracle, golden, bottle-lifecycle, crossover]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: the steamBridgeOracle harness (withSteamBridgeOracleProfile, goldenCase, the manifest guards), fixtureTrees.seedBridgeBottle, fakeBottleRust.ts, the 96 gate tags (96-01)
provides:
  - "src/backend/testUtils/steamBridgeOracle/bottleRig.ts: seedBridgeBottles, seedBareBottleDir, scriptEngineHost, createBottleSpawn, createBottleDeps, bottleNamesTouched, treeDigest, captureBottleLogs"
  - "src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts with BOTTLE_LIFECYCLE_FLOOR = 32"
  - "the bottle_lifecycle golden family (32 cases) for the 96.1 Rust port to replay"
affects: [96.1 bottle lifecycle port, 96-14 raises the family floor, 96.4 live gate items bottle-reuse and bottle-remove-sibling-untouched]

actuals:
  tokens: 39100
  tasks: 2
  commits: 2
plan_head_before: a1c940b8158ade9e47470b6ed9802a5afc34e095
plan_head_after: 6eb7d9b55be6a004ab71ba3824f041dc63791ff0
commits: 2

tech-stack:
  added: []
  patterns:
    - "Engine ops scripted on the profile's recorded Rust seam over fakeBottleRust.ts; the two channels with a directory effect (fallback create, created-bottle discard) also touch the fixture tree"
    - "Every step seeds a sibling bottle and records its path-and-size digest before and after, then asserts it unchanged and never named"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/bottleRig.ts
    - src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/bottle_lifecycle/ (32 cases and MANIFEST.json)
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "The two programs the lifecycle spawns itself (cxbottle --create, wineserver -k) go through the profile's recorded helper-run seam with scripted replies; only the WINEPREFIX bottle of each run is kept apart, never the process environment"
  - "Each step's result records the answer, the bottles every engine call named (bottlesNamed), the WINEPREFIX bottle per spawn, the logger lines, and the sibling digests; the fallback creation's random cancel id is scrubbed to <CANCEL-ID>"
  - "Cases were added beyond the plan's list where the TS has a distinct arm: DRM runner kill, no CrossOver installed, protected-bottle guard refusals, create timing out or throwing, an existing bare directory, an already aborted signal"

patterns-established:
  - "A golden step's seed.files carries every text file of the seeded bottles, so a Rust replay seeds the same tree"

requirements-completed: [STM-04]

duration: 45min
completed: 2026-12-10
---

# Phase 96 Plan 11: bottle lifecycle goldens Summary

**The `bottle_lifecycle` family (32 cases) records the real `provisionBridgeBottle`, `stopPerGameBridgeBottle`, `killBridgeBottleWineServer` and `endPerGameBridgeBottleSessionWith` over a fake HOME with a sibling bottle, every engine op scripted, the sibling proven never named or changed.**

## Accomplishments

- `bottleRig.ts`: fixture bottle trees under the fake HOME, a scripted engine host, a scripted `spawnAsync`, the per-call bottle-name census and the tree digest. Nothing real runs (T-96-24).
- Task 1 (tracer): provisioning a new per-game bottle recorded end to end, the family wired into `gate_tags.rs` (`FAMILIES` 18), the `KEPT` row and the family floor (18) in `steamBridgeInstallPortComplete.test.ts`.
- Task 2: 31 more cases. provision: reuse (tag `bottle-reuse`, no engine call), create fails (with and without a pre-existing directory), times out, throws, CrossOver missing, foreign name refused, non-CrossOver wine version refused, aborted, built-in engine. stop: own, absent, non-numeric id, protected bottle, kill fails, built-in engine. kill: registered CrossOver, built-in, DRM runner, none, no CrossOver installed, guard refusal, 15 s cap. session end: previous runner bin dir, stock CrossOver, wrong name, no name, no bottle dir, protected bottle. Prefix-sharing ids (`2060`, `206060`) for stop and session end.
- Tag census from `gate_tags`: `bottle-remove-sibling-untouched` 5, `bottle-reuse` 1, `builtin-engine-selection` also recorded.
- Verified: oracle compare run, `sharedBridgeBottleRetired`, `fakeHomeIsolation`, `steamBridgeInstallPortComplete`, `cargo test -p gamelib-steambridge --test gate_tags`, `cargo fmt --check`, `pnpm codecheck`, prettier and eslint on the two TS files.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] KEPT row and family floor in steamBridgeInstallPortComplete.test.ts**
- **Found during:** Task 1
- **Issue:** a new golden family directory fails `KEPT holds the MANIFEST.json of every golden family` until it has a KEPT row, and the family floor must rise with it (the executor note names this)
- **Fix:** added the `bottle_lifecycle` KEPT row and raised the floor from 17 to 18
- **Files modified:** src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
- **Commit:** 4f40f1e40a

**2. [Rule 2 - Missing critical] Extra recorded arms beyond the plan's case list**
- **Found during:** Task 2
- **Issue:** the plan's list omitted arms of the real code that the Rust port must match (DRM runner kill, no CrossOver installed, protected-bottle refusal, create timeout/throw, bare existing directory, already-aborted signal)
- **Fix:** recorded them (32 cases against the plan's "about 17", floor 32)
- **Commit:** 6eb7d9b55b

## Deferred Issues

- `steamBridgeFixtureRedaction.test.ts` fails on three committed `helper_ready` goldens (`SteamID64` rule: `not-logged-on-offline-by-choice-launches`, `not-logged-on-signed-out-holds`, `offline-flag-skips-loginusers-read`). Pre-existing from 96-05, not touched by this plan; the `bottle_lifecycle` goldens carry no `/Users/` path, user name or SteamID64. Logged here for the phase owner.
- `GOLDEN_FILE_FLOOR` in `steamBridgeFixtureRedaction.test.ts` was not raised for this family (prior 96 plans did not raise it either); 96-14 owns the floor reconciliation.

## Known Stubs

None.

## Threat Flags

None. Every engine op is scripted and every bottle is a fixture directory under the fake HOME (T-96-24); every case seeds a sibling and asserts it unchanged and never named (T-96-25).

## Self-Check: PASSED

- FOUND: src/backend/testUtils/steamBridgeOracle/bottleRig.ts
- FOUND: src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/bottle_lifecycle/MANIFEST.json (count 32, floor 32)
- FOUND commits: 4f40f1e40a, 6eb7d9b55b
