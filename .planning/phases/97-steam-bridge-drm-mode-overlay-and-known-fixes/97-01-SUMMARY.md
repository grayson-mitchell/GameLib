---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 01
subsystem: testing
tags: [steam-bridge, oracle, golden, launch-head, jest, recorder, gate-tags]

requires:
  - phase: 96.2
    provides: the Rust launch op (`steambridge_launch`) and the `LaunchInput` payload the head builds; the deleted `launch_flow` recorder is the model
  - phase: 95
    provides: the steamBridgeOracle harness (fake HOME profile, scripted Rust seam, golden writer, manifest floor) and the `launch_flow` goldens
provides:
  - "the `launch_head` golden family (49 cases, MANIFEST count 49, floor 49) recorded from the real TS head: the contract 97-09 (engine) and 97-10 (`head::run`) replay"
  - "src/backend/testUtils/steamBridgeOracle/headRig.ts: createHeadRig, HEAD_APP, headExePath, seedHeadBottle, scriptHeadScans, seedOverlayOverride, seedGameEnv, seedKnownFix, seedKnownFixProfile, seedBridgeVerdictStore, seedDirectLaunchVerdict"
  - "src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts: the launch_head recorder and LAUNCH_HEAD_FLOOR (49)"
  - "FAMILIES entry launch_head in src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs (26 families)"
  - "case list (case [tag]: rustInvoke channels recorded, in order of first call):"
    - "launch_head--already-placed-reuses-persisted-versions [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--bridge-not-installed-exe-gone [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, engine_selection_clear"
    - "launch_head--bridge-not-installed [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, engine_selection_clear"
    - "launch_head--ceg-refused [ceg-dead-end]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, knownfix_report_detected, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--ceg-user-forced-bridge-proceeds [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, knownfix_report_detected, steambridge_launch"
    - "launch_head--dll-override-overlooting [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--drm-arm-taken [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, scan_steam_drm, engine_bottle_reconcile_marker, engine_preflight_crossover, steambridge_session_phase, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-builtin-dxvk-failed-continues [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_place_shim, steambridge_launch"
    - "launch_head--engine-builtin-when-crossover-missing [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_place_shim, steambridge_launch"
    - "launch_head--engine-crossover-restore-dxvk-failed [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-offline-crossover-missing-refused [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, engine_is_crossover_missing, engine_selection_clear"
    - "launch_head--engine-override-unavailable [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_selection_clear"
    - "launch_head--engine-prepare-bottle-busy [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-prepare-marker-newer [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-prepare-other-reason-refuses-silently [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-prepare-shared-bottle [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_selection_clear"
    - "launch_head--engine-record-decision-rejects-still-launches [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--engine-selection-rejected [builtin-engine-selection]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_selection_clear"
    - "launch_head--exe-not-resolved-when-the-resolver-rejects [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--exe-not-resolved [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--head-step-throws-reports-launch-failed [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_place_shim, engine_selection_clear, steamlib_bridge_failed"
    - "launch_head--in-flight-join [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-env-and-launch-args [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-exe-override-applied [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-exe-override-missing-ignored [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-run-in-prefix-runs-a-wine-command [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-shim-lines-in-helper [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--known-fix-winetricks-verb [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, wine_winetricks_install, steambridge_launch"
    - "launch_head--launch-target-unsafe-working-dir-uses-the-install-root [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--launch-target-working-dir-is-the-start-folder [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--no-steam-api-direct [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--offline-uses-stored-target [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, engine_is_crossover_missing, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--op-not-started [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch, engine_selection_clear"
    - "launch_head--op-rejects [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch, engine_selection_clear"
    - "launch_head--per-game-env-replaces-a-global-entry [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--placed-miss-launches-with-every-shim-path [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--placed-persists-scan-verdict [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--shim-not-built-x86-reads-as-refresh-failed [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--shim-refresh-failed [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--shim-reply-malformed-reads-as-refresh-failed [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--stale-steamstub-cleared [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--tcp-plain-plays [launch-verified-relaunch]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--win64-no-shim [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steamlib_bridge_failed, engine_selection_clear"
    - "launch_head--withheld-direct [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_place_shim, steambridge_launch"
    - "launch_head--without-steam-applies [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, steambridge_session_phase, engine_decide_launch, engine_bottle_prepare, engine_state_record_decision, steambridge_bottle_stop, steambridge_launch"
    - "launch_head--without-steam-fallback-hands-back-a-route [none]: steamlaunch_play"
    - "launch_head--without-steam-late-drm-falls-back [none]: steambridge_bottle_settle, steamlib_bridge_running, steambridge_resolve_launch_exe, scan_contained_real, scan_steamstub_section, scan_steam_drm, engine_selection_clear, steamlaunch_play"
    - "launch_head--without-steam-once-does-not-qualify [none]: no rustInvoke"
    - "launch_head--without-steam-verdict-does-not-apply-uses-steam [none]: steamlaunch_play"
affects: [97-04, 97-08, 97-09, 97-10, 97.1, 97.3]

actuals:
  tokens: 177000
  tasks: 3
  commits: 3
plan_head_before: eb3a5cd033ab813de5067455a2e5a3d91c8c82b0
plan_head_after: e8820142147eec3178c1dc7f4213e8b5e5d19585

tech-stack:
  added: []
  patterns:
    - "record-before-port head recorder: drive the real TS entry over a fake HOME, script every rustInvoke, record the exact steambridge_launch payload"
    - "stack-gated scripted throw (factsReadThrows) to reach a head catch that no scripted Rust answer can reach"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/headRig.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_head/MANIFEST.json
    - "src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_head/launch_head--*.json (49 cases)"
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs

key-decisions:
  - "A rejected steambridge_launch reads as not started and is silent in the TS head (parseLaunchReply narrows it), so `op-rejects` records no setup frame and no failed mark; the head's own `bridge-launch-failed` frame is recorded by a separate case that makes a head step throw"
  - "backend/connectivityNow is mocked by the recorder (as the deleted launch_flow recorder did): an online monitor still falls through to a real DNS lookup, so the rig owns the answer"
  - "The per-title overlay override is seeded off in every case: prepareTcpOverlay prepares no clone and the payload's arms.overlay is false (the overlay is 97.2's to record)"
  - "A without-Steam case scripts its verdict by seeding the verdict's own cache record, so no PICS, PE or exe probe runs"

patterns-established:
  - "Seeds that two helpers share (the per-title config file holds both the overlay choice and the per-game env) merge into one file with a fixed key order, so either order gives the same seed bytes"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "headRig.ts rebuilds the head rig over the oracle fake HOME: per-game bottle, scripted Rust seam that rejects an unscripted channel by name, scripted wine runner, overlay/known-fix/env/verdict seeds"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamBridgeLaunchHead.oracle.test.ts src/backend/__tests__/fakeHomeIsolation.test.ts (58 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The launch_head recorder records the TCP tracer and 48 more cases (refusals, routing, CEG, direct launches, verdict persistence, in-flight join, op answers, DRM hand-off point, without-Steam, known fixes, engine selection) with the exact steambridge_launch payload"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "steamBridgeLaunchHead.oracle.test.ts compare mode, 49 cases byte for byte, manifest count 49 floor 49"
        status: pass
    human_judgment: false
  - id: D3
    description: "gate_tags.rs names launch_head, so the gate reads its manifest and case tags"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steambridge --test gate_tags (13 passed)"
        status: pass
    human_judgment: false

duration: 50min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 01: The Bridge Launch Head Recorder Summary

**The TS bridge launch head (G26 gate, `launchBridgeGameBody`, `fireBridgeWineLaunch`, `launchBridgeWithoutSteam`) is recorded as a 49-case `launch_head` golden family over a fake HOME, every case holding the rustInvokes, frames, toasts, wine commands, logs and the exact `steambridge_launch` payload the Rust head must build.**

## Performance

- **Duration:** about 50 min
- **Tasks:** 3 (one tracer, two auto), 3 task commits
- **Files:** 4 source files plus 50 golden files, no production TypeScript touched

## Accomplishments

- `headRig.ts` is the launch rig rebuilt for today's head (the deleted `launchRig.ts` and `bottleRig.ts` read through `git show`, not restored). It scripts every rustInvoke through the harness, so an unscripted channel rejects by name and fails the case. No wine, CrossOver, helper or Steam runs.
- The tracer `launch_head--tcp-plain-plays` (tag `launch-verified-relaunch`) records one TCP Play from the settle cancel (`steambridge_bottle_settle`) and the running-set report to `steambridge_launch`: `helper` with the shim path and interface versions, `settings.wineCrossoverBottle` `GameLibSteamBridge-206060`, command parts, start folder, `arms` all false, `wineLog` null.
- Every arm 97 ports is a case: exe unresolved (and a rejecting resolver), bridge not installed (no bottle, exe gone), win64-no-shim, shim refresh failed (three spellings), CEG refused and user-forced, no-steam-api, withheld, placed and placed-miss with persisted verdicts, stale SteamStub clear, the in-flight join, op not started or rejected, the DRM hand-off point, the without-Steam route (applies, late DRM, one-shot, verdict not applying, fallback handing back a route), per-game env, known-fix env/args/exe override/shim lines/winetricks/runInPrefix, the Overlooting DLL override, the stored working directory, and 11 engine-selection outcomes (all tagged `builtin-engine-selection`).
- `gate_tags.rs` names `launch_head` (26 families, sorted); the manifest and tags pass the gate.

## Task Commits

1. **Task 1 (tracer): the head rig records one TCP Play** - `b10c8259aa` (test)
2. **Task 2: refusal, routing, without-Steam, join and DRM hand-off arms** - `5423087c53` (test)
3. **Task 3: settings, known-fix and engine-selection arms** - `e882014214` (test)

The tracer gate ran in the default end-of-phase mode with an automated-only verify: its verify command re-ran green (write then compare, `fakeHomeIsolation`, `gate_tags`, `cargo fmt`, `codecheck`, prettier), so expansion continued.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's expectation] `op-rejects` does not send `bridge-launch-failed` in the TS head**
- **Found during:** Task 2
- **Issue:** the plan says a rejecting op sends `bridge-launch-failed` with the failed mark. In the recorded TS, `steambridgeLaunch(...).then(parseLaunchReply, parseLaunchReply)` narrows a rejection to `{ started: false }` with one warning, so the head answers false, drops the engine selection, and sends no setup frame and marks nothing. The `bridge-launch-failed` frame belongs to the head's own catch (a head step that throws before the op).
- **Fix:** `op-rejects` records the TS behaviour as it is. A new case `head-step-throws-reports-launch-failed` reaches the catch through the rig's `factsReadThrows` (the bottle facts read throws, stack-gated to `bridgeBottleFacts`), and records `bridge-launch-failed`, `fallbackAvailable: true`, the failed mark and the engine selection drop.
- **Files modified:** headRig.ts, steamBridgeLaunchHead.oracle.test.ts
- **Impact for 97-10:** its must-have "op rejected (bridge-launch-failed with fallbackAvailable true)" does not match the TS goldens. Decide in 97-10 whether the Rust head matches the TS (a rejected op is silent) or records a deliberate delta.
- **Commit:** 5423087c53

**2. [Rule 3 - Blocking] connectivity cannot be scripted through the online monitor alone**
- **Found during:** Task 1
- **Issue:** `checkConnectivityNow` short-circuits only on a monitor `offline`; an online monitor falls through to the OS interface check and a real DNS lookup.
- **Fix:** the recorder mocks `backend/connectivityNow` (as the deleted `launch_flow` recorder did) and the rig sets the monitor to match, so no DNS lookup ever runs.
- **Commit:** b10c8259aa

**3. [Rule 3 - Blocking] the known-fix winetricks verb is a Rust channel, not a wine command**
- **Found during:** Task 3
- **Issue:** the plan expects "one recorded wine command with the verb". The verb runs through `winetricksInstallVerbs` (`wine_winetricks_install`), and only `runInPrefix` and the DLL override reach `runWineCommand`.
- **Fix:** `known-fix-winetricks-verb` records the `wine_winetricks_install` rustInvoke and the `winetricks` status frame; `known-fix-run-in-prefix-runs-a-wine-command` and `dll-override-overlooting` record the wine commands.
- **Commit:** e882014214

**4. [Rule 3 - Blocking] knip ratchet flagged three new exports**
- **Found during:** Task 3 (`pnpm find-deadcode`)
- **Fix:** `headBottleNameOf`, `RecordedWineCommand` and `RecordedDrmSetup` are no longer exported.
- **Commit:** e882014214

### Additions beyond the plan's case list

Cases the plan did not name, added because the head has the arm: `shim-not-built-x86-reads-as-refresh-failed`, `shim-reply-malformed-reads-as-refresh-failed`, `placed-miss-launches-with-every-shim-path`, `without-steam-verdict-does-not-apply-uses-steam`, `without-steam-fallback-hands-back-a-route`, `known-fix-run-in-prefix-runs-a-wine-command`, `launch-target-working-dir-is-the-start-folder`, `launch-target-unsafe-working-dir-uses-the-install-root`, `engine-prepare-bottle-busy`, `engine-prepare-other-reason-refuses-silently`, `head-step-throws-reports-launch-failed`.

Not recorded: the built-in engine download (`needsDownload`, `engine_fallback_ensure`): its cancel id is a random UUID in the rustInvoke args, so a golden would differ on every run. The plan's list did not name it.

**Total deviations:** 4 auto-fixed (1 plan-expectation correction, 3 blocking). **Impact:** the goldens hold what the TS does; one 97-10 must-have needs a decision (see deviation 1).

## Notes for the replaying plans

- 97-09 replays `launch_head--engine-builtin-when-crossover-missing` and the other `engine-*` cases; their rustInvokes are in the `provides` list above. The decision shapes and prepare replies are scripted in the recorder (`CROSSOVER_DECISION`, `builtinDecision`).
- 97-10 replays the rest. `launchInput` in each step is the exact `LaunchInput` to build (also the `steambridge_launch` args in `rust`). The pin id `wine-staging-11.20` appears in one engine log line (`engine-offline-crossover-missing-refused`), so a pin bump re-records that case.
- Every case seeds `steamOverlayOverride: off`, so `overlay` is `false` in every payload; the overlay goldens are 97.2's.
- The DRM arm is recorded up to the `drmLaunchSetup` input and its scripted `component-missing` error; the DRM success path is 97.1's.
- The seed holds the bottle files, the per-title config (overlay choice and per-game env), the fix files and the stores (`steam_metadata`, `steam_direct_launch_verdict`); `bridgeRecord` in each step is the app's stored bridge record after the call.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None. The recorder spawns nothing (T-97-01: no `spawnAsync` is given, every channel is scripted, `fakeHomeIsolation.test.ts` passes) and every golden path is `<HOME>`-relative (T-97-02: the recorder asserts no `/Users/` and no `unscripted` in a step).

## Self-Check: PASSED

- headRig.ts, the recorder, MANIFEST.json and the tracer golden exist; 49 golden cases plus the manifest.
- Commits b10c8259aa, 5423087c53 and e882014214 are ancestors of HEAD.
- `launch_head` is in `FAMILIES` (gate_tags passes, 13 tests).
- No production TypeScript changed: `git diff eb3a5cd033 HEAD -- src/backend/storeManagers` is empty.
- Acceptance: 49 goldens (at least 35), 11 `builtin-engine-selection` lines (at least 9), 4 `LAUNCH_HEAD_FLOOR` lines (at least 2).
