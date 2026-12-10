---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 25
subsystem: steam-bridge
tags: [steam-bridge, session, deadline, stop, oracle, golden, session_monitor, tracer, deadline-fired, stop-mid-session]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-23: sessionRig.ts (createSessionRig, recordMonitorCallbacks, scriptedListing, sessionBottle), the session_monitor family at 31 with its KEPT row and gate_tags entry; 96-20: launchRig.ts buildLaunchHandle"
provides:
  - "sessionRig.ts createDeadlineRig: the launch rig's scripted handle over the session rig's real monitors, the engineDeadlineFired listener registerEngineDeadlineFired installs (a case delivers Rust's frame to it), one ordered effects list (Rust calls, spawns, frames, toasts, monitor stops, record clears), the i18next.t call arguments"
  - "session_monitor goldens: 14 more (45 cases plus MANIFEST.json): the fired deadline and its effects in order, the five cancel reasons, the G5 selection fallback, an unknown key, a failed wineserver -k, and stopBridgeSession in five arms"
  - "SESSION_MONITOR_FLOOR 45, MANIFEST 45/45, GOLDEN_FILE_FLOOR 762; gate_tags counts deadline-fired 5 and stop-mid-session 6"
affects: [96.2 (the fired deadline's effects move into Rust and bridgeDeadlines goes, against these goldens), 96.4 (stopBridgeSession), 96-26 (rig exports)]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: af41507886708f4bf4af9b2defefbc3e438effbf
plan_head_after: abda4f029dbb741f03fb9ed100d37dc959e9447a
commits: 2

tech-stack:
  added: []
  patterns:
    - "A deadline step is `holdRecord`, `select`, `arm`, `cancel`, `bind`, `startMonitor`, `tick`, `launcherExited`, `fire` or `stop`; each closes with the deadline handles' states, the launch record, the engine selection, the monitor's phase, the ordered effects and the translations"
    - "`i18next.t` is spied (call-through): no catalog is loaded, so a golden holds the key, inline default and interpolation options of each call (the didn't-start body's `{ title, seconds: 180 }`), not rendered text"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/session_monitor/ (14 session_monitor--deadline-* and session_monitor--stop-* cases)
  modified:
    - src/backend/testUtils/steamBridgeOracle/sessionRig.ts
    - src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/session_monitor/MANIFEST.json

key-decisions:
  - "The bottle kill is a spawned `wineserver -k` (timeout 15000 ms on the fired deadline, none on Stop) after `engine_cx_resolve_bin_dir`, then `engine_bottle_reap_survivors`; `engine_bottle_kill_wineserver` is the non-CrossOver engine's path, which needs a real wineserver binary on disk, so the recordings use the stock CrossOver selection and the effects list notes the spawn"
  - "The launch's own `onStopped` (a closure in gameBridgeWineLaunch.ts, not exported) is mirrored in the rig by its two effects that matter to the deadline: the record clear and the selection drop"
  - "The new cases share the one session_monitor family and MANIFEST, with a `deadline: true` marker on the case type, and the first 31 goldens stay byte-identical"

patterns-established:
  - "A rig that names `onBridgeLaunchDeadline` or `stopBridgeSession` is listed in that schedule row's usedBy (steamLaunchShimSchedule.test.ts)"

requirements-completed: [STM-04]

duration: about 50min
completed: 2026-12-10
---

# Phase 96 Plan 25: The launch deadline and Stop recorded from the real TS Summary

**The real `armBridgeLaunchDeadline`, `bindDeadlineToMonitor`, the TS `bridgeDeadlines` callback map, the `engineDeadlineFired` listener, `onBridgeLaunchDeadline` and `stopBridgeSession` driven over the session rig's real monitors: 14 more `session_monitor` goldens (45 in all) that 96.2 ports the deadline's effects against before it deletes the callback map.**

## Accomplishments

- **Tracer (`deadline-fires-and-stops-the-session`, tag `deadline-fired`):** Rust's `engineDeadlineFired { key, reason }` frame, delivered to the registered listener, runs the stored callback once; the effects land in this order: monitor stop, `engine_cx_resolve_bin_dir`, `wineserver -k` of the app's own bottle with the 15,000 ms cap, `engine_bottle_reap_survivors`, `steambridge_helper_stop`, the launch record cleared, `engine_selection_clear`, the `done` frame, the toast and the didn't-start dialog with `{ title: 'Launch Fixture', seconds: 180 }`.
- **Cancel reasons:** `first-match` (a real monitor's first sighting; the late frame runs nothing), `launcher-exited` (a second cancel reaches Rust never), `launch-error`, `superseded` (the second arm replaces the first handle here with no cancel sent; one callback runs, once), `monitor-unavailable` (`bindDeadlineToMonitor` with no monitor stands an armed deadline down at once).
- **Edges:** the monitor's `onStopped` clears the record and the selection first (59 UAT G5), and the fired deadline still logs the engine seen at arm time and finishes the stop; a frame for an unknown key leaves the armed deadline armed; a failed `wineserver -k` is logged and every later effect still runs.
- **Stop (`stopBridgeSession`, tag `stop-mid-session`):** the app's own per-game bottle (the bottle stop, the helper stop, the monitor stop, in that order), a record naming a foreign bottle (refused, no kill, helper and monitor still stopped), a pending `starting` monitor ended with the terminal `done` and no kill, nothing running (answers false, nothing touched), and a failed bottle stop (still stops the helper and the monitor, answers true).

## Task Commits

1. **Task 1: tracer, a launch deadline fires and its effects run in order** - `b2256afac1` (`test(96-25)`)
2. **Task 2: the deadline's other arms, Stop and the final floor** - `abda4f029d` (`test(96-25)`)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Plan fact] The kill is a spawn, not `engine_bottle_kill_wineserver`**
- **Found during:** Task 1 (reading the first recorded golden)
- **Issue:** The plan's tracer expected `engine_bottle_kill_wineserver` for the bottle kill. Under the stock CrossOver selection `killBottleWineServer` resolves the bin dir and spawns `wineserver -k` (the harness records it in `spawns` with `timeoutMs: 15000`); the Rust channel is the non-CrossOver engine's path and needs a wineserver binary on disk.
- **Fix:** Recorded the real behavior: the effects list notes `spawn wineserver -k`, the step's `spawns` holds the 15,000 ms cap, and the failure case makes the spawn reject (`killFails`).
- **Files modified:** sessionRig.ts, the oracle test
- **Commit:** b2256afac1, abda4f029d

**2. [Rule 3 - Blocking] steamLaunchShimSchedule.test.ts usedBy rows**
- **Found during:** Task 1 verification
- **Issue:** sessionRig.ts now names `onBridgeLaunchDeadline` and `stopBridgeSession`, which the schedule's "named by exactly its usedBy files" check rejects.
- **Fix:** Added sessionRig.ts to both rows' `usedBy`, with a comment.
- **Files modified:** src/backend/__tests__/steamLaunchShimSchedule.test.ts
- **Commit:** b2256afac1

**3. [Rule 2 - Missing] i18next arguments recorded**
- **Issue:** With no catalog the dialog's rendered text is the key, so the title and `180` seconds the plan asks for would not be in the golden.
- **Fix:** Spied `i18next.t` (call-through) in the rig and recorded each call's key, default and options per step.
- **Commit:** b2256afac1

**Total deviations:** 3, none changes what the plan set out to record. The launch rig's `launch_flow` `deadline-fires-*` goldens were not duplicated: these cases record what the fired callback does, those record what the launch does when it finds the deadline fired.

## Known Stubs

None.

## Issues Encountered

None beyond the deviations.

## Self-Check: PASSED

- sessionRig.ts, the oracle test and the 14 new `session_monitor--deadline-*` / `session_monitor--stop-*` goldens exist; `ls .../session_monitor | grep -c '^session_monitor--'` prints 45; `grep -c '"deadline-fired"'` of the tracer golden prints 1 and `steambridge_helper_stop` appears in it.
- Commits `b2256afac1` and `abda4f029d` are ancestors of HEAD.
- Jest (session_monitor write then compare twice, sharedBridgeBottleRetired, steamLaunchShimSchedule, steamBridgeFixtureRedaction, steamBridgeInstallPortComplete) passes; `cargo test -p gamelib-steambridge --test gate_tags` passes with deadline-fired 5 and stop-mid-session 6; prettier and eslint are clean on the edited files.
