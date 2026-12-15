---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 14
subsystem: steam-bridge
tags: [steam-bridge, oracle, golden, bottle-lifecycle, fake-timers]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: the first half of bottle_lifecycle and bottleRig.ts (96-11)
provides:
  - "bottle_lifecycle recorded in full from the real TS: 60 goldens (floor 60), including the real endPerGameBridgeBottleSession, discardNewBridgeBottle, reapBottleSurvivors, the createBottleSettles schedule under fake timers and installBridgeSharedRedists"
  - "bottleRig.ts: useBottleVirtualTimers and advanceBottleTime (virtual time for the settle cases)"
  - "GOLDEN_FILE_FLOOR raised 413 -> 659, the committed golden file count"
affects: [96.1 per-game bottle lifecycle port (replays this family)]

actuals:
  tokens: 5700
  tasks: 2
  commits: 2
plan_head_before: a5d574f15d8250af1667d384b25c4755ddd34813
plan_head_after: f177a99ea6e008e1ea8c58d5cb2ddf516cc36dc1
commits: 2

tech-stack:
  added: []
  patterns:
    - "A step may carry owns: the apps whose bottle it may name; every other seeded bottle is a sibling that must stay unnamed and unchanged (a bare clock advance owns none by default)"
    - "Settle cases install virtual timers (setTimeout, clearTimeout, Date) per case and advance them with advanceTimersByTimeAsync; each advance step records atMs"

key-files:
  created:
    - 27 goldens under src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/bottle_lifecycle/
  modified:
    - src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts
    - src/backend/testUtils/steamBridgeOracle/bottleRig.ts
    - src/backend/__tests__/steamBridgeFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/bottle_lifecycle/MANIFEST.json

key-decisions:
  - "The rig's created-bottle removal answers false (removes nothing) for a name that is not one plain segment, as Rust's safety guard does, instead of throwing: discardNewBridgeBottle does not catch, and the documented Rust contract is a false answer"
  - "Settle step ownership is per step (owns), so two apps' settles are proven independent: a cancelled app's bottle is never named and the other app's settle fires on its own clock"

patterns-established:
  - "Plan scope grew from 14 listed cases to 27 new goldens (60 total): the extras are the TS test titles the plan's own never-throws and ordering truths call for (reap reply shapes, hint fallback, DRM-runner kill, reschedule replaces, two apps on their own clocks, refused bottle name, redist offline, reject and DRM runner)"
---

# Phase 96 Plan 14: bottle_lifecycle finished Summary

The per-game bridge bottle lifecycle is now recorded end to end from the real TS (60 goldens, floor 60), including the session-end kill with the registered engine's wineserver, discard, reap, the 6 s settle schedule under fake timers and the shared-redist adapter, ready for 96.1's port.

## What was recorded

- **Task 1 (tracer, 620c44cb33):** `end-session-kills-with-the-registered-engine`: the real `endPerGameBridgeBottleSession` with a pinned engine registered for the app records the kill naming only the app's bottle with the engine's own wineserver, the `scope: 'all'` reap after it, the answer `true` and the log line. Re-run end to end (write, then compare, then `gate_tags`) before expanding.
- **Task 2 (f177a99ea6):** the other 26 new goldens, all with a sibling bottle seeded (digest before and after, never named):
  - session end: no registered engine, registered DRM runner, unusable engine hint falls back to CrossOver, kill rejects answers `false` with the warning
  - discard: removes only its own bottle; a foreign name (`a/../b`) is refused by the guard and removes nothing
  - reap: reaped, nothing to reap, idle-only keeps a non-Wine member, a short reply fills the counts, a reply that is not a report answers undefined, the engine rejects (one warning)
  - settle (virtual time, `atMs` recorded): fires at exactly 6,000 ms and not at 5,999; cancelled by a new launch never fires; cancel with nothing pending; reschedule replaces the pending one; two apps independent (the cancelled one never fires, the other fires on its own clock); two apps each firing on their own clock; a bottle name that is not the app's own refuses (`false`, nothing scheduled); a failed reap is a warning
  - redist adapter: settled (allowLogon true), skipped, cancelled, offline (warning), a bad reply fails closed to unsettled, a rejection lets the launch carry on, a DRM runner's bin dir rides along
- `BOTTLE_LIFECYCLE_FLOOR` 32 -> 60 (equals the recorded count); `MANIFEST.json` `{count: 60, floor: 60}`.
- `GOLDEN_FILE_FLOOR` in `steamBridgeFixtureRedaction.test.ts` raised 413 -> 659, the committed golden file count; the test is green.

## Verification

- `steamBridgeBottleLifecycle.oracle.test.ts` writes and compares green (62 tests); `sharedBridgeBottleRetired.test.ts` green; `cargo test -p gamelib-steambridge --test gate_tags` 12 passed; `steamBridgeFixtureRedaction.test.ts` green; `npx prettier --check` clean on the changed non-golden files (goldens are prettier-ignored). The 33 goldens from 96-11 and Task 1 did not change when the family was rewritten.
- Per step the test asserts a sibling was never named and its tree digest is unchanged (T-96-33).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Rig's created-bottle removal threw on a non-plain name**
- **Found during:** Task 2 (`discard-refused-foreign-name`)
- **Issue:** the rig's scripted `engine_bottle_remove_created` threw for `a/../b`, which `discardNewBridgeBottle` does not catch; Rust's guard answers `false`.
- **Fix:** the rig answers `false` and removes nothing for a name that is not one plain segment.
- **Files modified:** `src/backend/testUtils/steamBridgeOracle/bottleRig.ts`
- **Commit:** f177a99ea6

**2. [Scope note] More cases than the plan's list**
- The plan listed 14 Task 2 cases; 26 were recorded (60 total, acceptance asked for at least 30). The extras are named above and each maps to a TS `it` title or one of the plan's own never-throws and ordering truths. The floor is the final count, as the plan requires.

**3. [Plan path] `sharedBridgeBottleRetired.test.ts` lives at `src/backend/__tests__/`, as the plan's verify names it; it ran green.**

### Required reading carry-over
- `GOLDEN_FILE_FLOOR` raised to the measured 659 as asked.

## Known Stubs

None.

## Threat Flags

None. Every engine op is scripted, every bottle is a fake-HOME fixture, and T-96-33 is mitigated by the per-step sibling census and digest.

## Self-Check: PASSED

- 60 `bottle_lifecycle--*` goldens on disk, `end-session-kills-with-the-registered-engine.json` present
- commits 620c44cb33 and f177a99ea6 are on the branch
