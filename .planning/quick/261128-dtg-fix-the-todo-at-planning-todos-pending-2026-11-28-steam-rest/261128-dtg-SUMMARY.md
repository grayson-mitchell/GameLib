---
phase: quick-261128-dtg
plan: 01
subsystem: steam-launch
tags: [steam, single-flight, adoption, restart]
status: complete
requirements: ["quick:261128-dtg"]
key-files:
  created:
    - src/backend/storeManagers/steam/restartFlightValue.ts
  modified:
    - src/backend/storeManagers/steam/adoptionStatus.ts
    - src/backend/storeManagers/steam/launchDispatch.ts
    - src/backend/launchrust/flights.ts
    - src/backend/storeManagers/steam/__tests__/adoptionStatus.test.ts
    - src/backend/storeManagers/steam/__tests__/launchDispatch.test.ts
    - .planning/todos/completed/2026-11-28-steam-restart-flight-answers-false-to-a-play-pressed-meanwhile.md
decisions:
  - "The restart keeps the shared ('steam', appId) key; the join tells a restart leader apart by the value it settles (STEAM_RESTART_FLIGHT_VALUE). An own key would let a Play start a second quit-and-relaunch (T-81-28)."
actuals:
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 0e2bead50806165a717e3674c3015d24a1859e0c
plan_head_after: 250c602d8590551335afda769ee297a4b1187dd9
---

# Quick 261128-dtg: a Play pressed during Restart Steam now answers its own launch

A Play pressed while "Restart Steam now" runs still joins the restart's flight (no launch runs while Steam restarts), but when the restart settles it enters the flight again and answers its own launch result instead of the restart's `false`.

## Commits

- `a982b9bd5` Task 1: `restartFlightValue.ts` (new), the restart settles `STEAM_RESTART_FLIGHT_VALUE` and its body never rejects, `enterSteamFlight` re-enters silently for `dispatchSteamLaunch`, adoptionStatus tests.
- `e40dfc601` Task 2: the one-shot Launch without Steam enters through `enterSteamFlight` too; five new launchDispatch tests; comment-only change in `launchrust/flights.ts`.
- `250c602d8` Task 3: `git mv` of the todo to `completed/` with its Resolution.

## Measurements (Windows host)

| Suite | PRE | RED | After |
|---|---|---|---|
| adoptionStatus | 2 failed, 52 passed, 54 | 6 failed, 51 passed, 57 | 2 failed, 55 passed, 57 |
| launchDispatch | 16 passed | 1 failed, 20 passed, 21 (Task 2 RED) | 21 passed |
| flights.shims + steamFlows + engineWineShimSchedule + launchPortComplete | 399 passed | n/a | 399 passed |
| cargo `-p gamelib-launch --test single_flight` | 18 passed | n/a | 18 passed |

The two adoptionStatus failures are the pre-existing win32-only ones and fail identically before and after (they call `answerSteamAdoptionRestartNow`, which uses the default `hostPlatform()`, `win32` here; CI is ubuntu):
- `Restart Steam now at the GameLib 1026 edge, no pending record (D-02, Phase 81 Gap 2) > the handler body reaches the same restart end to end`
- `the action handler bodies reject a bad appId before doing anything (T-81-27) > a valid appId reaches the game; a throwing lookup answers error and never rejects`

Task 1 RED (4 new failures plus the 2 environmental ones) was observed before the production change. `tsc --noEmit` 0, `eslint --max-warnings 0` 0, `prettier --check` 0 over every written TS path. `pnpm planning-gates` 12/12. Grep gates: `1 2 2 1` after Task 1, `3 0` after Task 2.

## Guard mutations (all reverted, files byte-identical afterwards)

- Restart body answers `false` again: the T-81-28 test and both `test.each` rows and the throwing-restart test fail (6 failed incl. the 2 environmental).
- Body's own catch dropped: the throwing-restart test fails.
- Re-entry loop disabled: both `test.each` rows and the throwing-restart test fail.
- Notifier passed on re-entry: the two-Plays test fails on the notice count.
- Re-enter on any non-true answer: a type error (`tsc`/ts-jest reports 0 tests run), so the failed-Play test could not be shown failing by behavior; the exact-shape guard is what the guard-shape test pins.

## Deviations from Plan

- **[Rule 1 - type] noUncheckedIndexedAccess** in the new adoptionStatus test: `invocationCallOrder[n]` and `writes[0]` are possibly undefined; added `?? 0` / `?? Infinity` / `?.`. Same commit as the test.
- The "two Plays that join one restart" test holds the launch promise open until both Plays have re-entered, so the second Play deterministically joins the first's launch rather than racing it (a Play that arrives after the first launch settled would legitimately lead a second launch). Assertions are the plan's.

No Rust, golden fixture or delta file was touched by any dtg commit (0 `src-tauri/` paths). No package installed.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

`restartFlightValue.ts` present; commits a982b9bd5, e40dfc601, 250c602d8 on main; todo present in `completed/` and absent from `pending/`.
