---
phase: 89-steam-library-state
plan: 15
subsystem: steam-library-state
tags: [typescript, sidecar, mirror, rev-guard, ipc-frames, boot-pull, delete-gate, survivor-schedule, steam]
status: complete

requires:
  - phase: 89-03
    provides: the steamLibraryTestHandle seed helper this plan reroutes through applyFrame
  - phase: 89-12
    provides: the steamLibraryChanged frame, steamlib_snapshot and the strict GameInfo schema
  - phase: 89-14
    provides: the polls apply state events in process, so the TS handler has no caller left
provides:
  - "mirror/SteamLibraryMirror.ts: SteamLibraryMirror (Map read surface, applyFrame, applySnapshot, applyReply, syncedAt, bridgeFailedHas, updateState, transitional set/delete/clear), registerSteamLibraryMirror, hydrateSteamLibraryMirror, STEAM_LIBRARY_PULL_BOUND_MS"
  - "mirror/oneWayFrames.ts: registerSteamAdoptionStateListener, registerSteamMacArchVerdictListener"
  - "sidecarInternal.ts frames steamLibraryChanged, steamAdoptionState, steamMacArchVerdict (caller 'shell') and the steamLibrarySnapshotReply schema"
  - "boot step steam-library-mirror (after rpc-server)"
  - "gates steamLibPortComplete.test.ts (SCANNED_FILES_FLOOR) and steamLibShimSchedule.test.ts (ten rows)"
affects: [89-16, 89-17, 89-18, 89-19, 89-20, 89-21, 90]

actuals:
  tokens: 42800
  tasks: 3
  commits: 3
plan_head_before: a09537e249173aea028e1fb82fd26ad8c3e33229
plan_head_after: 2ebf5d19999cc78a80191ee0f2e38946dfd28fdc

tech-stack:
  added: []
  patterns:
    - "a per-app versioned slot map (value + rev, removal tombstones, a floor raised by each whole picture) makes a frame and a shim reply that cross on stdin and stdout order-independent"
    - "a full frame and a snapshot are the whole picture at their rev: they replace what is older, drop what they do not list, and raise the floor under which nothing is accepted"
    - "the boot pull is raced against an unref'd 5 s timer cleared on settle, never rejects, and leaves the mirror empty for the next frame on timeout, error or a malformed answer"
    - "a test seeds the mirror only through applyFrame with a rising module-level rev, keyed by the id the test names so a partial entry with no app_name still lands"
    - "a retired oracle case stays in the case list with its golden file and manifest row (retiredCases asserts the file is committed); only the TS run is skipped"

key-files:
  created:
    - src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts
    - src/backend/storeManagers/steam/mirror/oneWayFrames.ts
    - src/backend/storeManagers/steam/mirror/__tests__/SteamLibraryMirror.test.ts
    - src/backend/storeManagers/steam/mirror/__tests__/oneWayFrames.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
  modified:
    - src/backend/storeManagers/steam/state.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/sidecar/handlers.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts
    - src/backend/sidecar/__tests__/testContainment.test.ts
    - src/backend/sidecar/__tests__/rustInvokeChannel.test.ts
    - src/backend/sidecar/__tests__/bootSourceShape.test.ts
    - src/backend/__tests__/diPhaseGates.test.ts
    - src/backend/testUtils/steamLibrarySeed.ts
    - src/backend/testUtils/steamLibOracle/harness.ts
    - src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibUpdates.oracle.test.ts
    - meta/gameInfoNarrowingBaseline.json
  deleted:
    - src/backend/sidecar/steamPollEventRegistration.ts
    - src/backend/sidecar/__tests__/steamPollEventRegistration.test.ts
    - src/backend/sidecar/__tests__/steamPollStateEventParity.test.ts
    - src/backend/__tests__/oracle/steamLibPollEvents.oracle.test.ts
    - src-tauri/crates/gamelib-steampoll/tests/fixtures/state-events.json

key-decisions:
  - "Revs are tracked per app id with tombstones, plus a floor per whole picture. A non-full frame or a reply applies when its rev is strictly newer than max(the app's rev, the floor); a full frame or snapshot applies an entry when its rev is not older than the entry's, drops every entry it does not list that is older, and is itself dropped whole when older than the floor. syncedAt, the bridge-failed set and the update states follow the same rule with their own revs"
  - "applyFrame takes an optional keyOf (default app_name): the seed helper keys a partial test entry by the id the test names, since 89-03's suites seed entries with no app_name"
  - "The boot pull is a step after rpc-server (and after steam-session-state, which builds the mirror), started and not awaited: a boot step is synchronous, and the reply to the pull comes back over the stream rpc-server starts, so an earlier step would wait out its own bound. The shell also sends a full frame on READY, so a late or lost pull costs nothing. The promise is kept in BootState.steamLibraryPulled for tests"
  - "steamAdoptionState and steamMacArchVerdict are strict, ack-less, caller 'shell'. A '32' verdict logs the known-fix entry line (title from the mirror, else the appId) and starts promptI386Recovery, whose rejection is caught and logged by name; a '64' verdict does nothing"
  - "steamLibPortComplete scans src, meta, src-tauri/src and src-tauri/crates (ts, tsx, rs) including __tests__, with whole-word matching and comment stripping, and exempts three files that name the identifiers by design (itself, the Phase 80 gate and tauriShellSource.test.ts, which pins the shell's absence of the same names). The floor is 3000 against a measured 3131, so the later deletions of 89-16 to 89-20 cannot trip it while a mis-rooted walk still does"
  - "steamLibShimSchedule adds two row shapes to the engineWine schedule's four: listener and survivor (an export, or a member of an exported interface). Discovery covers every export under mirror/ and every function holding a typed RUST_STEAMLIB_ call outside it, so 89-16 to 89-19 must add a row for each shim they create"

patterns-established:
  - "a plan that deletes a handler also deletes its oracle's TS recorder and retires every other case that drove it, keeping golden and manifest for the Rust replay"
  - "a floor on a count of files (registrations, scanned files) is lowered by one in the commit that deletes a file, with a dated comment line, as 87-36 and 87-53 did"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "libraryState.library is a read-only SteamLibraryMirror with the Map's read surface; a shell steamLibraryChanged frame lands in it through the one listener and SteamGame.getGameInfo() reads it synchronously"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/SteamLibraryMirror.test.ts#a shell frame lands in the mirror and SteamGame.getGameInfo() reads it back"
        status: pass
      - kind: command
        ref: "pnpm check:ipc-contract && pnpm codecheck"
        status: pass
    human_judgment: false
  - id: D2
    description: "A frame, a snapshot and a shim reply never regress an entry: an older one is dropped, a tombstone blocks a stale upsert, a full frame replaces what is older, and a reply and a frame crossing end on the newer in both orders"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "SteamLibraryMirror.test.ts#a frame and a reply crossing end on the newer one, in both orders; a tombstone blocks a stale upsert and a stale reply; a full frame replaces every entry whose rev is older; a snapshot is the whole picture at its rev"
        status: pass
    human_judgment: false
  - id: D3
    description: "The boot pull is bounded: against a host that never answers it settles at the 5 s bound with an empty mirror and one logged line, its timer cleared; an error or a malformed answer also starts empty"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "SteamLibraryMirror.test.ts#settles within the bound against a host that never answers, starts empty and logs once; clears its timer when the answer comes first; starts empty on an error; starts empty when the answer is not a snapshot"
        status: pass
      - kind: unit
        ref: "SteamLibraryMirror.test.ts#the steam-library-mirror boot step is listed after rpc-server and steam-session-state, and after host-services"
        status: pass
    human_judgment: false
  - id: D4
    description: "steamAdoptionState and steamMacArchVerdict are strict ack-less shell frames whose listeners do what the handler's arms did and ignore a malformed frame"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/oneWayFrames.test.ts"
        status: pass
      - kind: unit
        ref: "src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts (accept and reject cases for the three frames, seventeen channels, caller 'shell')"
        status: pass
    human_judgment: false
  - id: D5
    description: "The Phase 80 handler, its registration, schema, caller, suites, poll-events oracle and fixture are deleted and cannot return; the survivors are scheduled with the phase that deletes each"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibPortComplete.test.ts and src/backend/__tests__/steamLibShimSchedule.test.ts"
        status: pass
      - kind: command
        ref: "pnpm lint (production: PASS, tests: PASS)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The oracle cases that drove the deleted handler are retired with their goldens kept, and the Rust replay still compares them"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts and steamLibUpdates.oracle.test.ts (retired ids equal the cases that use the handler)"
        status: pass
    human_judgment: false

duration: 60 min
completed: 2026-11-29
---

# Phase 89 Plan 15: The Steam library as a read-only mirror, and the Phase 80 handler deleted Summary

**The sidecar now reads the Steam library only as Rust's answer: a rev-guarded `SteamLibraryMirror` fed by `steamLibraryChanged` frames, a 5 s bounded boot pull and shim replies, with the two ack-less adoption and arch frames on their own listeners, and the Phase 80 `steamPollStateEvent` handler, its ack plumbing and its oracle gone behind two new gates.**

## Performance

- **Duration:** about 60 min (the start time was not captured at the start of the run; the three commits are at 16:58, 17:02 and 17:23 by the machine clock)
- **Tasks:** 3 (a tracer and two auto tasks), 3 commits
- **Files:** 6 created, 14 modified, 5 deleted

## Accomplishments

- **The mirror.** `SteamLibraryMirror` has the Map's read surface over a per-app versioned slot map, so `SteamGame.getGameInfo()` and every other sync reader are unchanged. `applyFrame`, `applySnapshot` and `applyReply` drop anything not newer than what the app (or the last whole picture) holds. Removals leave tombstones; a full frame or snapshot raises a floor, so a stale reply for an app the picture did not list is dropped too. `syncedAt`, `bridgeFailedHas` and `updateState` read what rides with the entries. `set`, `delete` and `clear` survive as documented intra-phase writers for 89-16, 89-17 and 89-19, which 89-20 removes.
- **Frames and listeners.** `steamLibraryChanged` (strict, arrays bounded at 20000, the strict Steam GameInfo schema for each upsert), `steamAdoptionState` and `steamMacArchVerdict`, all caller `'shell'`, each re-parsed in its listener and dropped when malformed. The adoption listener clears and unwatches on `adopted`, else notes the signed-in reading; the verdict listener logs the known-fix line and starts `promptI386Recovery` on `'32'`.
- **The boot pull.** `hydrateSteamLibraryMirror` races one `steamlib_snapshot` call against an unref'd 5 s timer that is cleared on settle; timeout, error and a malformed answer each leave the mirror empty and log one line, the kind only. The `steam-library-mirror` boot step starts it after `rpc-server`.
- **The deletion.** `steamPollEventRegistration.ts`, `registerSteamPollEventFlows`, the `steamPollStateEvent` schema, args, caller and type, both handler suites, the poll-events TS oracle, `state-events.json`, the baseline rows and the containment references are gone. Four oracle cases that drove the handler (`persist--handler-path-does-not-strip` and three `updates--update-done-*`) are retired with goldens and manifest rows kept for the Rust replay.
- **Two gates.** `steamLibPortComplete.test.ts` (five deleted paths, seven whole-word forbidden identifiers, comment-stripped scan over `src`, `meta`, `src-tauri/src` and `src-tauri/crates`, a file floor) and `steamLibShimSchedule.test.ts` (ten rows: the mirror, two listeners, three join tables, four D-30 poll controls; discovery in both directions; planted-fixture tests for every detector).

## Task Commits

1. **Task 1 (tracer): one shell `steamLibraryChanged` frame through the listener into the mirror, read by `SteamGame.getGameInfo()`** - `a3a347a94` (feat). Tracer gate: `<verify>` re-run green (contract check, mirror, schema and seed suites, codecheck, prettier) and the wider Steam and testUtils jest run showed only the two failures under Deferred.
2. **Task 2: the bounded boot pull and the two one-way frame listeners** - `1216e5448` (feat)
3. **Task 3: delete the handler and its registration, retire the poll-events oracle, add the two gates** - `2ebf5d199` (feat)

**Plan metadata:** the docs commit that follows this file.

## Decisions Made

See `key-decisions` above. The ones a later plan leans on: the rev rule (89-16 to 89-19 pass the reply's `rev` to `applyReply` and need no ordering code of their own), the shim-discovery rule of the schedule (every typed `RUST_STEAMLIB_` call outside `mirror/` needs a row), and the retired-case pattern (89-16 to 89-19 retire cases the same way).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The boot step is after `rpc-server` and is started, not awaited**
- **Found during:** Task 2
- **Issue:** the plan places the step "after `host-services`" and has it await the pull. A boot step's `run` is synchronous (`for (const step of steps) step.run(...)`), and the reply to the pull is read from stdin, which `rpc-server` starts reading; a step before it would sit out its own 5 s bound on every boot.
- **Fix:** `'steam-library-mirror'` sits after `'protocol-url-handler'` (so after `host-services`, `steam-session-state`, `register-handlers` and `rpc-server`, and before `steamcm-configure`). It starts `hydrateSteamLibraryMirror` and keeps the promise in `BootState.steamLibraryPulled`, as `steamCmConfigured` does. The shell sends a full frame on READY, so an unawaited pull costs nothing.
- **Files modified:** `bootstrap.ts`, `SteamLibraryMirror.test.ts`
- **Commit:** `1216e5448`

**2. [Rule 3 - Blocking] `applyFrame` takes an optional `keyOf`**
- **Found during:** Task 1
- **Issue:** 89-03's suites seed partial entries (`{ title }`) with no `app_name`, but a frame keys an entry by `app_name`; the seed helper's `set(appId, entry)` would key them all under `undefined`.
- **Fix:** `applyFrame(frame, keyOf = (g) => g.app_name)`; the helper passes `() => appId`.
- **Files modified:** `SteamLibraryMirror.ts`, `steamLibrarySeed.ts`
- **Commit:** `a3a347a94`

**3. [Rule 1 - Bug] Three counts and one frame census pinned the old tree**
- **Found during:** Tasks 2 and 3 (wider jest runs)
- **Issue:** `rustInvokeChannel.test.ts` counts the `rustInvoke` frames a booted sidecar writes and saw the boot's new `steamlib_snapshot` pull; `bootSourceShape.test.ts` (registrations >= 23) and `diPhaseGates.test.ts` (>= 22) floor the number of `*Registration.ts` files, one of which this plan deletes.
- **Fix:** the first test leaves the boot pull out of its count (`isBootPull`); the two floors drop by one with a dated comment line, the pattern 87-36 and 87-53 set.
- **Files modified:** `rustInvokeChannel.test.ts`, `bootSourceShape.test.ts`, `diPhaseGates.test.ts`
- **Commits:** `1216e5448`, `2ebf5d199`

**4. [Rule 3 - Blocking] A second oracle drove the handler**
- **Found during:** Task 3
- **Issue:** the plan names `persist--handler-path-does-not-strip`; `steamLibUpdates.oracle.test.ts` also imported `registerSteamPollEventFlows` for its three `update-done-*` cases, which would not compile or run.
- **Fix:** retired through `retiredCases` the same way, with a test that the retired ids equal exactly the cases using the `updateDone` op.
- **Files modified:** `steamLibUpdates.oracle.test.ts`
- **Commit:** `2ebf5d199`

**5. [Rule 3 - Blocking] The gate exempts a third file, and the acceptance grep finds it**
- **Found during:** Task 3
- **Issue:** `tauriShellSource.test.ts` (89-14, T-89-22) lists `'steamPollStateEvent'`, `'AckReply'`, `'ACK_TIMEOUT_MS'` and `'STATE_EVENT_INVOKE_BOUND'` as strings it searches the shell source for. A scan that includes it, as the plan wants for `__tests__` code, would fail on its own pin. The acceptance grep (`git grep steamPollStateEvent -- src meta src-tauri/src`) therefore finds that file besides the two gate files.
- **Fix:** it is in the gate's `EXEMPT` list with the reason, and a test asserts every exempt file exists.
- **Commit:** `2ebf5d199`

**6. [Rule 3 - Blocking] Knip ratchet findings the deletion caused**
- **Found during:** Task 3 (`pnpm find-deadcode`, which CI and pre-push run)
- **Issue:** `GOLDEN_ROOT` in the oracle harness was exported only for the deleted poll-events oracle, and `SteamLibraryUpdateChange` was exported with no importer.
- **Fix:** both are no longer exported.
- **Commit:** `2ebf5d199`

**7. [Rule 2 - Missing critical] The i386 prompt's rejection is caught**
- **Found during:** Task 2
- **Issue:** the handler's `void promptI386Recovery(...)` left a rejection unhandled; as a bare listener the same would be an unhandled rejection in the sidecar.
- **Fix:** `.catch` logs a warning with the appId and the error name only.
- **Commit:** `1216e5448`

**8. [Plan wording] The file floor is 3000, not the measured count**
- The walk read 3131 files after the deletions; the floor is set under it so the TS 89-16 to 89-20 delete cannot trip it. A mis-rooted walk reads none and still fails.

**Total deviations:** 8 (3 blocking fixes in the plan's own shapes, 1 bug in a census test, 2 gate-test adjustments, 1 missing-critical, 1 wording). **Impact:** none on the plan's contract; every must-have truth holds.

## Issues Encountered

None that stopped work. See Deferred Issues.

## Deferred Issues

Logged in `.planning/phases/89-steam-library-state/deferred-items.md`: `valveClient.test.ts` "rejects a symlink entry" (host `unzip` refuses the fixture first), `meta/__tests__/rustTestWorkflow.test.ts` ("rejects a workflow whose step is conditional"), and the knip finding `transport.RustSteamLibChannel` that 89-12 left unimported (it fails `pnpm find-deadcode` at HEAD). Already known and unchanged: `iconGeometry.oracle.test.ts`, `humbleFixtureRedaction.test.ts`.

## Known Stubs

None. The transitional `set`, `delete` and `clear` on the mirror are documented intra-phase writers, not stubs, and 89-20 removes them.

## Threat Flags

None. The new channels are the three shell-originated frames in the plan's threat register (T-89-25 to T-89-28): each is in the `sidecarInternal` caller map as `'shell'`, strict, bounded and re-validated in its listener.

## Self-Check: PASSED

- Created files found: `SteamLibraryMirror.ts`, `oneWayFrames.ts`, both mirror tests, `steamLibPortComplete.test.ts`, `steamLibShimSchedule.test.ts`.
- Deleted paths gone: `steamPollEventRegistration.ts`, `steamLibPollEvents.oracle.test.ts`, `state-events.json`.
- Commits `a3a347a94`, `1216e5448` and `2ebf5d199` are ancestors of HEAD.
- Acceptance: `SteamLibraryMirror.ts` exports `SteamLibraryMirror` and `registerSteamLibraryMirror`; `sidecarInternal.ts` names `steamLibraryChanged` with caller `'shell'`; the crossing test passes in both orders; `bootstrap.ts` lists `'steam-library-mirror'` after `'host-services'`; the never-answering-host test settles within the 5 s of fake time with an empty mirror; `oneWayFrames.ts` exports both register functions; the handler, both suites and `state-events.json` are gone; the schedule holds the ten rows with their `deletedBy`.
- Plan-level verification: `pnpm check:ipc-contract`, `pnpm codecheck`, `pnpm lint` (production PASS, tests PASS), scoped `npx prettier --check` over every formatted path written, and jest over `src/backend/storeManagers/steam`, `src/backend/sidecar`, `src/backend/__tests__` (including both gates and every oracle), `src/common` and `meta` pass except the unrelated failures listed under Deferred Issues.
