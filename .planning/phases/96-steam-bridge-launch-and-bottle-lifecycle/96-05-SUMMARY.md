---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 05
subsystem: testing
tags: [golden, oracle, steam-bridge, helper-ready, readiness-probe, fake-timers, jest, rust-gate]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: helperRig.ts (createScriptedHelperRunner, captureHelperLogs, normaliseHelperSpawn, runChunkTimeline, scrubHelperText, flushMicrotasks, peekSettled) and the helper_spawn family (96-03)
provides:
  - ensureLaunchHelperReady(steamGame, offline), the one helper-readiness seam of a bridged Play, extracted from launchBridgeGameBody with no change of behaviour
  - the helper_ready golden family (11 cases, floor 11) recorded from the real ensureLaunchHelperReady over a scripted runner, a scripted node:net socket and the harness's scripted Rust host
  - helperRig.ts additions createScriptedSocketFactory, answerWith, a scripted bounded run, and advanceUntilSettled
  - gate_tags.rs FAMILIES at 16 naming helper_ready, and a KEPT row for its manifest
affects: [96-08 helper_ready Steam-wait, offline, other-session, reuse, pin and concurrency arms (raises HELPER_READY_FLOOR), 96-12 helper/ready.rs replay, 96-17 cutover (replaces ensureLaunchHelperReady), 96-26 tag floors]

actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: 9ba648eb2471703e311cf55ec97c673521c73283
plan_head_after: 737063e548cc63eace0994ba0265a18471ded9c2
commits: 2

tech-stack:
  added: []
  patterns:
    - "Virtual time over jest modern fake timers, advanced one pending timer at a time (advanceTimersToNextTimerAsync), so every poll, probe and wait fires at its exact time and the golden's atMs values are exact, never a multiple of a step"
    - "A scripted node:net Socket: each new Socket() takes the next connection script (refuse, or one answer/silent/close per frame written); every frame is decoded with the real decodeRequest and recorded, the launch secret in a HELLO arg spelled <secret>"
    - "A helper is a timeline of stderr chunks scheduled with setTimeout at spawn (afterMs relative to the spawn), recorded in the spawn's reply so the Rust replay drives the same timeline"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_ready/ (MANIFEST.json and 11 helper_ready--*.json cases)
  modified:
    - src/backend/storeManagers/steam/gameBridgeLaunch.ts
    - src/backend/testUtils/steamBridgeOracle/helperRig.ts
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "ensureLaunchHelperReady takes the Play's connectivity reading as the plain boolean offline, so the unit the recorder drives is exactly what the Rust steambridge_helper_ensure op replaces; launchBridgeGameBody passes connectivity.offline and nothing else moved"
  - "advanceUntilSettled(promise, limitMs) jumps to the next pending timer rather than stepping by a fixed stepMs, which keeps recorded times exact; its second argument is a real-time runaway cap, not a step"
  - "The other-session guard reads process.platform, one env switch and node:fs existsSync directly, so the recorder pins platform to darwin, clears GAMELIB_STEAM_OTHER_SESSION_CHECK and fakes existsSync under /fixed/ only; a Linux CI run then records the same bytes as the recording machine"
  - "The pin resolver is the real createSteamApiPinResolver over the scripted host (isMac injected true), so steam_api_pin_resolve and its log line are recorded in every case; the pin arms themselves are 96-08's"
  - "The step result carries helpers (registry entry state) and handles (kills, unregisters) beyond the plan's { answer, frames, logs }, because the failed 480 entry staying registered and the full helper being stopped are part of the contract"

patterns-established:
  - "Record before port: helper/ready.rs in 96-12 replays this family; each case holds the answer, the decoded probe frames, the setup and notice frames (emits), the rust calls, the spawns and the virtual time"

requirements-completed: [STM-04]

duration: 40min
completed: 2026-12-10
---

# Phase 96 Plan 05: helper_ready golden family Summary

**The helper readiness machine (LISTEN wait, READY wait, bounded HEALTH/HELLO/WHOAMI probe, 480 identity fallback, setup frames) recorded as an 11-case `helper_ready` golden family from the real TypeScript at a new single seam, `ensureLaunchHelperReady`, driven over a scripted runner, a scripted `node:net` socket and exact virtual time.**

## Accomplishments

- `ensureLaunchHelperReady(steamGame, offline)` in `gameBridgeLaunch.ts` holds the wait notice, the `steamOfflineByChoice` read, the other-session guard and `ensureBridgeHelperReady`, in the order the launch always made them, with `finally { void waitNotice.end() }`. `launchBridgeGameBody` calls it with `connectivity.offline`. The four launch suites (`bridgeUserGameEnv`, `gameBridgeLaunchGate.settle`, `removeCopies`, `steamLaunchShimSchedule`) and `gamesModuleSurface` stay green. It is `@public`, so `find-deadcode` accepts it.
- `helperRig.ts` gained `createScriptedSocketFactory` and `answerWith` (the probe socket), a scripted bounded `run` on `createScriptedHelperRunner` (the other-session helper), and `advanceUntilSettled`. 96-03's `scrubHelperText`, `runChunkTimeline`, `normaliseHelperSpawn`, `captureHelperLogs` and `flushMicrotasks` are reused as they were (`flushMicrotasks` is now `@public` and used by `advanceUntilSettled`).
- The 11 recorded cases (all tagged `none`): `ready-on-first-probe` (ready at 250 ms), `fallback-identity-after-full-whoami-fails` (500 ms, full helper stopped, no setup frame), `not-inited-full-and-fallback` (exactly one `not-inited` frame, the failed 480 entry stays registered), `unreachable-no-listen` (1,500 ms, no `port`), `unreachable-health-never-answers` (six 250 ms polls, 3,000 ms), `hello-refused-is-unreachable` (WR-03 line, no fallback), `accessor-missing-is-steam-client-updated` (helper stopped, `fallbackAvailable: false`), `no-ready-within-20s-probes-anyway` (the timeout line, ready at 20,250 ms), `helper-exits-before-ready` (unreachable with the port, entry gone), `whoami-timeout-then-ready` (1,500 ms WHOAMI wait, ready at 2,000 ms), `non-numeric-appid` (no spawn, no Rust call, the rejection line).
- `HELPER_READY_FLOOR = 11` is in the test; the manifest was written by the recorder. `gate_tags.rs` `FAMILIES` is 16 and `steamBridgeInstallPortComplete.test.ts` has the `helper_ready` KEPT row with its family floor raised to 16.

## Task Commits

1. Task 1 (tracer): `bd31a2b21` - ensureLaunchHelperReady extracted, scripted socket and virtual-time helpers, `ready-on-first-probe`, FAMILIES 16, KEPT row
2. Task 2: `737063e54` - the other ten core arms

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] flushMicrotasks flagged by `pnpm find-deadcode`**
- **Found during:** Task 1 verification
- **Issue:** `flushMicrotasks` was exported by 96-03 with no external importer, so the knip ratchet reported it as a new finding once the rig changed; the two new record types exported from the rig were flagged the same way.
- **Fix:** tagged `flushMicrotasks` `@public` (it is the helper recorders' shared primitive and `advanceUntilSettled` now calls it), and kept `RecordedSocketFrame` and `RecordedSocketConnection` module-private.
- **Files modified:** src/backend/testUtils/steamBridgeOracle/helperRig.ts
- **Commit:** bd31a2b21

**2. [Rule 3 - Blocking] `jest.replaceProperty(process, 'platform', ...)` cannot restore**
- **Found during:** Task 1 first run
- **Issue:** jest's restore assigns to the read-only `process.platform` and throws.
- **Fix:** the recorder defines and restores the property with `Object.defineProperty` and the original descriptor.
- **Files modified:** src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
- **Commit:** bd31a2b21

**3. [Plan shape] `advanceUntilSettled(promise, stepMs)` became `advanceUntilSettled(promise, limitMs)`**
- A fixed step would quantise every recorded time to a multiple of the step; jumping to the next pending timer records the exact time. The second argument is a real-time cap that fails a hung case loudly. It returns `{ value, settledAtMs }`; the golden uses the harness's own `atMs`.

### Other notes

- No `REQUIREMENTS.md` is present in this worktree, so `requirements mark-complete` for STM-04 was not run.
- The `loginusers` offline read (`steamfiles_read_loginusers_offline_mode`) is answered by the harness from the seeded fake HOME and is never a recorded `rust` entry. No core arm reaches it; the offline arms are 96-08's.

## Known Stubs

None.

## Threat Flags

None. T-96-10 (secret in a golden) is mitigated twice: the socket fake spells the secret `<secret>` in every decoded HELLO arg, `scrubHelperText` does the same in the answer and logs, and the recorder asserts per case that neither the secret, its ASCII hex, the state dir nor the helper path appears in any recorded byte; no committed golden holds a bare 64-hex string. T-96-11 (the extraction) is a move with no reordering, and the launch suites ran green.

## Self-Check: PASSED

- `ensureLaunchHelperReady` exported in `gameBridgeLaunch.ts`: FOUND
- `const FAMILIES: [&str; 16]` in `gate_tags.rs`: FOUND
- `helper_ready/` holds 11 `helper_ready--*.json` plus `MANIFEST.json` (count 11, floor 11): FOUND
- commits `bd31a2b21` and `737063e54`: FOUND
- verify: oracle compare run, the launch suites, `gate_tags` (12 passed), `cargo fmt --check`, `pnpm codecheck`, `pnpm find-deadcode`, eslint and `prettier --check` over the TS files: all clean
