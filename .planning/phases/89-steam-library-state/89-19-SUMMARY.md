---
phase: 89-steam-library-state
plan: 19
subsystem: steam-library-state
tags: [typescript, sidecar, shims, update-state, mac-arch, delete-gate, steam]
status: complete

requires:
  - phase: 89-10
    provides: the owner's update-state cache (updates.rs decide, per-boot cache, update_needs_pics, TTL 600_000)
  - phase: 89-11
    provides: mac_arch.rs (mac_arch_check_needed, apply_mac_arch_verdict, seed_known_fix) and the steamMacArchVerdict frame
  - phase: 89-12
    provides: the steamlib_update_* and steamlib_mac_arch channels
  - phase: 89-15
    provides: the mirror (updateState reader) and the steamMacArchVerdict listener that starts the i386 prompt
  - phase: 89-18
    provides: the shim pattern, steamLibShimFake and the schedule's apply-shim and push-shim shapes
provides:
  - "mirror/updateShims.ts: steamlibUpdateObserve, steamlibUpdateInvalidate, steamlibUpdateSetEstimate (apply-shims over callAndApplyUpdate, one applyUpdateReply on the mirror) and steamlibUpdateNeedsPics (a read, no apply)"
  - "SteamLibraryMirror.applyUpdateReply: the update state is versioned per app, so a frame crossing a reply cannot undo it"
  - "mirror/libraryShims.ts: steamlibMacArch (check answers a boolean; verdict and seedKnownFix apply the { rev, entry } reply)"
  - "detectSteamUpdates keeps classify, the one batched anonymous PICS call with its timeout and the Steam probe; it asks the owner which apps need PICS and sends one observation per app per pass; getLastKnownSteamUpdateState reads mirror.updateState"
  - "createSteamUpdateStateCache and steamInstallRuntime.updateStates, macArchCheckNeeded and applyMacArchVerdict are deleted"
  - "steamLibPortComplete: the repo-wide rule that no non-test file under src/ writes steamLibraryStore, steamSyncStore or the mirror's transitional writers"
affects: [89-20, 89-21, 90]

actuals:
  tokens: 16000
  tasks: 3
  commits: 3
plan_head_before: 6a69cf0716137d84d6b04b874a3318cd59569f48
plan_head_after: 0cd622142295e25238b575d0f0317bd294ccfcb9

tech-stack:
  added: []
  patterns:
    - "an owner-held cache the TS used to consult is consulted through a read shim (steamlibUpdateNeedsPics) before the one batched I/O call, so the TTL reuse stays the owner's decision"
    - "a channel whose ops answer two shapes (check: { needed }, the rest: { rev, entry }) goes through one helper that returns a discriminated answer and applies only the entry reply"
    - "a seam that a converted writer used to feed (the metadata store) is scripted on the owner double in the routing suite, so the suite still proves routing end to end"

key-files:
  created:
    - src/backend/storeManagers/steam/mirror/updateShims.ts
    - src/backend/storeManagers/steam/mirror/__tests__/updateShims.test.ts
  modified:
    - src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts
    - src/backend/storeManagers/steam/mirror/libraryShims.ts
    - src/backend/storeManagers/steam/updateDetection.ts
    - src/backend/storeManagers/steam/steamInstallRuntime.ts
    - src/backend/storeManagers/steam/updateBridge.ts
    - src/backend/storeManagers/steam/updateNative.ts
    - src/backend/storeManagers/steam/autoUpdateAttempts.ts
    - src/backend/storeManagers/steam/depotRust/updateEstimate.ts
    - src/backend/storeManagers/steam/library/macArch.ts
    - src/backend/storeManagers/steam/macArchKnownFix.ts
    - src/backend/storeManagers/steam/gameEligibility.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/testUtils/steamLibrarySeed.ts
    - src/backend/testUtils/steamLibOracle/harness.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
  deleted:
    - src/backend/__tests__/oracle/steamLibUpdates.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibMacArch.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts

key-decisions:
  - "D-31 held: SteamUpdateInfo.tsx and every renderer file are unchanged; getSteamUpdateInfo still answers on demand, now from mirror.updateState, and no badge push was added (D-18)"
  - "steamlibUpdateNeedsPics is a shim the plan did not name: without it the TS would ask PICS about every app on every pass, because the TTL cache it used to consult is the owner's now (89-10 recorded this as owed to this plan)"
  - "invalidateSteamUpdateState and recordSteamUpdateEstimate stay as thin wrappers in updateDetection.ts that catch and log a rejection: both run after the work is done (a committed update, a computed estimate) and a failure must not fail it"
  - "verifyMacArchGroundTruth never rejects (its callers are fire and forget); the seed is awaited by ensurePlatformsCaptured so the routing reads the seed"

patterns-established:
  - "a test double's default { rev, entry: null } reply REMOVES the entry from the mirror: a suite whose code path now sends such an op scripts the channel to answer the entry it holds (games.test, library.macArch.test)"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "A detection pass sends one steamlibUpdateObserve per app and getLastKnownSteamUpdateState returns the reply's state as soon as the pass resolves; the owner names which apps the one batched PICS call carries; a PICS answer, timeout, failure and missing client reach the owner as answer, timeout, failed and failed"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/updateDetection.test.ts and updateDetection.exit.test.ts"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/updateShims.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Invalidation and the size estimate are shims whose reply is applied to the mirror before they resolve; a rejection is swallowed by the two wrappers and applies nothing"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "updateDetection.test.ts (invalidate and the estimate), depotRust/__tests__/updateEstimate.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "verifyMacArchGroundTruth is check, probe, verdict, never prompts and never writes the stores; the seed sends saysMac32 and the verified-disagreement warning stays TS and sends nothing; the routing reads what the owner stored"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "library.macArch.test.ts, macArchKnownFix.test.ts, macArchKnownFixRouting.test.ts, pollsRustBranch.acf.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "Each update shim and steamlibMacArch is a steamLibShimSchedule row deletedBy 90 in its shape; no non-test file under src/ writes the Steam library or its stores; the three oracles stay deleted and their golden slices stay"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibShimSchedule.test.ts and steamLibPortComplete.test.ts"
        status: pass
    human_judgment: false
  - id: D5
    description: "The update badge, the Mac arch routing and the single i386 prompt in a live app"
    requirement: STM-01
    verification: []
    human_judgment: true
    rationale: "A11 and D-14: no live run in Phase 89; the live gate for the update badge (refresh-during-install, update-badge) belongs to the Phase 90 gate, and the i386 prompt's single appearance is pinned here only by the unit tests that the verify path never prompts and the listener does"

duration: approx. 2 h (start time not captured, estimated from the session)
completed: 2026-11-29
---

# Phase 89 Plan 19: The update cache and the Mac arch writers behind shims Summary

**The update-state cache and the Mac arch verdict are the Rust owner's: `detectSteamUpdates` keeps only the ACF read, the one batched PICS call and the Steam probe and sends one observation per app, the badge's pull reads `mirror.updateState`, and `verifyMacArchGroundTruth` is check, probe, verdict with the i386 prompt left to the verdict frame's listener. After this plan no non-test file writes owner state, and `steamLibPortComplete` enforces it repo-wide.**

## Accomplishments

- **Update shims (`mirror/updateShims.ts`).** `steamlibUpdateObserve`, `steamlibUpdateInvalidate` and `steamlibUpdateSetEstimate` go through `callAndApplyUpdate` (one request, one `applyUpdateReply` on the mirror, strict reply schema from `sidecarInternal`); `steamlibUpdateNeedsPics` is a read. `SteamLibraryMirror.applyUpdateReply` writes the per-app versioned slot, so a `steamLibraryChanged` frame that crosses a reply on the pipe cannot undo it.
- **Detection pass.** `detectSteamUpdates` classifies, probes Steam once, asks the owner which candidates need PICS (concurrently), makes the one batched anonymous call with its 20 s bound and sends one observation per app, awaited in turn so each decision starts from its own last observation. The PICS outcome rides the observation (`notAsked`, `answer` with the branches, `timeout`, `failed`). `createSteamUpdateStateCache` and `updateStates` are gone; `getLastKnownSteamUpdateState` reads the mirror.
- **Mac arch.** `steamlibMacArch(deps, appId, op)` (`check` answers `{ needed }`, `verdict` and `seedKnownFix` answer `{ rev, entry }`). `macArchCheckNeeded` and `applyMacArchVerdict` are deleted; `seedMacArchFromKnownFix` is async, computes `knownFixSaysMac32`, keeps the one log-only branch and sends the rest; `ensurePlatformsCaptured` awaits it.
- **Delete gate.** The updates, mac_arch and write_sites TS oracles are deleted (golden slices kept); `steamLibPortComplete` gains the three oracles, three forbidden names, the Mac arch and update modules in the converted-file list and the repo-wide write rule with planted fixtures.

## Task Commits

1. **Task 1 (tracer): the update-state cache behind shims** - `7103731a8`. The tracer's own `<verify>` (codecheck, the two named suites, the `updateStates` grep, prettier) passed before expansion; the grep found no remaining name.
2. **Task 2: the Mac arch writers to shims** - `4f161bc43`.
3. **Task 3: the suites, the retired oracles and the repo-wide write ban** - `0cd622142`.

## Verification

- `pnpm exec jest src/backend/storeManagers/steam/__tests__ src/backend/sidecar/__tests__ src/backend/__tests__/oracle src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts`: 233 suites, 6326 passed, 1 skipped.
- `pnpm exec jest src/backend/storeManagers/steam src/backend/sidecar src/backend/__tests__` (wider): the only failures are the known ones in `deferred-items.md` (valveClient symlink, humbleFixtureRedaction).
- `pnpm codecheck` clean; `pnpm lint` 0 errors, `production: PASS | tests: PASS`; `pnpm find-deadcode` PASS (308 baselined); prettier clean on every touched path and on `steam/__tests__/`.
- Acceptance greps: no non-test backend file names `updateStates` or `createSteamUpdateStateCache` (0); macArch.ts and macArchKnownFix.ts hold no library or store write (0); `macArchCheckNeeded` and `applyMacArchVerdict` appear only in the exempt Rust replay; no renderer file is in the diff.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] `steamlibUpdateNeedsPics` shim**
- **Found during:** Task 1
- **Issue:** the plan names three update shims, but the owner holds the TTL cache the TS consulted before its batched PICS call (89-10 deviation 4, "no caller until 89-19"). Without a call to `steamlib_update_needs_pics` every pass would ask PICS about every bridge app, a behaviour regression.
- **Fix:** added the shim (push-shim shape: one request, no apply) and its schedule row, deletedBy 90.
- **Files modified:** mirror/updateShims.ts, steamLibShimSchedule.test.ts
- **Commit:** 7103731a8

**2. [Rule 3 - Blocking] Oracles deleted in Tasks 1 and 2, not Task 3**
- **Found during:** Tasks 1 and 2
- **Issue:** each task's `<verify>` runs `pnpm codecheck`, and the updates and mac_arch oracles import the deleted names; the write_sites oracle drove the old sync seed and would fail at runtime.
- **Fix:** deleted each oracle in the task that broke it; Task 3's gate lists all three.
- **Commits:** 7103731a8, 4f161bc43

**3. [Rule 3 - Blocking] The suites that drove the converted code were rewritten in Tasks 1 and 2**
- **Issue:** the same codecheck and a green tree per commit.
- **Fix:** updateDetection, updateDetection.exit, autoUpdateAttempts, updateInfo, updateEstimate (Task 1); macArchKnownFix, library.macArch, pollsRustBranch.acf, macArchKnownFixRouting, updateDispatch and a Mac arch script in games.test (Task 2).

**4. [Rule 1 - Bug] The test double's default reply removed entries**
- **Found during:** Task 2
- **Issue:** `games.test.ts` broke because the shim fake's default `{ rev, entry: null }` for the now-sent `steamlib_mac_arch` seed removed the game from the mirror (a null entry means the owner holds none). A real owner answers the entry it holds.
- **Fix:** scripted `steamlib_mac_arch` in games.test.ts (check: not needed; seed: the held entry); same in library.macArch.test.ts.

**5. [Rule 3 - Blocking] `engineWineShimSchedule.test.ts` and the oracle harness exports**
- **Issue:** macArch.ts no longer imports `launchrust/knownFixes` (the owner sends the detected-fix report), so `KNOWN_FIX_SHIM_IMPORTERS` listed an importer that no longer exists; deleting the last oracles left four harness exports dead for the knip ratchet (and a type nobody used).
- **Fix:** dropped the importer; unexported `plain`, `steamLibGoldenMode`, `OraclePlatform` and deleted the unused `GateTag`.
- **Commits:** 4f161bc43, 0cd622142

**Total deviations:** 5 auto-fixed (1 missing critical, 3 blocking, 1 bug). **Impact:** no plan truth changed; Tasks 1 and 2 carry test work the plan placed in Task 3, and Task 3 is the gate and the lint and knip ratchets.

## Authentication Gates

None.

## Issues Encountered

- `pnpm lint` takes over three minutes and was run in the background; no error.
- **Hazard recorded, not fixed (outside this plan):** `seedMacArchFromKnownFix` and `verifyMacArchGroundTruth` read `steamMetadataStore` in the TS (the hint's `existing`, the verified override) while Rust now writes the verdict and the seed into the same file's keys. If the TS store caches in memory rather than re-reading the file, a Rust write is not visible to those reads until 89-20 moves the last TS store readers to the mirror. The routing suite scripts the owner's metadata write to prove the routing; it cannot prove the cross-process read. 89-20 owns this, and it belongs to the no-live-run window A11.

## Known Stubs

None.

## Threat Flags

None. T-89-34 (a double i386 prompt) is mitigated: `verifyMacArchGroundTruth` has no prompt and no dialog (asserted: `dialog.showMessageBox` never called, no report, no store write), and only the `steamMacArchVerdict` listener calls `promptI386Recovery`.

## Next Phase Readiness

Ready for 89-20 (the last TS store readers move to the mirror, the transitional `set`/`delete`/`clear` and the two store constructions go, A11 closes). The repo-wide gate already allows the construction and fails on any write.

## Self-Check: PASSED

Created files exist (updateShims.ts and its test), the three oracle files are gone, and the three task commits (`7103731a8`, `4f161bc43`, `0cd622142`) are ancestors of HEAD.
