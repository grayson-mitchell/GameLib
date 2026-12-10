---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 08
subsystem: testing
tags: [golden, oracle, steam-bridge, helper-ready, steam-wait, other-session, pin, fake-timers, jest, rust-gate]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: the helper_ready recorder over ensureLaunchHelperReady, createScriptedSocketFactory, answerWith, advanceUntilSettled, flushMicrotasks (96-05)
provides:
  - 16 more helper_ready goldens (27 in all, HELPER_READY_FLOOR = 27, MANIFEST count 27 and floor 27): the Steam-wait hold for both causes, the WHOAMI not-signed-in and not-logged-on holds, offline by choice true/false/unreadable, the offline flag, the other-session guard (before the first spawn, on a hold respawn, signed-out-then-clear settle), entry reuse and respawn, an InitFlat-failed entry respawned, the pin (once per call, handed to the 480 spawn, outliving its 10 s wait) and two appIds at once
  - gate tags helper-steam-wait (5 cases) and two-games-at-once (the D-08 live-gate items now have recorded cases)
  - the file-backed steamfiles test double answers steamfiles_read_loginusers_offline_mode from the seeded HOME
affects: [96-12 helper/ready.rs replay (holds the Rust machine to every case), 96-17 cutover, 96-26 tag floors]

actuals:
  tokens: 70000
  tasks: 2
  commits: 2
plan_head_before: 6564f527d5f8fc1a525b4c41d52e64f13ab2c1b4
plan_head_after: fb9a00ecce7aab207351ed952a5b3208004e7f70
commits: 2

tech-stack:
  added: []
  patterns:
    - "A case seeds Steam's loginusers.vdf into the fake HOME (seedFiles) and records its steamfiles reads as result.steamfilesReads, only for cases that seed files, so the 96-05 goldens keep their bytes"
    - "The Rust notice seq is a per-case counter (1, 2, ...), so a wait notice's end seq is always newer than its begin"
    - "A step list can carry advance { ms }: virtual time passes with no call in flight (a late pin reply lands)"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_ready/ (16 helper_ready--*.json cases)
  modified:
    - src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
    - src/backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_ready/MANIFEST.json

key-decisions:
  - "The unreadable offline arm is a missing loginusers.vdf (the crate's fail-soft null), not a rejected invoke: that is the real Rust outcome, and the rejected-invoke path is already covered by steamOfflineMode.test.ts"
  - "helperRig.ts needed no change: its per-spawn helper timelines and the harness's opens recording already carry the new cases"
  - "Only the five direct Steam-wait holds carry the helper-steam-wait tag; the other-session-on-a-hold-respawn case is tagged none because it ends at the guard, not at a ready helper"

requirements-completed: [STM-04]

duration: 45min
completed: 2026-12-10
---

# Phase 96 Plan 08: helper_ready Steam-wait, offline, other-session, reuse, pin and concurrency arms Summary

**The helper readiness machine's remaining arms recorded from the real `ensureLaunchHelperReady`: the Steam-wait hold for both causes, the offline-by-choice rule, the other-session guard inside the ensure, entry reuse and respawn, the pin, and two games at once, 27 cases in all.**

## Accomplishments

- Task 1 (tracer): `steam-not-running-hold-then-ready` (tag `helper-steam-wait`): the first two helpers' InitFlat fail with the quit-Steam text, one `steam://open/main`, the begin notice (seq 1), a respawn every 3,000 virtual ms with an other-session run before each, the third helper ready at 6,250 ms, the end notice (seq 2).
- Task 2, the 15 other cases: `steam-not-signed-in-budget-exhausted` (twenty helpers, gives up at 60,000 ms, one setup frame with `fallbackAvailable: false`, end notice after it), `whoami-not-signed-in-holds` (0x03), `not-logged-on-offline-by-choice-launches` (0x04, loginusers 1), `not-logged-on-signed-out-holds` (0x04, loginusers 0), `not-logged-on-unreadable-launches` (no file), `offline-flag-skips-loginusers-read` (zero steamfiles reads while a signed-out file is seeded), `other-session-playing-before-first-spawn` (no helper spawn, no pin call), `other-session-playing-on-a-hold-respawn`, `other-session-signed-out-then-clear-settles` (the read at 3,000 ms, the settle read at 5,000 ms, the spawn at 5,000 ms), `reused-live-entry-no-pin-and-no-guard`, `reused-identity-only-not-ready-respawns-full`, `initflat-failed-entry-is-stopped-and-respawned`, `pin-resolved-once-and-handed-to-the-fallback` (`--steam-api-dylib` on both spawns, one pin call), `pin-outlives-its-wait-is-unpinned` (the UNPINNED line at 10,000 ms, no `--steam-api-dylib`, then the late line after an `advance` step) and `two-appids-at-once` (tag `two-games-at-once`: two entries, two spawns, `stop 206060` leaves `hasLive` true).
- The wait-notice end seq is greater than its begin seq in every holding case, and every non-holding case records neither notice.
- `HELPER_READY_FLOOR = 27`; MANIFEST `{count: 27, floor: 27}`. `gate_tags` prints `helper-steam-wait: 5` and `two-games-at-once: 2`. No second KEPT row was added: the family has had its row since 96-05.

## Task Commits

1. Task 1 (tracer): `e9447efd2` - the Steam-wait hold recorded end to end, notice seq as a counter, floor 12
2. Task 2: `fb9a00ecc` - the 15 remaining arms, loginusers double, floor 27

## Notes for 96-12

- A case that seeds `config/loginusers.vdf` carries it in `seed.files` (path relative to `<HOME>`, macOS Steam root `Library/Application Support/Steam`) and records `result.steamfilesReads` per ensure step. The Rust replay reads the same seeded file with `gamelib-steamfiles`; the offline flag arm must show zero reads.
- The other-session helper run answers come from the case (`otherSession`, the last answer repeating), and every run is a recorded spawn (`--steam-playing-session`, `timeoutMs` 10000) beside the long-lived helper spawns, in call order.
- `pin-outlives-its-wait-is-unpinned` ends with an `advance` step (op `advance`, input `{ms: 10000}`): the late log line belongs to that step, not to the ensure.
- The recorder pins `process.platform` to darwin and clears `GAMELIB_STEAM_OTHER_SESSION_CHECK` (as in 96-05) and now also `GAMELIB_STEAM_ROOT_DEFAULT`, which the loginusers read resolves first.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The harness's steamfiles double did not answer the loginusers channel**
- **Found during:** Task 2 planning (the 96-05 carry-forward said the harness answers it from the seeded HOME)
- **Issue:** `fsBackedSteamFiles` had no `steamfiles_read_loginusers_offline_mode` handler, so every read rejected and the offline-by-choice arms could not be recorded.
- **Fix:** added a file-backed handler mirroring the crate's rule (the user marked `MostRecent`, or the only user; a missing or unpicked file is `null`). It is a test double, never a parser.
- **Files modified:** src/backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles.ts
- **Commit:** fb9a00ecc

**2. [Plan shape] `not-logged-on-unreadable-launches` is a missing file, not a rejected read**
- The plan says "the loginusers read rejects". The crate never rejects: it returns `wantsOfflineMode: null` for a missing or malformed file, which is what the Rust replay will see. The TS outcome is the same (launch) and the rejected-invoke arm of `readSteamWantsOfflineMode` stays covered by its own unit test.

**3. [Plan shape] `helperRig.ts` and the tracer's `opens` recording were not touched**
- Per-spawn timelines already exist (`helpers: HelperScript[]`) and the harness records `opens` on every step, so the plan's optional rig extension was not needed.

### Other notes

- No `.planning/REQUIREMENTS.md` exists in this worktree, so `requirements mark-complete` for STM-04 was not run.
- `syncManifest` only ever raised the manifest floor, so a first write at a too-high floor left `floor` ahead of `count`; the manifest was corrected by hand to 27/27 and re-recorded clean.

## Known Stubs

None.

## Threat Flags

None. T-96-18: every Steam answer is scripted (helper lines, socket frames, helper runs, a seeded synthetic loginusers file holding only `MostRecent` and `WantsOfflineMode`); the recorder's per-case checks (no secret, no ASCII-hex secret, no state dir, no helper path in any recorded byte) run for all 27 cases.

## Self-Check: PASSED

- `ls .../golden/helper_ready | grep -c '^helper_ready--'` is 27: FOUND
- `grep -l '"two-games-at-once"'` over the family: 1 file, FOUND
- `helper_ready--steam-not-running-hold-then-ready.json` holds `steam://open/main` and `"helper-steam-wait"`: FOUND
- commits `e9447efd2` and `fb9a00ecc`: FOUND
- verify: oracle write then compare run, `steamBridgeInstallPortComplete` and `stubRustSteamFiles` suites, `gate_tags` (12 passed), eslint, `prettier --check` over both TS files, `pnpm find-deadcode`: all clean
