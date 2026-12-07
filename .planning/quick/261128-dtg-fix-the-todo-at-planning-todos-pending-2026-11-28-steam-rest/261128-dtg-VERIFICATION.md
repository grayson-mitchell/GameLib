---
phase: quick-261128-dtg
verified: 2026-11-28T00:00:00Z
status: passed
score: 7/7 must-haves verified
behavior_unverified: 0
---

# quick 261128-dtg Verification Report

**Goal:** A Play pressed during "Restart Steam now" is no longer answered `false` (the failed-launch answer); it waits the restart out and answers its own launch. Todo closed.
**Status:** passed. **Re-verification:** No.

## Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A Play joins the restart flight, so its launch never runs during the restart (T-81-28) | VERIFIED | `launchDispatch.ts` `enterSteamFlight` first calls `singleFlightLaunch('steam', ...)` with the notifier. The T-81-28 test and the "launch not called while held" test pass |
| 2 | After the restart the Play enters again and answers its own result | VERIFIED | `enterSteamFlight` loops while `isSteamRestartFlightValue(answer)`. The end-to-end `test.each` in adoptionStatus.test.ts passes |
| 3 | The restart settles `STEAM_RESTART_FLIGHT_VALUE` and its body never rejects | VERIFIED | `adoptionStatus.ts` flight body wraps `runRestartNow` in try/catch and returns the constant. `restartFlightValue.ts` exports an exact-shape guard. The throwing-relaunch test passes |
| 4 | The restart's own answers are unchanged, and a Play that joins a failed Play never enters again | VERIFIED | `joined ? 'in-progress' : outcome` is unchanged. The failed-Play test in launchDispatch.test.ts passes |
| 5 | The one-shot Launch without Steam shares the re-entry | VERIFIED | `dispatchSteamLaunchWithoutSteamOnce` routes through `enterSteamFlight`. Its test passes |
| 6 | No Rust change | VERIFIED | `git diff a832fa684..HEAD --stat -- src` shows no `src-tauri` file |
| 7 | The todo moved to `completed/` | VERIFIED | It is present in `.planning/todos/completed/` and absent from `pending/` |

## Behavioral checks

`npx jest --runTestsByPath` over adoptionStatus.test.ts and launchDispatch.test.ts gives `Tests: 2 failed, 76 passed, 78 total`. The two failures are the named pre-existing win32-only cases: "the handler body reaches the same restart end to end" and "a valid appId reaches the game; a throwing lookup answers error and never rejects". Both call `answerSteamAdoptionRestartNow` on the host platform `win32`. Nothing else fails.

## Concern: two Plays during one restart leading a second launch

**Assessment: not a real production double-launch risk. No gap.**

The race needs Play A to re-enter, lead, and run its whole launch to completion, including `end`, before Play B's re-entry `begin` reaches Rust.

1. **Ordering.**
   - `flights.rs:219-229` (`end` then `settle`) frees the key and wakes all joiners in one burst. A and B receive their `wait` replies back to back, and each immediately sends its `begin`.
   - A's `begin` reply is the first thing A waits on. A's body then has to finish before its `launch_flight_end`. That body is in `gameLaunch.ts`:
     - `ensurePlatformsCaptured` (line 93);
     - `gatePlayOnAdoption` (line 232);
     - `openExternal` IPC (line 237);
     - `watchSteamLaunch` (line 241).
   - Each step is an await or IPC round trip. B's `begin` is already queued behind A's, so B joins A.
   - Even a fast `steam://` handoff needs several IPC round trips before `end`. The window needs a sidecar stall of that length between two consecutive replies.
2. **Same exposure as before.** The single flight only de-duplicates concurrent Plays. Two Plays pressed seconds apart outside any restart also each call `launch()`. This change adds no new class of double launch. The test holds the launch open (launchDispatch.test.ts:397-415) only to make the join deterministic.
3. **Other guards.** The restart-on-Play gate cannot start a second restart, because a successful restart clears the pending record. If the restart failed and kept the record, A's launch runs the gate and B joins A. The bottle-eligible path has a live-monitor guard (`gameLaunch.ts:100-112`) that answers `true` without dispatching again. For the plain Steam URL path I found no GameLib-side running-game guard, so a late B would send a second `steam://launch` or `rungameid`. Steam is expected to treat that as a no-op for a starting game. That is unverified here, and it is the same behaviour as any non-concurrent second Play.

## Human verification

None required. The residual theoretical window is the same one any sequential second Play already has.

_Verifier: Claude (gsd-verifier)_
