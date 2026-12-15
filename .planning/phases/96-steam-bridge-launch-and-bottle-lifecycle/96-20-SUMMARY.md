---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 20
subsystem: steam-bridge
tags: [steam-bridge, launch, oracle, golden, recorder, launch_flow, tracer]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-17: ensureLaunchHelperReady is one steambridge_helper_ensure call, so the launch body's helper seam is a recorded rustInvoke"
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-11: bottleRig.ts (scriptEngineHost, createBottleSpawn, captureBottleLogs) reused for the launch's engine channels, wineserver stop and log capture"
provides:
  - "launchRig.ts: buildLaunchHandle, seedLaunchBottle, seedOverlayOverride, seedKnownFixProfile, launchExePath, readWrittenCfg, scriptLaunchScans, redactStep"
  - "steamBridgeLaunchFlow.oracle.test.ts: the launch_flow recorder (30 cases, LAUNCH_FLOW_FLOOR 30)"
  - "the launch_flow golden family: launchBridgeGameBody recorded from the real TS after the helper cutover, with D-06's inputs to the wine launch as data"
  - "gate_tags FAMILIES 19, the launch_flow KEPT row and family floor 19 in steamBridgeInstallPortComplete, GOLDEN_FILE_FLOOR 690"
affects: [96-21 (second half of the launch recording, reuses launchRig), 96-22 (raises the family floor and tag floors), 96-23 (monitor, deadline and stop family: the rig's monitor fake exposes the callbacks), 96.2 (golden_launch_flow.rs replay)]

actuals:
  tokens: 93900
  tasks: 2
  commits: 2
plan_head_before: 4b2c685c851295cf308f9cf54b6ee926b280b930
plan_head_after: 1c186d12f9139c918be52ca16eb3f4ef85afb88b
commits: 2

tech-stack:
  added: []
  patterns:
    - "The launch recorder builds a SteamGameHandle over createTestManagerDeps with real stores, real session state and the harness's scripted Rust seam; only the command runner, the monitors, connectivity, the DRM setup and spawnAsync are fakes"
    - "A case's Rust replies are a function of a CaseContext (exe path, shim path, HOME), laid over a default script, so a refusal arm is one override"
    - "The launch secret is a synthetic 64-hex string replaced by <secret> across the whole closed step; the test also asserts no bare 64-hex string and no 'unscripted' text reaches a golden"
    - "In-app dialog ack ids are a counter in the rig, not the real table's random UUIDs, so a golden is byte-stable"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/launchRig.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/ (30 launch_flow--*.json cases)
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts

key-decisions:
  - "The TCP launch cases run with the Steam overlay switched off by the user's own per-game setting (seeded in GamesConfig), so no overlay payload rides along; one case leaves it on its default and records the overlay-unavailable arm (Mac Steam dylibs absent in the fake HOME), which launches without it"
  - "The game's wine launch never settles and the monitor fake stays silent: the monitor, deadline and stop behaviour is 96-23's family"
  - "Seeded exes are plain text (`MZ ...`, `.bind` for SteamStub), not PEs, so a golden's seed holds text and the Rust replay seeds the same bytes; the shared stubRustScan tells them apart"
  - "steamlib_bridge_failed answers the owner's real session shape at a rising rev, so the recorded mark is the one the mirror applies"

patterns-established:
  - "A launch case that reaches a channel it did not script would be swallowed by a caller that logs and goes on, so the test refuses any golden whose text contains 'unscripted'"

requirements-completed: [STM-04]

duration: 13min
completed: 2026-12-10
---

# Phase 96 Plan 20: The launch body recorded from the real TS (first half) Summary

**`launchBridgeGameBody` recorded end to end from the real TypeScript after the helper cutover: one TCP-bridge Play (tag `launch-verified-relaunch`) and 29 more cases covering every refusal arm, the direct launches and the data the Rust launch op will take as input, 30 goldens in the new `launch_flow` family.**

## Performance

- **Duration:** about 13 min
- **Started:** 2026-12-10T04:39Z
- **Completed:** 2026-12-10T04:52Z
- **Tasks:** 2 (a tracer and an auto task)
- **Files:** 36 changed (5 hand-written, 31 golden files)

## Accomplishments

- **Tracer (`launch_flow--tcp-bridge-launch-succeeds`):** the recorded `rust` list holds the exe resolve, the DRM probe scans, the engine decision, the bottle prepare, the decision record, the wineserver stop and survivor reap the launch makes on every CrossOver launch, the shim placement, the helper ensure answering ready, the deadline arm, the shared-redist pass, the ledger mark and the bridge-running set, in call order. `files.created` holds `gamelib_bridge.cfg` beside the shim with the secret as `<secret>`; the command runner records one wine launch (final settings, command parts, start folder, `wait: false`, `protonVerb: run`); the monitor records one start (`kind: bridge`); the answer is `true`.
- **Refusal arms recorded with their frames and the session mark:** exe not resolved (resolver answers null, and rejects), bridge not installed (bottle absent, exe gone), engine selection failure (override unavailable, bottle busy), shim not built (x86, and the Win64 reason), shim error, a malformed placement reply, the CEG refusal (`drm-wrapped`), helper not ready with a bridge cause (`unreachable`, `not-inited`, a rejected ensure) which marks the session failed and offers the fallback, and with a Steam-state or other-session cause (`steam-not-running`, `steam-not-signed-in`, `other-session-playing`) which sends no mark and no fallback, and the cfg write error (exe outside the bottle, shim path outside the bottle).
- **Direct launches and the D-06 inputs as data:** no-steam-api and withheld (no helper, no cfg), without Steam (`withoutSteam` args ride in the command parts; no shim, helper or cfg), the without-Steam DRM fallback (`onNeedsSteam`), the DRM-mode arm (only that it was taken and the `drmLaunchSetup` input it was handed), fallback-identity (limited-functionality notice), a fresh placement with a verdict (its interface-version pool in the cfg), known-fix shim features (`fix.` lines in the cfg, an unknown feature dropped), offline (the offline flag reaches the resolver and the ensure), and overlay-unavailable (launches without it).
- **Gates:** `gate_tags.rs` `FAMILIES` is 19 and names `launch_flow`; the family has a `KEPT` row and the family floor is 19 in `steamBridgeInstallPortComplete`; `GOLDEN_FILE_FLOOR` is 690 (30 cases plus the MANIFEST over the 659 before); `LAUNCH_FLOW_FLOOR` is 30.

## Task Commits

1. **Task 1: Tracer** - `ab29520d1c` (test) - launchRig.ts, the recorder with the tracer case, gate_tags/KEPT/family floor, floor 661
2. **Task 2: Refusal and direct-launch arms** - `1c186d12f9` (test) - 29 more cases, deterministic dialog ack ids, known-fix and overlay seeds, floors 30 and 690

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The first recording was not byte-stable: in-app dialog frames carried a random UUID ack id**
- **Found during:** Task 2 (the compare run after the first write run)
- **Issue:** `engine-selection-fails-*` and `drm-arm-taken` send `showDialog` frames whose `ackId` comes from the real display-ack table (`randomUUID()`), so each run differed and the compare failed.
- **Fix:** the rig builds the `dialogs` host service over a real display-ack table whose `newId` is a counter (`ack-1`, ...).
- **Files modified:** src/backend/testUtils/steamBridgeOracle/launchRig.ts
- **Commit:** 1c186d12f9

**2. [Rule 1 - Bug] The first scripted `steamlib_bridge_failed` answer (`null`) made the real shim log "answered a reply that is not { rev, inFlight, aborted, bridgeFailed }" into the goldens**
- **Found during:** Task 2 (reviewing the recorded logs of the first full write run)
- **Issue:** an unrealistic reply put a warning into every refusal case that marks the session.
- **Fix:** the default script answers the owner's session shape at a rising `rev`; `knownfix_report_detected` answers `disabled` (the CEG case reaches it).
- **Files modified:** src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
- **Commit:** 1c186d12f9

### Plan variances (not defects)

- The plan expected about 16 cases (acceptance: at least 16); 30 are recorded because each distinct refusal cause and each seed-dependent cfg member is its own arm.
- The rig defaults the Steam overlay to the user's per-game `off` (a seeded `GamesConfig/<appId>.json`) rather than leaving the default `on`, because with the overlay on and no Mac Steam in the fake HOME the launch would run the overlay's setup failure on every case. That arm has its own case, `overlay-unavailable-launches-without-it`.
- The rig exposes `monitorCallbacks` so a later case can drive the session's end, as the plan describes; no case in this plan drives it (96-23's family).

Otherwise the plan was executed as written.

## Known Stubs

None. The rig's scripted pieces (command runner, monitors, connectivity, Rust replies) are the recorder's design, not unwired product code.

## Threat Flags

None. T-96-48 holds: nothing runs wine, CrossOver, the helper or Steam; the harness rejects an unscripted channel by name and the test refuses a golden containing `unscripted`. T-96-49 holds: the secret is `<secret>` in every golden, the test asserts no bare 64-hex string and no `/Users/` path, and `steamBridgeFixtureRedaction` scans the family.

## Carry-forward (for the plan that receives it)

- **96-21 / 96-22:** `launch_flow` is recorded at floor 30. The cases now carry the tags `launch-verified-relaunch`, `ceg-dead-end`, `builtin-engine-selection` and `helper-steam-wait`; `gate_tags.rs` `TAG_FLOOR` is unchanged here, so whichever plan owns the live-gate tag floors decides whether to count them.
- **96.2:** where the real helper ensure sends its own `steamBridgeSetupRequired` frame for a Steam-state cause, the recorder scripts the ensure, so only the launch's own frame is recorded. 96.2 owns how the two compose when the launch op calls the ensure in process.
- **96.2:** the recorded `engine_cx_resolve_bin_dir` / `wineserver -k` / `engine_bottle_reap_survivors` triple appears in every CrossOver TCP launch before the shim placement (the overlay preparation's probe-server stop); the Rust launch op must keep that order.

## Self-Check: PASSED

- FOUND: src/backend/testUtils/steamBridgeOracle/launchRig.ts
- FOUND: src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/MANIFEST.json (30 cases)
- FOUND: commit ab29520d1c, commit 1c186d12f9
- Verified: jest (launch flow oracle, fakeHomeIsolation, port-complete, redaction: 133 passed), `cargo test -p gamelib-steambridge --test gate_tags` and `--test golden_loader` (passed), `cargo fmt --check`, `pnpm codecheck`, eslint and `prettier --check` clean on the changed TS files; the write run and two compare runs produce identical bytes.
