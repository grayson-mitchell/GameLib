---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 23
subsystem: steam-bridge
tags: [steam-bridge, session, monitor, oracle, golden, recorder, session_monitor, tracer, serverwatch]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-20/96-22: the oracle harness conventions (recordStep, goldenCase, the floors) and the launch_flow goldens that show the launch's own reactions to the monitor's callbacks"
provides:
  - "sessionRig.ts: scriptedListing (the ps / pgrep seam, one queued entry per poll, an unscripted poll rejects by name), recordMonitorCallbacks (one ordered, time-stamped timeline of callbacks, status frames, window raises and the two serverWatch members), createSessionRig (the real createBottleProcessMonitors on the profile's fake clock), sessionBottle (fake-HOME bottle and install paths)"
  - "steamBridgeSessionMonitor.oracle.test.ts: the session_monitor recorder, SESSION_MONITOR_FLOOR 31"
  - "session_monitor goldens: the bridge-kind process monitor and its headless wineserver watch (31 cases plus MANIFEST.json)"
  - "gate_tags.rs FAMILIES at 20, the KEPT row, GOLDEN_FILE_FLOOR 748"
affects: [96-25 (adds the deadline effects and Stop cases to this family and raises its floor), 96.2 (the Rust monitor replays these goldens), 96-26 (rig exports)]

actuals:
  tokens: 70000
  tasks: 2
  commits: 2
plan_head_before: ba0130c50038dde1fa0d685d679e6f804f3e3834
plan_head_after: 4fda5cee33def8b59f2c320725002351a2a91a1f
commits: 2

tech-stack:
  added: []
  patterns:
    - "A case is `start`, `tick` (one poll per scripted listing, the clock moving a cadence each), `launcherExited`, `stop`, `stopAll` and `phase` steps; each closes with recordStep and carries the phase and kind of every monitor the case started, the ordered timeline, the ps/pgrep spawns and the logger lines"
    - "A listing line spells `<HOME>` for the profile root, replaced when the line is answered, so the case table is profile-independent and the goldens carry the placeholder"
    - "A step that leaves a scripted listing unpolled throws, so a mis-scripted case cannot record a silent no-op"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/sessionRig.ts
    - src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/session_monitor/ (31 session_monitor--*.json cases and MANIFEST.json)
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "Frames, raises and the watch's calls go into one timeline (not the harness's `emits`), so the real order within a tick (onFirstMatch, then the `playing` frame, then the raise) is pinned; the harness `emits` of these steps are empty"
  - "The headless watch is recorded at the monitor's `SessionServerWatch` seam with a scripted findServerPid and onServerGone, not through createBridgeServerWatch (its reap calls are launch_flow's `monitorServerGone` / dead-wineserver cases)"
  - "Beyond the 15 planned cases the family records the monitor's other observable arms: pgrep fallback, ps-unavailable after 20 failures, the launcher finding the game, a failed listing at launcher exit, Windows path form, Steam client binaries, an install path outside the bottle, a non-macOS start, the Runs-for-me record of a 60 s+ session, the LD-4 ten-minute backoff, and the watch's retry cadence, give-up, rejecting lookup and throwing callback"

patterns-established:
  - "Pin process.platform to darwin in the recorder: recordPlaySession reads it by default, so a Linux or Windows CI host would otherwise skip the Runs-for-me write"

requirements-completed: [STM-04]

duration: about 30min
completed: 2026-12-10
---

# Phase 96 Plan 23: The bridged session monitor recorded from the real TS Summary

**The real `createBottleProcessMonitors` (kind `bridge`) driven over the fake clock and a scripted `ps` listing: 31 `session_monitor` goldens covering the starting and running phases, the first match with no deadline of its own, the matched set emptying (`onStopped` once, with its reason), the launcher exiting before any match, supersede, Stop and stopAll (silent), the sibling-bottle adjacency edge, and the headless dead-wineserver watch.**

## Performance

- **Duration:** about 30 min
- **Completed:** 2026-12-10
- **Tasks:** 2 (a tracer and an auto task)
- **Files:** 36 changed (5 hand-written or edited, 31 golden files)

## Accomplishments

- **Tracer (`session_monitor--bridge-start-match-exit`):** `launching` frame at start, an unrelated listing keeps the monitor `starting`, the game's exe in its own bottle's host path form flips it to `running` (`onFirstMatch`, the `playing` frame and the window raise with the pid and exe name, in that order, all at the same virtual time), and the matched set emptying sends the `done` frame and `onStopped('game-gone')` once; a later tick polls nothing.
- **Poll loop:** an empty listing and a listing with no match stay `starting` (LD-4: after ten minutes with no match the cadence backs off to ten seconds and a game that starts afterwards is still matched); a failed `ps` is a warning with a retry count that a good poll resets; `pgrep` stands in when `ps` cannot spawn; the 20th consecutive failure gives up with the `done` frame, `onUnavailable`, then `onStopped('ps-unavailable')`.
- **Launcher exit:** before any match it stops with `launcher-exited-before-match` (a failed listing counts as no match); if its own check finds the game it is the first match; after a match it polls nothing and the monitor keeps running.
- **Matching:** the game's install path inside its own per-game bottle, in the host form (plain Wine) or the `C:\` form (CrossOver's wrapper), case-insensitively. A prefix-sharing sibling bottle id, a prefix-sharing install folder, the bottle's own system processes and Steam's client binaries never match (T-96-56). Two processes with one exiting stay `running`; all exiting stops once.
- **Supersede, Stop, stopAll, phase probe:** a second `start` for the app cancels the first silently (no `onStopped`, no `done`) and only the second loop speaks afterwards; Stop sends `done` and no `onStopped`; stopAll is fully silent; the phase probe reads `null`, `starting`, `running`, `null`. A non-macOS host and an install path outside `<bottle>/drive_c` start nothing.
- **Runs for me:** a session of 60 s or more writes the `runs-for-me.json` store and pushes `runsForMeChanged` before `done` and `onStopped` (the golden's `files.created` holds the store file).
- **Headless watch:** the server's pid is learned on the first-match tick and asked for once; `onServerGone` fires once after the fourth consecutive tick with the pid absent and a game process matched; blips of three never add up; a lookup that names nothing is retried every third tick (ticks 1, 4, 7) and given up after 12 answers with one log line; a rejecting lookup is a warning and a retry; a throwing `onServerGone` is logged and the loop still sees the game exit.

## Task Commits

1. **Task 1: Tracer** - `322ebdf678` (test) - sessionRig.ts, the recorder, one golden, FAMILIES 20, KEPT row, floor 718
2. **Task 2: The monitor's arms and the headless watch** - `4fda5cee33` (test) - 30 more cases, SESSION_MONITOR_FLOOR 31, floor 748

## Deviations from Plan

### Auto-fixed Issues

None. Two additions beyond the plan's file list, both required by the orchestrator's carry-forward note for a new golden family: `steamBridgeInstallPortComplete.test.ts` (the KEPT row) and `steamBridgeFixtureRedaction.test.ts` (`GOLDEN_FILE_FLOOR` raised 716 to 718 in Task 1 and to the measured 748 in Task 2).

### Scope additions

The plan listed 15 cases and an acceptance of at least 16; the family holds 31. The extra 16 are arms of the same real monitor that a Rust port must match (listed under Accomplishments); each is a recorded case, none needed a change to production code.

## Known Stubs

None.

## Threat Flags

None. T-96-55 (no real `ps`, no real window): the listing is a scripted queue, the window raiser is a recorder, the runner rejects any call, and the goldens carry `<HOME>` and no machine path (checked: no `/Users/`, `/private/var` or `/var/folders` in the family). T-96-56 (sibling bottle): `sibling-bottle-process-never-matches`.

## Carry-forward (for the plan that receives it)

- **96-25:** the deadline's effects and Stop join this family; raise `SESSION_MONITOR_FLOOR` (31) and `GOLDEN_FILE_FLOOR` (748) by what it adds. `createSessionRig` and `recordMonitorCallbacks` are reusable as they are.
- **96.2:** the `C:\` match form carries no bottle (only the host form tells bottles apart), so it relies on the per-game bottle holding one game; the family records the TS as it is. The monitor's elapsed time and the Runs-for-me threshold read `Date.now()`, not the monitor's clock: the replay must feed both from one time source.

## Self-Check: PASSED

- FOUND: src/backend/testUtils/steamBridgeOracle/sessionRig.ts
- FOUND: src/backend/__tests__/oracle/steamBridgeSessionMonitor.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/session_monitor/MANIFEST.json (31 cases, floor 31)
- FOUND: commit 322ebdf678, commit 4fda5cee33
- Verified: jest (session monitor oracle 33, fakeHomeIsolation, redaction, port-complete: 135 passed), `cargo test -p gamelib-steambridge` (every suite passed, `gate_tags` included), `cargo fmt --check`, `tsc` (codecheck) and `prettier --check` clean on the changed TS files; the write run and the compare runs produce identical bytes.
