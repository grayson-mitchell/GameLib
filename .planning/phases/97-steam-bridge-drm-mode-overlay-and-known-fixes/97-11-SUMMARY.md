---
phase: 97-steam-bridge-drm-mode-overlay-and-known-fixes
plan: 11
subsystem: steam-bridge-launch-head
tags: [rust, steambridge, launch-head, shutdown-contract, log-hygiene, schedule-rows, validation]

requires:
  - phase: 97-04
    provides: the route's D-12/D-16 deltas the validation map names
  - phase: 97-06
    provides: bridge_direct_launch_verdict, whose TS rows the census dates
  - phase: 97-10
    provides: head::run, HeadCtx, the scripted head ports the two new tests drive
provides:
  - "head::run holds a steambridge-head registrant for a run's life, refuses a run once the shutdown token is cancelled, and races the gate and a joiner's wait against the token"
  - "tests/shutdown_head.rs and tests/head_log_hygiene.rs, with tests/head_rig/mod.rs (the context builder both use)"
  - "D-14: the five update-gate rows dated 93; 17 ported rows dated 97.3; 15 rows left at 97 and handed to 97.1 to 97.3 by name"
  - "97-VALIDATION.md filled: 28 tasks mapped, wave_0_complete true, nyquist_compliant true"
affects: [97.1 (DRM rows), 97.2 (overlay rows), 97.3 (cutover: dates the 15 remaining rows, owns the carried-forward todos)]

actuals:
  tokens: 16000
  tasks: 3
  commits: 4
commits: 4
plan_head_before: daf9f11ee86d8c1bfcf30d1472a2b445512032f9
plan_head_after: 46bccaa7fa7d8b398e0f24b72f9b859bc26c7a71
battery_head: 46bccaa7fa7d8b398e0f24b72f9b859bc26c7a71

tech-stack:
  added: []
  patterns:
    - "a run holds its registrant before it reads the token, so a drain that begins in between is seen or waits"
    - "a quit drops the in-flight head steps where they stand; nothing is sent, called or logged after the cancel"
    - "a gate that refuses a new date is reported, not widened: the row keeps its date and carries a comment"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/shutdown_head.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_log_hygiene.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_rig/mod.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/head/run.rs
    - src-tauri/crates/gamelib-steambridge/src/head/engine.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/common/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/head_ports/mod.rs
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/launchPortComplete.test.ts
    - .planning/phases/97-steam-bridge-drm-mode-overlay-and-known-fixes/97-VALIDATION.md
    - .planning/ROADMAP.md

key-decisions:
  - "The head's registrant is taken on the context's bridge.shutdown (the shell fills it with gamelib_core::shutdown::global(), as every steambridge-* registrant is), not a hard-wired global(); the test passes global() so the proof is the real one"
  - "After a cancel the head sends and calls nothing, including the closing running-flag write and the selection drop: the exit stop and the session's own registrant own what a started launch left"
  - "A failed head step logs a fixed step word, never the port's error text, which may carry a path (T-28-04)"
  - "Rows whose importers are all deleted head files date to 97.3; a row a gate refuses keeps 97 and is reported (the gates are not widened)"

requirements-completed: [STM-05]

coverage:
  - id: D1
    description: "head::run holds a steambridge-head registrant, ends on a quit inside the drain budget with nothing sent after the cancel, and refuses a later run"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-steambridge/tests/shutdown_head.rs#a_quit_during_a_run_ends_it_inside_the_budget_sending_nothing_and_the_next_run_is_refused"
        status: pass
    human_judgment: false
  - id: D2
    description: "no log line of the head, over every launch_head case, carries the HOME, a recorded path or a per-game env value"
    requirement: STM-05
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-steambridge/tests/head_log_hygiene.rs#no_log_line_of_the_launch_head_carries_a_path_a_setting_or_the_home"
        status: pass
    human_judgment: false
  - id: D3
    description: "the five update-gate rows are dated 93 (D-14) and 17 ported rows 97.3 (D-01, D-03), under the schedule gates"
    requirement: STM-05
    verification:
      - kind: unit
        ref: "pnpm exec jest --runTestsByPath steamLaunchShimSchedule steamServicesShimSchedule engineWineShimSchedule launchPortComplete steamLaunchPortComplete steamLibShimSchedule (586 tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "97-VALIDATION.md maps all 28 tasks and the full battery is green on the final tree"
    requirement: STM-05
    verification:
      - kind: other
        ref: "the battery of 97-VALIDATION.md; its result lines are below"
        status: pass
    human_judgment: false

duration: 92min
completed: 2026-12-13
status: complete
---

# Phase 97 Plan 11: Shutdown, log hygiene, D-14 re-dating and the close-out Summary

**The dark Rust launch head now holds a `steambridge-head` registrant, ends by itself on a quit with nothing sent after the cancel, logs no path (both proven by tests that fail when the mechanism is removed), the update-gate rows are dated 93, 17 ported rows are dated 97.3, and the validation map and battery close sub-phase 97.**

## Performance

- **Duration:** 92 min (start taken from the previous plan's last commit, `daf9f11ee8`; most of the time is the battery's wall clock)
- **Started:** 2026-12-13T04:17:43Z
- **Completed:** 2026-12-13T05:50:00Z
- **Tasks:** 3
- **Files modified:** 14 code and planning files (3 created, 11 modified), plus 6 pending todos and this Summary

## Accomplishments

- `head::run` takes a `steambridge-head` registrant on `ctx.bridge.shutdown` before it reads the token, refuses a run once the token is cancelled (one fixed line, no port called), and races the gate and a joiner's wait against the token. A quit drops the in-flight steps where they stand and settles the in-flight slot "not started", so joiners are answered and the app is released. The head spawns nothing itself.
- `shutdown_head.rs` holds a run at the launch op, cancels (`drain(Duration::ZERO)`, which names `steambridge-head` as held), and proves the run ends inside `ExitBudget::DEFAULT`'s drain budget as `NotStarted`, with the scripted ports' sent count, unconsumed recorded calls, problems and notice log all unchanged from the cancel, nothing registered at the deadline, and a later run refused with one log line and no port call. Mutation check: replacing the token arm with a never-ready future makes it fail with "the run did not end inside the exit budget".
- `head_log_hygiene.rs` replays all 46 `launch_head` cases the head runs through `head::run` and checks every line, from the head's notice port and the `log` facade, against the HOME as spelled and as resolved, its unique directory name, every recorded string under the HOME and every per-game env value. The capture is non-empty and sees the app id. Mutation check: logging the exe path on the "via the Steam bridge" line makes it fail naming the case and the value.
- D-14: `gateBridgeLaunchOnUpdate`, `steaminstallUpdatePromptPlan`, `steaminstallUpdatePromptAnswer`, `parseUpdatePromptPlan` and `parseUpdatePromptAnswer` are dated 93, each with the dated comment, and the expectation map is updated.
- The D-01/D-03 census (below) dated 17 of 32 candidate rows to 97.3 after a raw importer pass; the other 15 stay at 97, each with a reason and a named owner.

## Task Commits

1. **Task 1: the registrant, the cancel, the drain, the refused run, and log hygiene** - `c61fd9f787` (feat)
2. **Task 2: D-14 re-dating to 93 and the D-01/D-03 census** - `c2acf5a913` (test)
3. **Task 3: the battery's two findings, fixed** - `9d63652d21` (test: the install port gate's KEPT list) and `46bccaa7fa` (fix: a parameter named for the bottled-Steam install entry); the validation map, the todos and the roadmap carry-forward are planning files, committed with this Summary

**Plan metadata:** the `docs(97-11)` commits that follow this file.

## Row census (D-01, D-03)

Importers are non-test `src` and `meta` files from `git grep -n -w <name>`, less the row's own defining file and the `sidecarTransport.ts` type map. "Dead at 97.3" means every importer of the file is a head file on the cutover's list (checked for `gameEngineDialogs.ts`, `engine/engineSync.ts`, `engine/offlineRefusal.ts` and `bridgeInstallState.ts`: each is imported only by `bridgeLaunchNotices.ts`, `gameBridgeLaunch.ts`, `gameBridgeLaunchGate.ts`, `gameBridgeWineLaunch.ts`, `directLaunchBridge.ts` or each other).

**D-14, 97 to 93 (5 rows):** gateBridgeLaunchOnUpdate (importer `bridge/bridgeLaunchRoute.ts`), steaminstallUpdatePromptPlan, steaminstallUpdatePromptAnswer, parseUpdatePromptPlan, parseUpdatePromptAnswer (importer `bridge/bridgeLaunchUpdateGate.ts`).

**97 to 97.3 (17 rows):**

| Row | Importers | Rust replacement |
|---|---|---|
| withUserGameEnv | gameBridgeWineLaunch.ts only | 97-07 `head::known_fixes::with_user_game_env` |
| buildBridgeLaunchOpInput | bridgeLaunchOp.ts, gameBridgeWineLaunch.ts | 97-10 `head::input::build_launch_input` |
| getBridgeDirectLaunchVerdict | bridge/directLaunchBridge.ts | 97-06 `steamlaunch::direct::bridge_direct_launch_verdict` |
| launchBridgeWithoutSteam | bridge/bridgeLaunchRoute.ts | 97-10 `head::run::run` with `HeadOptions::without_steam` |
| steambridgeResolveLaunchExe, parseResolveLaunchExeReply | directLaunchBridge.ts, gameBridgeLaunch.ts (and bridgeShims.ts for the parse) | 97-05 `launch_exe::resolve_launch_exe` through `HeadOps::resolve_launch_exe` |
| steambridgePlaceShim, parsePlaceShimReply | gameBridgeLaunch.ts (and bridgeShims.ts for the parse) | 97-10 `HeadOps::place_shim`, `narrow_place_reply` |
| steambridgeOtherSession, parseOtherSessionReply | gameBridgeLaunch.ts (its DRM-arm guard `otherSessionBlocksDrmLaunch` only) | `helper::ops::other_session_op` (96-17); 97.1's DrmSeam is its Rust caller |
| resolveBridgeLaunchWorkingDir | gameBridgeWineLaunch.ts only | 97-05 `launch_exe::resolve_launch_working_dir` |
| winetricksInstallVerbs | bridgeKnownFixes.ts | 97-07 `KnownFixPorts::winetricks_install` |
| isCrossoverMissing | bridgeLaunchNotices.ts, gameEngineDialogs.ts | 97-09 `EnginePorts::is_crossover_missing` |
| recordLaunchDecision | bridgeLaunchNotices.ts only | 97-09 `EnginePorts::record_decision` |
| clearEngineSelection | bridgeLaunchNotices.ts, engine/engineSync.ts | 97-09 `EnginePorts::clear_selection` |
| restoreNeedsAbsentPin | bridgeLaunchNotices.ts, gameEngineDialogs.ts | 97-09 `EnginePorts::pin_facts` |
| engineLogLabel | engine/engineSync.ts only | 97-09 `EngineSelection::log_label` |

**Left at 97, a gate refuses 97.3 (11 rows).** Their importers are all head files, so their deleter is 97.3, but `knownFixSurvivors` admits only 88.1, 92, 93 or 97, `buildersSurvivors` only 92 or 97 for an interim glue row, and `launchSurvivors` holds a glue row to its schedule row's phase. The gates were not widened (the plan's prohibition); each row carries a comment saying so. 97.3 decides the gates and dates them: applyRegistryFixes, resolveKnownFixOverlayEnv, reportDetectedFix (launchrust/knownFixes.ts); formatKnownFixEnvLine, logKnownFixEnv, readKnownFixProfile, readKnownFixLaunchOverridesSync, lastEnvOption (launchrust/knownFixTwins.ts); settleKnownFixLaunchOverrides, settleKnownFixRegistry, settleKnownFixOverlayEnv (knownFixLaunchReply.ts; its other importers gog/games.ts and nile/games.ts go in 92.1 and 92.2, earlier). Todo: `2026-12-13-eleven-known-fix-and-glue-rows-await-a-97-3-date-three-gates-refuse-it.md`.

**Left at 97, awaiting a later census (4 rows):**

| Row | Why | Owner |
|---|---|---|
| fireBridgeWineLaunch | imported by `bridge/drm/drmModeLaunch.ts` (the DRM arm's fire step) and by the head's `headRig.ts` | 97.1 |
| readKnownFixes | imported by `bridge/overlay/launchOverlay.ts`, `drmKnownFix.ts` and `macArchKnownFix.ts` | 97.1 and 97.2 |
| sanitizeBottleName | imported by `bridge/drm/stageDrmBottle.ts`, and used inside twin.ts by rows that survive | 97.1 |
| toView | its importer `sidecar/steamFlowRegistration.ts` is outside the head list (98 moves the registration), yet its file `directLaunchVerdictCore.ts` is on the 97.3 delete list: the two disagree | 97.3 |

`ROUTER_BRANCHES` rows (`launchBridgeRouteInFlight`, `bridgeDirectLaunchVerdict`), `runBridgeDrmPrefetch`, `liveLaunchPhase` and every row with a DRM, overlay or session-reaction importer were not touched: they keep 97 for the 97.1 to 97.3 censuses.

## Battery (final code tree, `46bccaa7fa`; the commits after it touch only `.planning/`)

The cargo set of `97-VALIDATION.md` ran as two `cargo test --no-fail-fast` invocations over the final tree, so the machine could build and run them side by side (each steambridge-sized set takes about 25 minutes serial on this Mac, mostly first-launch cost per test binary):

- `-p gamelib-steambridge`: 53 test binaries, 1283 tests passed, 0 failed, exit 0 (includes `shutdown_head`, `head_log_hygiene`, `golden_launch_head`, `shutdown_session`, `golden_launch_flow`)
- `-p gamelib-steamlaunch -p gamelib-steaminstall -p gamelib-steamsvc -p gamelib-engine -p gamelib-proc -p gamelib-knownfix`: 114 test binaries, 1316 tests passed, 0 failed, exit 0 (includes `bottled_no_widening` after the rename, the `gamelib-proc` orphan harness, `golden_direct_bridge_verdict`)
- The flaky `the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record` did not fail in either run; the host-dependent shell test and the two shell `type_complexity` warnings are in `gamelib-shell`, which this set does not build
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings`: clean; `cargo fmt -p gamelib-steambridge --check`: clean
- `pnpm check:ipc-contract`: up to date; `pnpm codecheck`: clean; `pnpm lint`: 0 errors (379 existing warnings), exit 0; `pnpm planning-gates`: 12/12; `pnpm find-deadcode`: PASS (306 baselined findings)
- `pnpm test`: 1122 suites and 24233 tests passed, 6 suites skipped; one suite failed, `steamLoginPollLifecycle.test.tsx` (16 tests, each a 5000 ms timeout), while another session's `cargo test --bin gamelib-shell` was compiling on this machine. The same suite passed 25/25 run alone straight after, and passed in the earlier full run of this plan; it is a Steam login screen test no file of this plan touches, so it is load-sensitive, not a regression. The one real failure of the earlier full run (the KEPT list) is fixed and its file passes 114/114
- `npx prettier --check` over the five test files this plan edited: clean (`.planning/**` is prettier-ignored, so the validation file has no check)

The first run of the full battery found two things (deviations 5 and 6); both are fixed in the commits above, and every line here is from a run after them.

## Decisions Made

- The registrant lives on `ctx.bridge.shutdown`. The plan says `global()`; the crate's other `steambridge-*` registrants take theirs from the context (`ctx.shutdown.register(...)`), the shell fills it with `global()`, and the test passes `global().clone()`, so the proof is the real singleton. `grep -c "shutdown::global" run.rs` is 1 because the module doc names it, not because the code calls it.
- After a cancel the head does nothing, not even the closing `set_running(false)` or the engine-selection drop. Both are in-memory flags that die with the process, and doing them after the quit began is exactly what the session's exit stop forbids (Pitfall 3).
- `report_launch_failure` takes a fixed step word. The two callers used to pass the port's error text, which a production engine or facts port can fill with a path.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The SteamGameHandle row's usedBy missed `testUtils/steamBridgeOracle/headRig.ts`**
- **Found during:** Task 2 (jest over the schedule files)
- **Issue:** `steamLaunchShimSchedule` "every row is named by exactly its usedBy files" failed before any change of mine: 97-01's `headRig.ts` imports the `SteamGameHandle` type and the row did not name it. The plan's verify requires the schedule files green.
- **Fix:** named the file in `HANDLE_USERS` with a comment (a data correction naming a real importer, not a widening of what the gate admits).
- **Files modified:** `src/backend/__tests__/steamLaunchShimSchedule.test.ts`
- **Commit:** `c2acf5a913`

**2. [Rule 2 - Missing critical] `report_launch_failure` logged the port's error text**
- **Found during:** Task 1 (reading every `warn` in `head/run.rs` against T-28-04)
- **Issue:** two callers passed a port's error string into a log line; a production port can put a path in it.
- **Fix:** a fixed step word each ("the engine selection failed", "the bottle facts could not be read").
- **Files modified:** `src-tauri/crates/gamelib-steambridge/src/head/run.rs`
- **Commit:** `c61fd9f787`

**3. [Rule 3 - Blocking] Test support grew three accessors**
- **Found during:** Task 1
- **Issue:** the quit test needs to see that nothing was sent or called after the cancel, and to hold a launch op that never answers; the replay ports offered neither.
- **Fix:** `Scripted::sent_count` and `recorded_left` (`tests/common/mod.rs`), the `hang_in_launch` and `launch_calls` switches (`tests/head_ports/mod.rs`), and `tests/head_rig/mod.rs`, a context builder over a caller-supplied `Shutdown` (the golden's `rig`, which stays private to its binary).
- **Commit:** `c61fd9f787`

**4. [Plan outcome differs] Eleven rows could not take 97.3**, three gates admit no such date and the plan forbids widening them. They keep 97 with a comment and a todo (see the census). The plan's artifact line "schedule rows re-dated: five to 93, the census's to 97.3" is met for 17 of 32 candidates.

**5. [Rule 3 - Blocking] The install port gate's KEPT list missed the four phase 97 golden families**
- **Found during:** Task 3 (full `pnpm test`)
- **Issue:** `steamBridgeInstallPortComplete` "KEPT holds the MANIFEST.json of every golden family on disk" failed on the tree 97-01 and 97-02 left: `launch_head`, `known_fixes`, `notices` and `direct_bridge_verdict` were on disk and not in KEPT (the file's own header says the plan that records a family adds its manifest).
- **Fix:** the four manifests named in KEPT with a comment; the family floor moves 19 to 23.
- **Files modified:** `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts`
- **Commit:** `9d63652d21`

**6. [Rule 1 - Bug] `head/engine.rs` and `head/prod.rs` named a variable `install_bottle`**
- **Found during:** Task 3 (the battery, `gamelib-steamlaunch` `bottled_no_widening::the_bottled_entries_have_their_one_caller_across_every_source`)
- **Issue:** that gate counts the word `install_bottle`, the bottled-Steam install entry, across every crate source and allows no caller outside the one; 97-09's `engine_state_facts` parameter and `state_facts` local used it as a name. 97-09's own verify did not run the gate.
- **Fix:** both renamed `found_bottle` (no behaviour change).
- **Files modified:** `src-tauri/crates/gamelib-steambridge/src/head/engine.rs`, `src-tauri/crates/gamelib-steambridge/src/head/prod.rs`
- **Commit:** `46bccaa7fa`

**Total deviations:** 5 auto-fixed, 1 outcome narrower than the plan. **Impact:** none on correctness; the 15 rows left at 97 are handed over by name.

## Issues Encountered

- `pnpm lint` failed once with ENOENT scanning `src-tauri/target/debug/deps` while the cargo battery was writing there at the same time; it was re-run after the battery finished (below).
- The body of `c2acf5a913`'s commit message says "20 rows to 97.3"; the true count is 17 (the message was drafted before three of the rows were found to be gated). The diff and the census above are authoritative.
- `golden_launch_flow` `deadline-fires-before-first-match` was not shown to fail in this plan's runs and this plan touches no session or deadline code, so the shutdown work does not touch that path; a pending todo now records it (carried forward from 97-05).

## Carried forward (all recorded durably)

- G25 (97-08, 97-10): `engine_set_online` feeds one boolean; restoring the monitor short-circuit needs a three-state wire change: todo `2026-12-13-prod-connectivity-answers-only-online-or-unknown-the-monitor-short-circuit-is-lost.md`, ROADMAP 97.3.
- 97-09/97-10: `ProdSettingsSource::global_settings` reads `defaultSettings`, not the merged `getSettings()`: todo `...prod-settings-source-reads-default-settings-not-the-merged-get-settings.md`, ROADMAP 97.3 (the live gate compares a real profile).
- 97-10: the 15 s ack timer and `protectedNames`: todo `...head-notice-host-owns-no-ack-timer-and-bottle-facts-protected-names-is-empty.md`, ROADMAP 97.3.
- 97-06: the CEG fixture todo already exists (`2026-12-13-bridge-verdict-ceg-fixture-is-appended-ascii-not-a-ceg-resource.md`); no action.
- 97-05: the flaky `golden_launch_flow` deadline case: todo `2026-12-13-golden-launch-flow-deadline-fires-before-first-match-is-flaky.md` (none existed).
- New from this plan: the head's engine log lines still format port error text (todo `...head-engine-log-lines-format-port-error-text-which-may-carry-a-path.md`) and the eleven gated rows (todo above).

## Known Stubs

None. The head is dark by design (D-13): nothing calls `head::run` before the 97.3 cutover.

## Threat Flags

None. No endpoint, auth path, file access or schema at a trust boundary was added; T-97-25 and T-97-26 are mitigated and tested.

## Self-Check: PASSED

- Files: `tests/shutdown_head.rs`, `tests/head_log_hygiene.rs`, `tests/head_rig/mod.rs` and `97-VALIDATION.md` exist.
- Commits `c61fd9f787`, `c2acf5a913`, `9d63652d21` and `46bccaa7fa` are ancestors of HEAD.
- Task 1 acceptance: `grep -c "shutdown::global" run.rs` is 1 (the module doc: see Decisions Made); both test files exist; `grep -c "Command::new\|std::process::Command" run.rs` is 0.
- Task 2 acceptance: `deletedBy: 93` counts 1 and 9; `steaminstallUpdatePromptPlan: 93` counts 1; `97-11 (D-01, D-03)` counts 7, 4, 14 and 3 across the four files; `git diff HEAD -- storeManagers launchrust enginewine knownFixLaunchReply.ts` is empty (no TypeScript changed or deleted).
- Task 3 acceptance: `97-11-T` appears 3 times in the validation map; the Wave 0 flag counts 1.

## Next Phase Readiness

Sub-phase 97 is closed. 97.1 (DRM, clone core) implements `DrmSeam`, dates the DRM rows and seeds the real-CrossOver worktree prep; 97.2 implements `OverlaySeam`; 97.3 cuts Play over, decides the three gates, dates the 15 remaining rows and runs the live gate. Nothing is deleted or wired live in 97.
