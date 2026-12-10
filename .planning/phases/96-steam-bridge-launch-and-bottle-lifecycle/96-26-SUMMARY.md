---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 26
subsystem: steam-bridge
tags: [steam-bridge, gate-tags, schedule, census, deadcode, deferred-items, phase-battery]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-12 to 96-25: the eight 96 tagged golden families (helper_spawn, helper_ready, other_session, bottle_lifecycle, launch_flow, session_monitor), the rigs and the schedules"
provides:
  - "gate_tags.rs TAG_FLOOR with the eight 96 live-gate tags (13 entries), each floored at the count the families hold, with a planted-failure guard"
  - "106 real schedule rows re-dated from 96 to 96.4 (24 launch, 30 services, 40 engine-wine, 9 steamlib, 3 launch glue)"
  - "the 96 row census in steamLaunchPortComplete.test.ts (PHASE_96_ROW, phase96Rows, PHASE_96_FIXTURES) with a self-test"
  - "the phase battery green, every deferred item with a disposition, find-deadcode clean"
affects: [96.1, 96.2, 96.3, 96.4]

actuals:
  tokens: 11000
  tasks: 3
  commits: 4
plan_head_before: 80701faeff5b3f9991155a378c0bc921ab304ec8
plan_head_after: 7531f1ffafd4f10db46d08e188aee944c4024d4d
commits: 4

tech-stack:
  added: []
  patterns:
    - "A schedule row whose callers outlive a sub-phase carries the sub-phase that deletes it (96.4 as the upper bound); a census pins each file's `deletedBy: 96` literals to its planted-fixture allowance"

key-files:
  created:
    - .planning/todos/pending/2026-12-10-steamlaunch-delete-route-test-assumes-the-linux-system-steam-library.md
    - .planning/todos/pending/2026-12-10-gamelib-shell-clippy-has-twelve-errors-in-login-window-and-store-embed-files.md
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/launchPortComplete.test.ts
    - src/backend/__tests__/steamLaunchPortComplete.test.ts
    - src/backend/testUtils/steamBridgeOracle/helperRig.ts
    - src/backend/testUtils/steamBridgeOracle/sessionRig.ts
    - src/backend/testUtils/steamBridgeOracle/launchRig.ts
    - src-tauri/src/steambridge_dispatch.rs
  deleted:
    - src/backend/testUtils/childBackedRunner.ts

decisions:
  - "The 96 tag floors sit at the measured counts (helper-steam-wait 7, two-games-at-once 4, launch-verified-relaunch 3, stop-mid-session 6, deadline-fired 5, bottle-reuse 1, bottle-remove-sibling-untouched 7, builtin-engine-selection 10); every measured count met its stated minimum"
  - "launchPortComplete's two glue-phase allow-lists replace 96 with 96.4 (96 may no longer delete anything once the sub-phase is complete) rather than adding 96.4 beside it"
  - "helperRig.ts kept as a one-function file (captureHelperLogs) rather than moving the function, since the session-monitor oracle imports that path"

metrics:
  tasks: 3
  commits: 4
---

# Phase 96 Plan 26: Close sub-phase 96 Summary

The eight 96 live-gate tags are floored over the real golden families, all 106 schedule rows that said `deletedBy: 96` now say 96.4 with a census that keeps it so, the unused oracle rig exports are gone, every deferred item has a disposition, and the whole phase battery is green apart from one pre-existing, evidenced, host-dependent shell test.

## Task commits

| Task | Name | Commit |
| ---- | ---- | ------ |
| 1 | Tracer: the eight 96 live-gate tags floored | `40519bbe9e` |
| 2 | Every remaining 96 row re-dated, and the census | `943f9479f1` |
| 3a | Carry-forward: unused rig exports and the dead childBackedRunner | `36e46202a7` |
| 3b | Deferred items closed out, flakes fixed, todos filed | `7531f1ffaf` |

## Task 1: the tags

The census printed (from `cargo test -p gamelib-steambridge --test gate_tags -- --nocapture`): helper-steam-wait 7, two-games-at-once 4, launch-verified-relaunch 3, stop-mid-session 6, deadline-fired 5, bottle-reuse 1, bottle-remove-sibling-untouched 7, builtin-engine-selection 10 (and the five older tags unchanged: verified-reinstall 20, stop-mid-install 9, ceg-dead-end 4, verify-clean-repaired 2, fresh-install 1). `TAG_FLOOR` is now `[(&str, usize); 13]`; no existing floor moved. A new planted-failure test (`a_census_missing_a_96_tag_fails_naming_it`) drops `deadline-fired` and shorts `two-games-at-once`; both fail naming the tag. `FAMILIES` already held 20 and named every directory. 13 tests pass.

## Task 2: the row census (D-03), real rows versus planted fixtures

| File | `deletedBy: 96` literals before | real (re-dated) | planted (kept) |
| ---- | ------------------------------- | --------------- | -------------- |
| steamLaunchShimSchedule | 26 | 24 | 2 (`row()` default, router-branch self-test) |
| steamServicesShimSchedule | 30 | 30 | 0 |
| engineWineShimSchedule | 41 | 40 | 1 (`TWIN` fixture) |
| steamLibShimSchedule | 9 | 9 | 0 |
| launchPortComplete | 3 | 3 (glue rows) | 0 |
| humbleShortcutsShimSchedule | 1 | 0 | 1 (`RELOCATED` fixture) |

Total 106 re-dated. The census describe in `steamLaunchPortComplete.test.ts` asserts each of the seven census files holds exactly its allowance, and its self-test plants an extra row into the services schedule's text and watches it counted. Expectation maps in the schedule tests that pinned `96` for re-dated rows (`acquireAuthenticated`, the steaminstall shims, `steamlibBridgeFailed`/`MacArch`/`UninstallObserve`/`BridgeRunningSet`/`Clear`) moved to 96.4 with their rows; the launch schedule's `RouterBranch.deletedBy` union gained 96.4. Each of the five headers gained the 96-26 sentence, and the `SteamLibraryMirror` comment no longer names the deleted wait notice.

## Deviations from Plan

**1. [Rule 1 - Bug] Two oracle-recorder importers missing from the engine-wine schedule.**
- **Found during:** Task 2 (the schedule suite went red on "every row is imported by exactly its listed callers").
- **Issue:** 96-25's `sessionRig.ts` imports `enginewine/deadline.ts` and `selectionView.ts`, which `DEADLINE_SHIM_IMPORTERS` and the `engineSelectionView` row did not list.
- **Fix:** listed `sessionRig.ts` in both.
- **Files:** `src/backend/__tests__/engineWineShimSchedule.test.ts`. **Commit:** `943f9479f1`.

**2. [Rule 3 - Blocking] The re-date needed the glue and expectation checks to accept 96.4.**
- `launchPortComplete`'s `INTERIM_GLUE_DELETED_BY` and `LAUNCH_GLUE_DELETED_BY` allowed 96 (now 96.4), and several expectation maps pinned 96. Updated as above; no floor or planted-fixture outcome changed. **Commit:** `943f9479f1`.

**3. [Rule 1 - Bug] The shell's test target did not compile since 96-24.**
- **Found during:** Task 3 (running the delete-route test).
- **Issue:** `src-tauri/src/steambridge_dispatch.rs` `include_str!`d the deleted `src/backend/storeManagers/steam/bridge/otherSessionPlaying.ts`, so `cargo test --bin gamelib-shell` failed with a compile error (so the plan's `cargo test --bin gamelib-shell steambridge` step could not have been green).
- **Fix:** dropped that TS-text assertion (its TS twin is gone; `golden_other_session.rs` holds the recorded cases). 47 steambridge tests pass again.
- **Commit:** `7531f1ffaf`.

**4. [Rule 1 - Bug] Flakes fixed (see the deferred items below)**: the pin-resolve share test and four scans of `meta/`. **Commit:** `7531f1ffaf`.

## Carry-forward checklist (from 96-18)

- [x] `pnpm find-deadcode`: `bottleRig.ts` was already clean. `helperRig.ts` reduced to `captureHelperLogs` (its scripted runner, socket factory and drivers lost their last caller in 96-24). `sessionRig.ts` (`recordMonitorCallbacks`, `scriptedListing`, `sessionBottle` and nine types) and `launchRig.ts` (`RecordedMonitorEvent`, `RecordedSettle`) stopped exporting what only they use. `childBackedRunner.ts`, a file nothing imported, was deleted. Result: `PASS (307 baselined knip findings ...)`.
- [x] `deferred-items.md`: every entry has a fix or a disposition (below).

## Deferred items, dispositions

- `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`: **pre-existing**. `git log fd168a544..HEAD` over `steamlaunch_dispatch.rs`, `gamelib-steaminstall` and `gamelib-steamlaunch` is empty; `location::steam_libraries` adds `/usr/share/steam` under `cfg!(target_os = "linux")` only, and the test plants that path. Todo filed (`severity: minor`, `platform: macos`, `ready: code`). (Evidence is the empty log range and the code, not a base-commit run in a throwaway worktree.)
- 12 `cargo clippy --bin gamelib-shell -- -D warnings` errors: **pre-existing**, re-run now, exactly the six files named, none touched since `fd168a544`. Todo filed; CI runs clippy as a shrink-only ceiling ratchet, so they are baselined.
- `a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight`: **fixed by reasoning, not observation**. The 60 ms wait can end before the resolve thread was first scheduled, leaving `calls == 0` at the assertion; the test now waits (bounded) for the thread to count first. Did not reproduce in 60 runs under 16 CPU hogs.
- `phase70PassthroughCensus` and `fakeHomeIsolation`: **fixed**. Both walk `meta/`, where `runTsSignals.test.ts` writes `runTs.__probe__.cjs` briefly; a scan that lists then reads it hits ENOENT. The same race failed `loggerPortComplete` in this plan's first full jest run (ENOENT on the probe file). The four scans (logger, nativeSeam, fakeHomeIsolation, phase70) now skip `.__probe__.` files as nine others already did. The root cause stays in the existing probe-race todo, which was updated.
- 96-21's `usedBy` for `launchRig.ts` on the `SteamGameHandle` row: already fixed before this plan (suite green).
- 96-24's todo for the `steam_api_pin_resolve` and loginusers channels: already filed, untouched.

## Phase battery results

- `cargo test -p gamelib-steambridge -p gamelib-steambridge-cli -p gamelib-steamlaunch -p gamelib-engine -p gamelib-proc -p gamelib-log`: exit 0, 86 `test result: ok` lines, 1485 passed, 0 failed, no `panicked`.
- `cargo test --bin gamelib-shell steambridge`: `47 passed; 0 failed`. The whole shell target: `1258 passed; 1 failed; 2 ignored` (the one failure is the pre-existing delete-route test above).
- `cargo clippy -p gamelib-steambridge -p gamelib-log --all-targets -- -D warnings`: clean.
- `pnpm check:ipc-contract`: `ipc_contract.rs is up to date`, `ipcSchemaSnapshot.json is up to date`.
- `pnpm codecheck`: clean. `pnpm lint`: exit 0, `production: PASS | tests: PASS`.
- `pnpm planning-gates`: `12/12 planning gates passed`.
- `pnpm find-deadcode`: PASS (307 baselined findings).
- `pnpm exec jest src/backend meta` (final run): `Test Suites: 6 skipped, 679 passed, 679 of 685 total`; `Tests: 71 skipped, 16553 passed, 16624 total`, no failures.
- Prettier `--check` over the six Task 2 test files, the three rigs and the four scan files: clean. `cargo fmt --check -p gamelib-shell` reports only `ipc_contract.rs` (generated, untouched here).

## Known Stubs

None.

## Threat Flags

None. No network, auth, file-access or schema surface was added.

## Self-Check: PASSED

Commits `40519bbe9e`, `943f9479f1`, `36e46202a7`, `7531f1ffaf` are ancestors of HEAD; the two todo files, `deferred-items.md` and this summary exist.
