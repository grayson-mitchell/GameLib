---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 18
subsystem: steam-bridge
tags: [steam-bridge, helper, c-helper-tests, wire-codec, golden, fake-home, gen-vtables]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "the helper_protocol goldens (96-01) and the Rust helper/protocol.rs they bind (96-04); helper_real.rs (96-16)"
provides:
  - "src/backend/testUtils/steamBridgeHelperWire.ts: the test-only helper frame codec (MAX_FRAME_BYTES, INTERFACE_ORDINAL, CONTROL_ORDINAL, CONTROL_SLOT, BRIDGE_SECRET_ENV, BRIDGE_SECRET_HEX_LEN, HELLO_ROLE_PROBE, STATUS_OK/ERR, WHOAMI_ERR_REASON_*, FrameTooLargeError, FrameTruncatedError, encodeRequest/decodeRequest/encodeResponse/decodeResponse/encodeControl/encodeHello)"
  - "steamBridgeHelperWire.test.ts: replays every helper_protocol golden through that codec (compare only, floor 19)"
  - "helperIntegration.test.ts spawns the compiled bridge_helper.c itself (spawnCompiledHelper / stopCompiledHelper) with no import of helperProcess, helperRegistry, helperSpawn or protocol"
  - "gen_vtables.test.ts reads CONTROL_SLOT from the test codec"
affects: [96-21 (may now delete bridge/protocol.ts and the helper TS), 96-24]

actuals:
  tokens: 9200
  tasks: 3
  commits: 4
plan_head_before: 7a03a3bc7beb94a30eda485e6cb5f690e1112ee8
plan_head_after: 6937badd10b3da1678fe26c3765e69c6760c94b8
commits: 4

tech-stack:
  added: []
  patterns:
    - "A test-only copy of a production codec is held to the recorded goldens by its own replay test, so it, the Rust codec and the recording cannot drift"
    - "A C-binary suite spawns the binary through one local helper (argv, per-app state dir, fresh per-spawn secret, createFakeHomeProfile env) and asserts the binary's own stderr lines and raw replies instead of a TS readiness status"

key-files:
  created:
    - src/backend/testUtils/steamBridgeHelperWire.ts
    - src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts
  modified:
    - src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts
    - meta/__tests__/gen_vtables.test.ts
    - meta/backendDiCeilings/storeManagers.steam.bridge.json

key-decisions:
  - "The codec test replays goldens through an op switch (constants, encodeControl, encodeHello, encodeRequest, encodeResponse, decodeRequest, decodeResponse) and fails on an op it does not know, so a new recorded op cannot pass unreplayed"
  - "retiredSlots in the constants replay is derived (slot numbers below the highest named slot that no CONTROL_SLOT name maps to), so the recorded [3, 13, 14] is checked rather than retyped"
  - "The helper's per-app state dir in the converted suite lives under the fake-HOME profile root (steam-bridge-helper-state/<appId>), so profile.dispose() shreds it; the old suite used the contained-home AppPaths"

patterns-established:
  - "Where a test asserted an ensure status, it now asserts the C behaviour the status was computed from: READY init=failed|dylib-missing for not-inited, READY init=ok plus the WHOAMI reason bytes for the sign-in states, the PIN and READY lines for the pinned dylib"

requirements-completed: [STM-04]

coverage:
  - id: D1
    description: "A test-only codec equals the recorded helper_protocol wire: every golden step replays to the recorded hex, fields, constants or thrown error class and message"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "The C helper's integration suite runs against the compiled helper with no production TS helper underneath; 65 test blocks before and after, every behaviour asserted at the C level"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts (67 jest tests, darwin)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The generator test's CONTROL_SLOT pins survive the deletion of protocol.ts"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "meta/__tests__/gen_vtables.test.ts (396 tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Every spawn in the converted suite uses createFakeHomeProfile()'s env plus only the per-spawn secret (and the fake libsteam_api's own state variable in the WHOAMI block)"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/__tests__/fakeHomeIsolation.test.ts"
        status: pass
    human_judgment: false

duration: 40min
completed: 2026-12-10
---

# Phase 96 Plan 18: The C helper's integration suite freed from the TS helper Summary

**`bridge_helper.c` keeps its full integration suite with no production TypeScript helper underneath: a test-only wire codec held to the 19 `helper_protocol` goldens, a local `spawnCompiledHelper` under the fake-HOME profile, and `gen_vtables.test.ts` on the same codec, so 96-21 can delete `bridge/protocol.ts` and the helper TS.**

## What was built

**Task 1 (tracer), `31e9a6deda` (+ `6937badd10`).** `steamBridgeHelperWire.ts` is `protocol.ts`'s constants, `CONTROL_SLOT`, the two frame error classes and the six codec functions, with the JSDoc trimmed to what a test reader needs and a module doc that says it is test-only and held to the goldens. `steamBridgeHelperWire.test.ts` reads every `helper_protocol` golden from `GOLDEN_ROOT` and replays each step through the codec: encodes compare the hex frame (or, for the 64 KiB cap cases, the frame length and declared length), decodes compare the fields (or the blob length and "every byte is the fill byte" for the max-frame specs), the constants step compares every recorded constant including the retired slots, and a recorded throw compares the error class name and message. The compare never writes. It carries the floor (19, equal to the MANIFEST floor), checks the golden count equals the MANIFEST count, fails an empty family through `assertAtOrAboveFloor`, and has a tampered-input case that proves the compare is not vacuous. The follow-up commit gives the two error classes a real user in the test (instanceof through `toThrow`), because knip flagged them as unused exports.

**Task 2, `3d173aa6d0`.** `helperIntegration.test.ts` no longer imports `helperProcess`, `helperRegistry`, `helperSpawn` or `protocol`, and no longer mocks `backend/logger`. `spawnCompiledHelper(bin, profile, appId, { identityOnly?, steamApiDylib?, fakeSteamState? })` reproduces what the launch spawn did: argv `--appid <id> --port 0` (identity-only: `--appid 480 --port 0 --identity-only --report-appid <id>`, plus `--steam-api-dylib`), a per-appId state dir (identity-only gets an `identity` subdirectory), `env: { ...profile.childEnv(), GAMELIB_BRIDGE_SECRET: <fresh 64-hex> }`, stderr collected into lines, and a resolve on the helper's own appid-matched LISTEN line with a port in 1024..65535, bounded at 8 s and rejecting early if the helper exits. `stopCompiledHelper` waits for exit (SIGKILL after 3 s); `afterAll` kills whatever is left and disposes the profile. The converted tests:

- The D-51-01 tracer test: two appIds, two distinct ports (neither 54550), two `steam_appid.txt` files with the real ids, `READY init=failed|dylib-missing` under the fake HOME, a wrong-secret HELLO answers `STATUS_ERR`, the helper's own secret answers `STATUS_OK`, and a WHOAMI on that authenticated socket answers `STATUS_ERR` with an empty blob (not-inited), then clean teardown and the ports close.
- The identity-only test uses the local spawn's `identityOnly` option, asserts `mode=identity-only` and `appid=480` on the LISTEN line and the `480` file in the `identity` directory.
- The pinned-dylib "through ensureBridgeHelperReady" test is "the full helper AND the identity-only 480 fallback both load the pinned dylib when handed it": both helpers print `PIN source=pinned ... loaded=1` and a `READY` line that is not `init=ok` (the fake InitFlat fails).
- The four "through ensureBridgeHelperReady" sign-in tests assert the raw reply a launch decides from, polled three times on one authenticated probe connection: signed out answers `STATUS_ERR` with `[0x03]` each poll and never a SteamID; account kept but not logged on answers `[0x04]` each poll, and "offline by choice" is the same byte (the helper cannot tell it from a kick, and never answers 0x03); signed in answers `STATUS_OK` with 8 raw bytes; each against `READY init=ok`. The hold, the wait budget, the one `steam-not-signed-in` setup message and the offline-by-choice read are the Rust machine's (`golden_helper_ready`, `helper_real`).

The `backendDiCeilings` entry for this file (1 `jest.mock`) is removed with the mock.

**Task 3, `bf50e183b0`.** `gen_vtables.test.ts` imports `CONTROL_SLOT` from `../../src/backend/testUtils/steamBridgeHelperWire`. Nothing else changed.

## Test counts (T-96-45)

| | `grep -cE '^\s+(test\|it)\('` | jest tests (darwin) |
|---|---|---|
| before (`7a03a3bc7b`) | 65 | not run before |
| after | 65 | 67 (two `test.each` rows) |

Every title is kept except five renamed because the old title named the TS function or its status: "a signed-in Steam is ready on the first helper, with no wait", "a signed-out Steam holds the launch, never reports ready, and ends in exactly one steam-not-signed-in setup message", "account kept but not logged on, NOT offline by choice ...: holds and ends in steam-not-signed-in", "account kept but not logged on, offline by choice: ready on the first helper, with no wait", and "through ensureBridgeHelperReady the full helper AND the identity-only 480 fallback both load the pinned dylib". Each keeps its assertion at the C level as described above.

## Carry-forward from 96-16

- [x] `helper_real.rs` already covers two appIds on distinct ports and the identity-only (480) LISTEN case; this plan did not duplicate it as a Rust test. The TS tracer and identity-only tests stay as the C-level assertions of the same facts (they were never in Rust-only form).
- [x] The unknown-ordinal frame case landed in `helperIntegration.test.ts` as "an unknown ordinal frame answers STATUS_ERR and keeps the connection open for the next frame", converted to the local spawn and extended: the same unknown ordinal is refused unauthenticated and, after a HELLO with the helper's own secret, authenticated, and the connection keeps serving HEALTH after each.
- [x] The authenticated direct-spawn round trips stay in `helperIntegration.test.ts` unchanged, on `startAuthHelper` and `authedEnv` (all spawn `compiledHelperPath` directly with the fake-HOME env plus the secret): "WR-03: wrong / empty HELLO is refused and DRAIN stays refused; a matching HELLO authenticates; a later wrong HELLO de-authenticates (D-D)", the WR-03 reconnect and role tests, and the P58 connection-table tests. The tracer test now also does one authenticated HELLO plus WHOAMI round trip against a `spawnCompiledHelper` helper.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] knip flagged two unused exports of the new codec**
- **Found during:** verification after Task 3 (`pnpm find-deadcode`)
- **Issue:** `FrameTooLargeError` and `FrameTruncatedError` were exported by the new file and imported nowhere, a new knip finding.
- **Fix:** the codec test asserts the decoders throw them as real instances.
- **Files modified:** `src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts`
- **Commit:** `6937badd10`

**2. [Rule 3 - Blocking] The helper suite's `jest.mock('backend/logger')` and its ceiling entry**
- **Found during:** Task 2
- **Issue:** the mock existed only for the production helper's logging; with that import gone it would be dead, and `meta/backendDiCeilings/storeManagers.steam.bridge.json` carried a ceiling of 1 for the file.
- **Fix:** removed the mock and the ceiling entry (`backendDiCeilings.test.ts` stays green, 133 tests).
- **Files modified:** `helperIntegration.test.ts`, `meta/backendDiCeilings/storeManagers.steam.bridge.json`
- **Commit:** `3d173aa6d0`

**Total deviations:** 2 auto-fixed. **Impact:** none on scope.

## Verification

- `steamBridgeHelperWire.test.ts`: 23 passed.
- `helperIntegration.test.ts` (this Mac, real clang compile): 67 passed. `helperNetHarness.test.ts` and `fakeHomeIsolation.test.ts`: 41 passed.
- `gen_vtables.test.ts`: 396 passed. `backendDiCeilings.test.ts`: 133 passed.
- `pnpm codecheck` clean; `npx prettier --check` and `eslint` clean over every file written.
- `grep -cE "from '\.\./(helperProcess|helperRegistry|helperSpawn|protocol)'" helperIntegration.test.ts` prints 0; `grep -c "bridge/protocol'" gen_vtables.test.ts` prints 0.

## Deferred / out of scope

`pnpm find-deadcode` still reports knip findings in `src/backend/testUtils/steamBridgeOracle/bottleRig.ts` and `helperRig.ts` (`createBottleSpawn`, `scriptEngineHost`, `answerWith`, `createScriptedSocketFactory` and their types). They predate this plan and are in files it does not touch.

## Known Stubs

None.

## Threat Flags

None. The only new process surface is the existing helper spawn, under `createFakeHomeProfile()`.

## Self-Check: PASSED

Created files found: `src/backend/testUtils/steamBridgeHelperWire.ts`, `src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts`. Commits `31e9a6deda`, `3d173aa6d0`, `bf50e183b0`, `6937badd10` are ancestors of HEAD.
