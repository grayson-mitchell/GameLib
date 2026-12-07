---
phase: 90-steam-services-and-typescript-depot-path
plan: 17
subsystem: steam
tags: [typescript, steam, sidecar-boot, session-shim, di, oracle-retirement]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-16 the session shim layer (SteamSessionShim, steamsvc shims, anonymous PICS source); 90-15 the sign-in frame listener and the native sign-in, redeem and client-setup channels; 90-14 Rust configure, wrap restore and orphaned-token cleanup
provides:
  - ManagerDeps.steamUser and BootServices.steamUser are the SteamSessionShim; anonymousClient is the anonymous PICS source; tokenStore and steamSession.signIn are gone
  - a sidecar boot with no Steam token, configure, restore, orphan-cleanup or sign-in state (four steps and the host configure gate deleted)
  - the signedOut sign-in frame also drops the shim's TS-held leases (P-10)
  - clientReadyReply.ts, the narrow reply parser behind steamsvcEnsureClientReady for the two install paths
  - nine TS session modules (and steamCmConfigGate, testTokenStore) deleted with their tests; seven oracle families retired
affects: [90-18, 90-19]

status: complete
commits: 1
plan_head_before: 99c3897bf1ea4c653226dbd936e410936f10cae2
plan_head_after: b6ab6264ee8dbd79fbf18e2f1fa60a6a04ebf0d6
actuals:
  tokens: 10800
  tasks: 3
  commits: 1

tech-stack:
  added: []
  patterns:
    - "A retired oracle family is reduced to its committed case ids, the floor and the manifest check; the case table and runner are restored from git when a golden is re-recorded"
    - "A schedule survivor drops wiredIn for usedBy in the plan that wires it; usedBy for a non-member export is exact and includes testUtils files that name it"

key-files:
  created:
    - src/backend/storeManagers/steam/clientReadyReply.ts
    - src/backend/testUtils/__tests__/testSteamUser.test.ts
  modified:
    - src/backend/services/types.ts
    - src/backend/services/managerDeps.ts
    - src/backend/storeManagers/index.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/storeManagers/steam/session/signInFrames.ts
    - src/backend/storeManagers/steam/session/anonPics.ts
    - src/backend/storeManagers/steam/gameInstall.ts
    - src/backend/storeManagers/steam/gameInstallDepot.ts
    - src/backend/testUtils/testSteamUser.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamAuthSessionPolicy.test.ts
  deleted:
    - src/backend/storeManagers/steam/user.ts
    - src/backend/storeManagers/steam/userSignIn.ts
    - src/backend/storeManagers/steam/userSignInState.ts
    - src/backend/storeManagers/steam/userRedeem.ts
    - src/backend/storeManagers/steam/rustSession.ts
    - src/backend/storeManagers/steam/logonVerdict.ts
    - src/backend/storeManagers/steam/anonymousClient.ts
    - src/backend/storeManagers/steam/clientSetup.ts
    - src/backend/sidecar/steamCmConfigGate.ts
    - src/backend/testUtils/testTokenStore.ts

key-decisions:
  - "SteamUserSlice gains dropLeases so the sign-in frame listener takes SteamUserSliceDeps<'dropLeases'>, the repo's existing slice pattern, instead of a bespoke Pick of the shim"
  - "steamsvcEnsureClientReady answers Promise<unknown>, so the two install paths narrow it through readClientReady: a rejection or a reply without a boolean ready becomes a refusal carrying an error (an install error, never a silent deferral to a setup prompt Rust did not send); ready:true needs no status word"
  - "The Refresh oracle family is retired here, a plan ahead of 90-18, because the shim sends one steamsvc_session_acquire where the goldens record the token read, steamcm_session_acquire and steamcm_licenses; the TS run can no longer reproduce them"
  - "Retired oracle files keep only the case ids, the floor and the manifest/floor guards (the case table and runner are dropped), so no deleted module is imported and the goldens stay in step for the Rust replays"
  - "The shim rows steamsvcNoteAuthTrigger, steamsvcNoteRefreshTrigger and steamsvcRefresh stay unwired: each row's why names 90-18 as the plan that wires them, and 90-17's own plan wires only steamsvcEnsureClientReady"

patterns-established:
  - "The sidecar holds no Steam session policy: no token slot, no configure gate, no sign-in state; a sign-out only forgets TS leases"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC2 / D-10: ManagerDeps.steamUser and BootServices.steamUser are the SteamSessionShim, the steam-user boot step builds createSteamSessionShim, anonymousClient is createAnonymousPicsSource, tokenStore and steamSession.signIn are removed"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "pnpm codecheck; grep -c 'steamUser: SteamSessionShim' src/backend/services/types.ts (1)"
        status: pass
      - kind: unit
        ref: "src/backend/testUtils/__tests__/testSteamUser.test.ts (an acquire is one steamsvc_session_acquire and getDepotClient reads the lease); depot.cmPlan.test.ts, depot.test.ts, sessionShim.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "SC2 (boot): the four steps steam-token-store, steamcm-configure, mac-steam-online-restore and orphaned-token-cleanup are gone, the host-services gate is removed, secret-stores keeps only the Humble arm and both receipt lines"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "sidecar/__tests__/bootstrap.steamcm.test.ts (steps absent, source has no gate or retired channel), bootSourceShape.test.ts, bootstrap.test.ts (38 fields, no token slot, legacy refreshToken untouched), devSecretVault.test.ts (both receipt lines)"
        status: pass
      - kind: command
        ref: "! git grep -nE \"name: '(steam-token-store|steamcm-configure|mac-steam-online-restore|orphaned-token-cleanup)'\" -- src/backend/sidecar/bootstrap.ts; grep -c 'secret stores: ' bootstrap.ts (2, as at HEAD)"
        status: pass
    human_judgment: false
  - id: D3
    description: "P-10 / T-90-54: a signedOut frame drops the shim's TS-held leases before the sign-out is noted; a signedIn, verdict or malformed frame leaves them held"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "storeManagers/steam/session/__tests__/signInFrames.test.ts (signedOut drops once, in order; the other frames and every malformed frame do not)"
        status: pass
    human_judgment: false
  - id: D4
    description: "gameInstall.ts and gameInstallDepot.ts call steamsvcEnsureClientReady; the Humble files and signInProbe/pass.ts type their dependency as Pick<SteamSessionShim, ...>"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamServicesShimSchedule.test.ts (steamsvcEnsureClientReady usedBy exactly the two files); games.test.ts, macArchKnownFixRouting, removeCopies and staleQueueHeadCancel over the repointed seam"
        status: pass
    human_judgment: false
  - id: D5
    description: "SC3 / D-08 / D-22: user, userSignIn, userSignInState, userRedeem, rustSession, logonVerdict, anonymousClient, clientSetup and steamCmConfigGate are deleted with their tests; oracle families session, signout, signin_qr, signin_credentials, probe, client_setup (and refresh) are retired with their goldens and MANIFEST files unchanged"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "for f in user userSignIn userSignInState userRedeem rustSession logonVerdict anonymousClient clientSetup; do test ! -e src/backend/storeManagers/steam/$f.ts; done && test ! -e src/backend/sidecar/steamCmConfigGate.ts"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvc{Session,Signout,SignInQr,SignInCredentials,Probe,ClientSetup,Refresh}.oracle.test.ts (retired, compare mode asserts every golden exists and the manifest agrees)"
        status: pass
      - kind: command
        ref: "git diff PLAN_HEAD_BEFORE..HEAD --stat -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden (no change)"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 17: The sidecar on the session shim, the TS session services deleted Summary

**The sidecar no longer holds any Steam session policy: `steamUser` is the lease-table shim, the token slot, configure gate and sign-in state are gone, and nine TS session modules (about 12,000 lines with their tests) are deleted.**

## Performance

- **Duration:** 23 min
- **Started:** 2026-12-02T09:33:13Z
- **Completed:** 2026-12-02T09:56:29Z
- **Tasks:** 3
- **Files:** 79 changed in one code commit (738 insertions, 11,978 deletions)

## Accomplishments

- DI retyped: `ManagerDeps.steamUser` and `BootServices.steamUser` are `SteamSessionShim` (the slot name stays, P-01); `SteamUserSlice` is a `Pick` of six shim members plus `dropLeases`; `anonymousClient` is `Pick<AnonymousPicsSource, 'get'>`; `tokenStore` is removed from `ManagerDeps`, `BootServices`, `managerDepsFromServices` and `createStoreManagers`; `steamSession.signIn` is removed.
- Boot shrunk: `steam-token-store`, `steamcm-configure`, `mac-steam-online-restore` and `orphaned-token-cleanup` deleted together with `configureSteamCm`, `restoreOwedMacSteamOnlineAtBoot`, `state.steamCmGate` and `state.steamCmConfigured`; `host-services` passes `rpc.requestRustInvoke` straight through; `secret-stores` keeps the Humble arm and both `[bootstrap] secret stores:` receipt lines; `steam-user` builds `createSteamSessionShim({ stores, rustInvoke })`; `steam-anonymous-client` builds `createAnonymousPicsSource`.
- `signInFrames.ts`: a `signedOut` frame calls `steamUser.dropLeases()` before `noteSignedOut` (P-10); tested in order and for the frames that must not drop.
- Install paths: `gameInstall.ts` and `gameInstallDepot.ts` call `steamsvcEnsureClientReady(deps, appId)` through `readClientReady`.
- Deleted: `user`, `userSignIn`, `userSignInState`, `userRedeem`, `rustSession`, `logonVerdict`, `anonymousClient`, `clientSetup`, `sidecar/steamCmConfigGate`, `testUtils/testTokenStore` and the tests that exercised only them (`user.test`, `user.rustEngine.test`, `userSignIn.rustEngine.test`, `userRedeem.rustEngine.test`, `credentialsMissing.test`, `probeCredentialPresence.test`, `clientSetup.test`, `anonymousClient.rustEngine.test`, `steamStartupKeyringDeferral.test`, `steamCmConfigGate.test`).
- The four `isPublicOnlyEntry` callers (`bridge/launchTarget.ts`, `directLaunch/directLaunchProbes.ts`, `installLocation.ts`, `optInDlc.ts`) and `updateDetection.ts` import from `session/anonPics`; `AnonymousClientSlice` moved there.
- Schedule: `createSteamSessionShim`, `SteamSessionShim`, `createAnonymousPicsSource` and `dropLeases` dropped `wiredIn` for `usedBy`; `isPublicOnlyEntry` lost `anonymousClient.ts`; `steamsvcEnsureClientReady` gained its two `usedBy` files.

## Task Commits

Tasks 1, 2 and 3 are one commit, `b6ab6264e` (see Deviations, item 1: the three tasks are not separable at file level, and Task 1's own `pnpm codecheck` gate cannot pass without Task 3's deletions).

The tracer gate ran with `human_verify_mode` at its default and an automated-only `<verify>`: `pnpm codecheck` and the three named suites (`depot.cmPlan`, `depot`, `sessionShim`) were re-run end to end after the retype and deletions and passed before the DI and boot expansion.

## Decisions Made

See `key-decisions`. For 90-18 and 90-19: `AnonymousClientSlice` now lives in `session/anonPics.ts` (a type, so no schedule row); `steamsvcNoteAuthTrigger`, `steamsvcNoteRefreshTrigger` and `steamsvcRefresh` are still unwired and their rows keep their 90-18 wording; `keyringTokenStore.ts`'s `SidecarKeyringTokenStore` and `devSecretVault.ts`'s Steam `tokenStore` member have no production reader now (only tests), which 90-19 removes by name.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The three tasks could not be committed separately**
- **Found during:** Task 1
- **Issue:** Retyping `steamUser` to the shim breaks `userSignIn.ts`, `clientSetup.ts` and every test of the deleted `SteamUser` at compile time, and `bootstrap.ts` and `services/types.ts` are shared by all three tasks. Task 1's `pnpm codecheck` gate therefore cannot pass before Task 3's deletions and Task 2's DI edits exist.
- **Fix:** Executed in plan order but committed once, after `pnpm codecheck` and the plan's jest set were green.
- **Commit:** `b6ab6264e`

**2. [Rule 3 - Blocking] The Refresh oracle family could not stay green until 90-18**
- **Found during:** Task 1
- **Issue:** The Refresh oracle drove the TS Refresh through a real `SteamUser`. With the shim an acquire is one `steamsvc_session_acquire`, not the token read, `steamcm_session_acquire` and `steamcm_licenses` the 42 goldens record.
- **Fix:** Retired every refresh case through `retiredCases` now (90-18 Task 3 planned it). Goldens and MANIFEST untouched; the Rust replay keeps using them.
- **Files modified:** `src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts`
- **Commit:** `b6ab6264e`

**3. [Rule 3 - Blocking] Stale plan facts**
- **Found during:** Task 1
- **Issue:** `stdinEofRelease.ts` does not call `SteamUser.releaseForShutdown()` at HEAD (the Rust EOF hook owns the CM teardown; the quit handler's `releaseSteam` in `bootstrap.ts` calls it), and `handlers.ts` needed no edit (its listener call already passes `managerDepsFromServices`, which now carries `dropLeases` through the slice).
- **Fix:** `releaseSteam` now awaits `steamUser.releaseForShutdown()` only (the anonymous source holds no teardown); `stdinEofRelease.ts` and `handlers.ts` are unchanged.
- **Commit:** `b6ab6264e`

**4. [Rule 3 - Blocking] Gates and tests that named deleted files or the removed members**
- **Found during:** the wider jest, `pnpm backend-di-ceilings`, `pnpm find-deadcode` and `jest meta` runs
- **Issue:** `diPhaseGates` (OWNED_66_3 listed `user.ts`, `userSignInState.ts`, `anonymousClient.ts`), `steamAuthSessionPolicy` (Rules D, E, F, L and the must-scan list named `user.ts`, `rustSession.ts`, `userSignIn.ts`, `userRedeem.ts`), `keyringTokenStore.test` (a process.env scan of the deleted user files), `bootstrap.test` (a token-slot test and the 39-field list), `devSecretVault.test`, `steamAuthFlows.test` (a token-seam test through the removed slot), `testContainment`, `logSecretGate` (an exemption in `clientSetup.ts`), the backend DI ceiling baselines, and three knip exports (`STEAM_DOWNLOAD_URL`, `STEAM_INSTALL_PATHS`, `SIGN_IN_PERSONA_TIMEOUT_MS`) plus the `testTokenStore` file.
- **Fix:** Each updated to the deletion: OWNED_66_3 20 files; Rule D and Rule L now assert the names appear nowhere; the process.env scan covers `sessionShim.ts` and `steamsvcShims.ts`; the token-seam test removed; log-secret exemptions 12 to 11; ceiling shards lose the deleted suites and `steamAuthFlows` drops 12 to 9; the dead constants and `testTokenStore.ts` deleted.
- **Commit:** `b6ab6264e`

### Not done, by design

- The shim rows `steamsvcNoteAuthTrigger`, `steamsvcNoteRefreshTrigger` and `steamsvcRefresh` stay unwired: each row's `why` names 90-18 as the wiring plan, and this plan's tasks wire only `steamsvcEnsureClientReady`. The orchestrator carry-over listing them for 90-17 conflicts with those rows; they are left for 90-18.

## Known Stubs

None. Nothing created here renders a placeholder or an empty value into the UI.

## Threat Flags

None. No new endpoint, auth path or file access was added; the plan removes token handling from the sidecar (T-90-52, T-90-54 mitigated: the token slot and its boot step are deleted and `signedOut` drops the leases; T-90-53: the Humble arm and both receipt lines are unchanged).

## Verification

- `pnpm codecheck`: clean.
- `pnpm lint`: exit 0 (warnings only, as before).
- `pnpm exec jest src/backend` and `meta`: all green except the known pre-existing failures (`steamLibPortComplete` D-30, `humbleFixtureRedaction`, `realCapture`, `valveClient` symlink, `iconGeometry` darwin sips) and `meta/__tests__/rustTestWorkflow.test.ts` ("rejects a workflow whose step is conditional"), which reads `.github` workflows this plan does not touch.
- `pnpm backend-di-ceilings`: PASS. `pnpm find-deadcode`: only the three pre-existing findings (`GOLDEN_ROOT`, `RustScript`, `RustSteamSvcChannel`).
- `npx prettier --check` over every changed `.ts` and `.json` path: clean.
- No live app run: this plan has no human-verify checkpoint, and the change is a sidecar boot and DI rewire covered by the boot and shim suites. The first live check of a Steam sign-in or install through the shim belongs to the Phase 90 close-out.

## Issues Encountered

None beyond the deviations above.

## Self-Check: PASSED

- Created files exist: `clientReadyReply.ts`, `testSteamUser.test.ts`, this SUMMARY.
- The nine modules, `steamCmConfigGate.ts` and `testTokenStore.ts` are absent.
- Commit `b6ab6264e` is an ancestor of HEAD.
