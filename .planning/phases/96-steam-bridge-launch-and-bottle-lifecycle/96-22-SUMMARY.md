---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 22
subsystem: steam-bridge
tags: [steam-bridge, launch, oracle, golden, recorder, launch_flow, tracer, monitor, deadline]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-20: launchRig.ts (buildLaunchHandle and its seeds) and the 30-case launch_flow recorder this plan extends"
provides:
  - "launchRig.ts: a monitor session per start with drivers (firstMatch, stopped, unavailable, serverGone), a wine child that settles or rejects on cue, the monitor phase, recorded handle calls and recorded exit settles, seedKnownFix (tier 1), OVERLAY_INPUT_FILES, overlay built-module paths pinned under the fake HOME"
  - "steamBridgeLaunchFlow.oracle.test.ts: `then` steps (each its own recorded step with its own atMs) and 26 more cases, LAUNCH_FLOW_FLOOR 56"
  - "launch_flow goldens: the whole bridged launch (56 cases), including the 87 56b-1 built-in-engine case tagged builtin-engine-selection"
  - "GOLDEN_FILE_FLOOR 716"
affects: [96-23 (the monitor, deadline and stop family: the rig's drivers and recorders are reusable), 96.2 (golden_launch_flow.rs replay), 96-26 (rig exports)]

actuals:
  tokens: 124000
  tasks: 2
  commits: 2
plan_head_before: c7e39ab772c344f96d7eeaeecce0a60818c2bd26
plan_head_after: d9e528f0614cb59e0cad45e2762082a3e330c30c
commits: 2

tech-stack:
  added: []
  patterns:
    - "A case is a launch plus ordered `then` steps (monitorFirstMatch, monitorGameGone, monitorLauncherExitedBeforeMatch, monitorServerGone, wineSettles, wineRejects, deadlineFires, playAgain); each closes with recordStep so it has its own rust list, emits, spawns and atMs, and carries the launch's own books (launch record held, engine selection, monitor handle calls, exit settles)"
    - "The exit-settle table is replaced by a recorder that applies the real accept rule (only the app's own per-game bottle): the real one arms a six-second timer that would outlive the case"
    - "A `then` step may re-script a Rust channel from there on, so a late reply (the dead-wineserver watch's observe answer) never leaks into the launch itself"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/ (26 launch_flow--*.json cases)
  modified:
    - src/backend/testUtils/steamBridgeOracle/launchRig.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/launch_flow--overlay-unavailable-launches-without-it.json

key-decisions:
  - "The monitor stays scripted, so what the monitor itself sends (`launching`, `playing`, `done`) is not in this family; the launch's reactions to the monitor's callbacks and to the wine child's exit are"
  - "A superseded deadline sends no cancel over the wire: the second arm replaces the first in Rust and the first handle is stood down locally. The case records two `engine_deadline_arm` calls and one `engine_deadline_cancel` (first-match), not a `superseded` cancel"
  - "The deadline cases record where a fired deadline lands (the launch returns false after the step that saw it fired; a later first match cancels nothing); the callback's own effects appear because they run, and 96-23's family owns them"

patterns-established:
  - "Overlay and engine-input module paths come from the fake HOME, never from the machine's build output"

requirements-completed: [STM-04]

duration: 37min
completed: 2026-12-10
---

# Phase 96 Plan 22: The wine-launch half of launch_flow recorded from the real TS Summary

**`fireBridgeWineLaunch` recorded through the monitor's captured callbacks and the wine child's exit: 26 more `launch_flow` goldens (56 in all) covering a whole session, the built-in-engine launch that registers then clears its selection, the launcher exiting before any match, a rejected wine launch, the deadline mid-launch, a second Play, the redist step, the known-fix env, launch args and exe override, the overlay arm's data, the without-Steam exits and the dead-wineserver watch.**

## Performance

- **Duration:** about 37 min
- **Completed:** 2026-12-10
- **Tasks:** 2 (a tracer and an auto task)
- **Files:** 33 changed (6 hand-written or edited, 27 golden files)

## Accomplishments

- **Tracer (`launch_flow--game-starts-then-exits-on-its-own`, tag `launch-verified-relaunch`):** steps `launch`, `monitorFirstMatch` (the deadline is cancelled with reason `first-match`, one `engine_deadline_cancel`), `monitorGameGone` (one `steambridge_helper_stop`, `engine_selection_clear`, `engine_ledger_mark_stopped`, the bridge-running clear, the exit settle scheduled at 6000 ms, the launch record and the engine selection both gone).
- **87 owed check 56b-1 (`launch_flow--builtin-engine-launch-registers-then-clears-the-selection`, tag `builtin-engine-selection`):** a pinned Wine-Staging selection (binaries seeded under the fake HOME, because the launch refuses a selection whose binaries are absent) is registered, the wine command runs under that engine, the first-run notice goes out, and the game's exit clears the selection. The overlay arm case carries the same tag.
- **Launcher and wine child:** exit code 1 before any match shows the "didn't start" dialog (cancel reason `launcher-exited`); code 0 skips it with the `clean-exit` line; a signal (no code) counts as abnormal; an exit after the game matched cancels nothing; a rejected wine launch cancels with `launch-error`, clears the selection, marks the bridge failed and sends `steamBridgeSetupRequired` (`bridge-launch-failed`).
- **Deadline:** one fires while the redist step runs (the launch returns `false` with no wine launch); one fires after the wine launch (a later first match cancels nothing); a second Play over the first records the replaced arm.
- **Redist, known fixes, env:** settled / unsettled / rejected / skipped offline / `offline` status each launch anyway with their own line; tier-1 known-fix `envVariables` and `launchArgs` reach the wine command, an `exeOverride` replaces the exe, a missing one is ignored; a per-game env entry replaces a same-named global one (case-insensitive).
- **Without Steam:** an exit inside 15 s pushes `direct-launch-needs-steam`, a long session pushes nothing, a launcher exit before any match pushes the direct notice and skips the exited-before-start dialog (`direct-launch-notice`), and a rejected wine launch pushes `direct-launch-failed` without marking the bridge.
- **Dead wineserver:** the server watch learns the wineserver pid (an `observe` reap) and ends the session with a scope-`all` reap; the same callback after the launch record was replaced does nothing beyond the observe.
- **Overlay arm (`overlay-arm-hands-over-its-data`):** on the built-in engine with Mac Steam's overlay dylibs and the built shim seeded, the wine command carries `DYLD_INSERT_LIBRARIES` and the `SteamOverlayGameId`, `SteamGameId` and `SteamAppId` env as data only (97 prepares it); the wine log file the launch opens appears in `files.created`.
- **Gates:** `LAUNCH_FLOW_FLOOR` is 56, `MANIFEST.json` is 56/56, `GOLDEN_FILE_FLOOR` is 716 (measured). `gate_tags` counts `builtin-engine-selection` 10, `launch-verified-relaunch` 3, `deadline-fired` 2. The write run and two compare runs produce identical bytes (set digest unchanged across three runs).

## Task Commits

1. **Task 1: Tracer** - `179fa015b7` (test) - rig drivers and recorders, `then` steps, the session tracer, floors 31 and 691
2. **Task 2: The wine-launch arms and the final floor** - `d9e528f061` (test) - 25 more cases, floors 56 and 716

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The 96-20 `overlay-unavailable-launches-without-it` golden depended on the developer machine's build output**
- **Found during:** Task 1 (pinning the overlay module paths so the overlay-arm case does not depend on the machine)
- **Issue:** `createTestAppPaths` resolves `builtOverlayInputPath` to the repo's real `build/bin` output, so whether the overlay input-fix line read `reason=not-injected` or `reason=missing` depended on whether that dylib had been built on the machine that recorded it. On a clean checkout the 96-20 golden would not have reproduced.
- **Fix:** the rig now points the shim, input and input-probe module paths under the fake HOME; the case's seed decides whether they exist. The golden was re-recorded: the input-fix line is `reason=missing` and moves ahead of the Steam-dylibs notice (it is logged when the input argument is built, before the inputs check).
- **Files modified:** src/backend/testUtils/steamBridgeOracle/launchRig.ts, launch_flow--overlay-unavailable-launches-without-it.json
- **Commit:** 179fa015b7

**2. [Rule 3 - Blocking] The built-in engine selection is refused unless its binaries exist on disk**
- **Found during:** Task 2 (the first write run of the 56b-1 case answered `false` with `engine-selection-rejected`)
- **Issue:** `setSteamEngineSelection` `existsSync`-checks `wineBin` and `wineserverBin`, so a scripted decision pointing at `/fixed/...` is rejected.
- **Fix:** the case seeds two text files under the fake HOME and builds the decision from `ctx.home`.
- **Commit:** d9e528f061

**3. [Rule 3 - Blocking] The without-Steam notice read `steampoll_next_notice_seq`, which was unscripted**
- **Fix:** the default script answers it from a rising counter.
- **Commit:** d9e528f061

### Plan variances (not defects)

- **`playing` and `done` status frames:** the plan's tracer behavior lists the monitor's `playing` and `done` frames. The monitor is scripted in the rig (as 96-20 designed it), and those frames are sent inside the real monitor before it calls the launch's callbacks, so a golden cannot hold them without the rig inventing the monitor's contract. Not recorded here; recorded only if 96-23 puts the monitor itself under an oracle.
- **Cancel reason `superseded`:** the plan expects the TS to send it. It never does (only the Rust arm supersedes; the TS stands the old handle down locally with no remote cancel). The case records what the TS does.
- **Case names:** `known-fix-cfg-lines-written` and `interface-versions-in-cfg` already exist from 96-20 under other names (`known-fix-shim-feature-lines-ride-in-the-cfg`, `placed-with-verdict-persists-it-and-writes-its-interface-versions`), so this plan records the known-fix arms that were not yet recorded (env, launch args, exe override) instead of duplicating them. 26 cases are added against the plan's "about 14", because each redist status, each exit code rule and each without-Steam exit is its own arm.
- **Two commits for two tasks:** the tracer commit holds the 31-case state (the full case list was split back out to keep each commit green), so floors passed through 31 and 691 before 56 and 716.

Otherwise the plan was executed as written.

## Known Stubs

None. The rig's scripted pieces (monitor, command runner, settle recorder, Rust replies) are the recorder's design.

## Threat Flags

None. T-96-53 holds: the command runner, the monitors, the dialogs and every rustInvoke are scripted, the harness rejects an unscripted channel by name and the test refuses a golden containing `unscripted`; the wine child settles only when a case says so, and the overlay's attach watch is aborted at the end of every case. T-96-54 holds: the secret is `<secret>`, paths are `<HOME>`, the test asserts no `/Users/` path and no bare 64-hex string, and `steamBridgeFixtureRedaction` scans the family.

## Carry-forward (for the plan that receives it)

- **96-23:** the rig's `drive` (firstMatch, stopped, unavailable, serverGone, wineSettles, wineRejects), `takeMonitorEvents` and `takeSettles` are reusable for the session family. The fired deadline's effects (`onBridgeLaunchDeadline`: monitor stop, wineserver kill, helper stop, selection clear, `done` frame, the didn't-start dialog) are already visible in `launch_flow--deadline-fires-*`.
- **96.2:** the settle table is a recorder in the goldens (`settles` in a step's result): the replay must treat a scheduled settle as an expected effect, not run it. A superseded deadline is Rust's own (`engine_deadline_arm` twice, no cancel).

## Self-Check: PASSED

- FOUND: src/backend/testUtils/steamBridgeOracle/launchRig.ts
- FOUND: src/backend/__tests__/oracle/steamBridgeLaunchFlow.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/launch_flow/MANIFEST.json (56 cases, floor 56)
- FOUND: commit 179fa015b7, commit d9e528f061
- Verified: jest (launch flow oracle 58, redaction, port-complete, shim schedule: 128 passed), `cargo test -p gamelib-steambridge --test gate_tags` and `--test golden_loader` (passed), `tsc --noEmit`, eslint and `prettier --check` clean on the changed TS files; the write run and two compare runs produce identical bytes.
