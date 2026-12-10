---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 09
subsystem: testing
tags: [golden, oracle, steam-bridge, other-session, play-here, jest, rust-gate]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: the helper_protocol golden family and the oracle harness conventions (96-01), helperRig.ts helpers (96-05)
provides:
  - the other_session golden family (36 cases) recorded from the real otherSessionPlaying.ts and playHere.ts
  - gate_tags.rs FAMILIES at 17 naming other_session
  - KEPT row and family floor 17 in steamBridgeInstallPortComplete.test.ts
affects: [96-10 helper/other_session.rs replay, 96-26 tag floors]

actuals:
  tokens: 21000
  tasks: 2
  commits: 2
plan_head_before: a8f958e53676d058689787a7865a53a1180419fa
plan_head_after: f69d874fc3a99ed0eec5f43c954ea7184b538bb7
commits: 2

tech-stack:
  added: []
  patterns:
    - "Scripted helper run over the harness runHelper: a case step lists the replies it consumes, an unscripted run rejects loudly, so a case that must run nothing scripts nothing"
    - "Guard settle recorded on jest modern fake timers via advanceUntilSettled, so the 2,000 ms wait is an exact virtual time in the step record"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgeOtherSession.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/other_session/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/other_session/ (36 other_session--*.json cases)
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "Every other_session case is tagged none: no live-gate item localises to the guard or the kick"
  - "Each step records its call input (platform, helper exists, the env switch, and the raw appId for Play here), its answer, the logger lines and, through the harness, every helper run, so the Rust replay needs nothing the golden does not hold"

patterns-established:
  - "Record before port: helper/other_session.rs in 96-10 replays this family"

requirements-completed: [STM-04]

duration: 25min
completed: 2026-12-10
---

# Phase 96 Plan 09: other_session golden family Summary

**The other-session guard and the "Play here" kick (read, guard, kick and `answerSteamPlayHere` from the real TypeScript, over a scripted helper run) recorded as a 36-case `other_session` golden family, gated by `FAMILIES` at 17.**

## Accomplishments

- Task 1 (tracer): `other_session--read-playing-with-app` records the one run (`['<HELPER>', '--steam-playing-session']`, `timeoutMs` 10000, the scripted reply) and the verdict `{ kind: 'playing', otherAppId: 570 }`. Compared on the default run and loaded by the Rust gate (`gate_tags` 12 passed).
- Task 2: the other 35 cases.
  - Read (17 in all): disabled by env, not macOS, helper missing, run throws, `code: null` (a timed-out run, whose printed result line is not believed), no result line with a 400-char stderr (the log keeps the last 300), empty stdout, blank-lines stdout, non-JSON last line, JSON non-object last line, `unavailable` with its reason, result not ok, signed out, `otherAppId` 0 answering `null`, clear, and an unknown playing value.
  - Guard (3): a signed-out reading then a clear waits 2,000 ms and reads again (the second step settles at `atMs` 2000 with two runs), an unknown reason is logged once and a different reason is logged, and a playing verdict logs the refusal.
  - Kick (12): disabled, not macOS, helper missing, run throws, no result line, unavailable reason, signed out, `nobody-playing` as `already-clear`, a declined kick with another reason, `kicked 1 cleared 1` as `cleared`, `cleared 0` as `still-playing`, and a missing `cleared` as `helper-failed`.
  - Play here (4): a non-string appId and an eleven-digit appId answer false with no run and no log; a valid appId answers true on `cleared` and false on `still-playing`.
- Explicit edges from the plan are each a recorded case: empty stdout, blank-only stdout, non-JSON last line, the 300-char stderr tail, and the settle wait plus no double log.
- MANIFEST `{count: 36, floor: 36}`; `OTHER_SESSION_FLOOR = 36` in the test (two uses, so the floor guard fails on an empty case list).
- T-96-19: `run` is a scripted function, no process starts, the helper path is a fixed fake that does not exist on disk. T-96-20: stderr is scripted fixture text. No golden holds `/Users/` or a user name, and the test asserts `HELPER_PATH` never reaches a recorded byte.

## Verification

- `jest` on the oracle test (write run, then compare run): 38 passed. With `steamBridgeInstallPortComplete.test.ts`: 122 passed.
- `cargo test -p gamelib-steambridge --test gate_tags`: 12 passed; `cargo fmt -p gamelib-steambridge --check` clean.
- `pnpm codecheck` clean; `npx prettier --check` clean on the oracle test and `steamBridgeInstallPortComplete.test.ts` (golden JSON is prettier-ignored; `gate_tags.rs` is covered by `cargo fmt`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] KEPT row and family floor in steamBridgeInstallPortComplete.test.ts**
- **Found during:** Task 1
- **Issue:** The plan's `files_modified` omits `steamBridgeInstallPortComplete.test.ts`, but its KEPT list must hold the `MANIFEST.json` of every golden family on disk, so a new family makes it fail.
- **Fix:** Added the `other_session/MANIFEST.json` KEPT row and raised the golden-family floor from 16 to 17 (the orchestrator's note named this requirement).
- **Files modified:** `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts`
- **Commit:** aca1d5e9c9

**2. Case count above the plan's "about 33"**
- The plan's case list names 33 cases; two extra read edges (`read-empty-stdout`, `read-json-non-object-last-line`) were added because the plan's edge truths require "an empty stdout" and "a non-JSON last line" each as its own recorded case, and a JSON non-object is the one other branch of the result-line parse. The floor is 36.

## Known Stubs

None.

## Threat Flags

None. The recorder adds no endpoint, auth path or file access outside the harness's fake HOME.

## Self-Check: PASSED

- FOUND: src/backend/__tests__/oracle/steamBridgeOtherSession.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/other_session/MANIFEST.json (36 case files)
- FOUND commits: aca1d5e9c9 (Task 1), f69d874fc3 (Task 2)
