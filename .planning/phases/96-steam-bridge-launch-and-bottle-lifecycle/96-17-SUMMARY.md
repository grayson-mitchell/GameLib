---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 17
subsystem: steam-bridge
tags: [steam-bridge, helper, rust-invoke, shims, quit-dialog, play-here, fail-closed, oracle-retirement]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "the five Rust channels steambridge_helper_hosting and _stop (96-13), steambridge_helper_ensure, _other_session and _play_here (96-15), the readiness machine (96-05..96-07)"
provides:
  - "bridgeShims.ts: steambridgeHelperEnsure, steambridgeHelperStop, steambridgeHelperHosting, steambridgeOtherSession, steambridgePlayHere (one-call shims, schedule rows 96.4 / 97 / 98)"
  - "bridgeReplies.ts: parseHelperEnsureReply (port 1024..65535, secret exactly 64 lowercase hex, fail closed to unreachable), parseHelperStopReply, parseHelperHostingReply, parseOtherSessionReply, parsePlayHereReply"
  - "ensureLaunchHelperReady is one steambridge_helper_ensure call; the three helper stops, the DRM-mode other-session check, steamPlayHere and the quit dialog's hosting read all go through Rust"
  - "QuitHandlerDeps.isBridgeHosting: () => Promise<boolean>, fail closed"
  - "the helper_ready oracle retired through retiredCases (27 cases, goldens and MANIFEST kept for golden_helper_ready.rs)"
affects: [96-19 (removes the TS registry from boot), 96-21 and 96-24 (delete the orphaned helper TS files), 96.2 (moves the cfg write into Rust, the secret member leaves the ensure reply), 96.4 (deletes the stop and ensure shims), 97, 98]

actuals:
  tokens: 25100
  tasks: 3
  commits: 3
plan_head_before: fcd385a43148aff203b7cdc55709222af80470f3
plan_head_after: a43029a2be47a372b90a2a21660f5adc669998d2
commits: 3

tech-stack:
  added: []
  patterns:
    - "A caller reads a shim through its narrower on both arms (`shim(...).then(parseX, parseX)`), so the narrower owns the rejection word and the caller never throws"
    - "A rejection is logged as its category word only (`rejectionWord`), never the reply: the ensure reply carries the launch secret"
    - "A fail-closed quit read: the dep is run inside a promise chain so a throw, a rejection and any answer but `false` all read as hosting"

key-files:
  created:
    - src/backend/storeManagers/steam/__tests__/ensureLaunchHelperReady.test.ts
    - src/backend/storeManagers/steam/__tests__/bridgeHelperStops.test.ts
    - src/backend/storeManagers/steam/__tests__/steamPlayHereRegistration.test.ts
  modified:
    - src/backend/storeManagers/steam/session/bridgeShims.ts
    - src/backend/storeManagers/steam/session/bridgeReplies.ts
    - src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts
    - src/backend/storeManagers/steam/gameBridgeLaunch.ts
    - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
    - src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts
    - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
    - src/backend/sidecar/steamFlowRegistration.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/quitHandler.ts
    - src/backend/__tests__/quitHandler.test.ts
    - src/backend/__tests__/quitTeardownWiring.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
    - src/backend/storeManagers/steam/__tests__/removeCopies.test.ts
    - src/backend/sidecar/__tests__/appShellFlows.test.ts

key-decisions:
  - "A rejection of any helper op reads as the op's safe answer (unreachable, a no-op stop, not playing, not ok) except the hosting read, where it reads as hosting: the one place where the safe answer is to ask"
  - "parseHelperStopReply logs one warning with the rejection's category word when it is handed an Error, so the three stop sites carry no logging code of their own"
  - "steamPlayHere reaches Rust over deps.launcher (the launcher slice already in SteamFlowDeps, whose requestRustInvoke is the one transport), so SteamFlowDeps and handlers.ts are untouched"

patterns-established:
  - "Retire an oracle by keeping its case-id list plus retiredCases, syncManifest, assertManifest and expectEmptyCasesToFail, with a RETIRED paragraph naming the commit before the plan to restore from"

requirements-completed: [STM-04]

coverage:
  - id: D1
    description: "A bridged Play's helper readiness is one steambridge_helper_ensure call, narrowed fail closed (port range, 64-hex secret, ready agreeing with status), with the Play's own offline reading and no log line holding the secret"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/ensureLaunchHelperReady.test.ts; src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts#parseHelperEnsureReply"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every helper stop (onStopped, the fired deadline, stopBridgeSession) goes to steambridge_helper_stop and a rejection never fails the path; the DRM-mode check asks steambridge_other_session and blocks only on playing"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/bridgeHelperStops.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "steamPlayHere sends steambridge_play_here only for a 1 to 10 digit string appId, answers its ok, and never launches"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/steamPlayHereRegistration.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "The quit dialog's bridged-session question is answered by steambridge_helper_hosting and fails closed (T-96-41)"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/__tests__/quitHandler.test.ts#a rejected hosting read asks; src/backend/__tests__/quitTeardownWiring.test.ts#bootstrap binds isBridgeHosting"
        status: pass
    human_judgment: false
  - id: D5
    description: "The helper_ready oracle's TS run is retired; the 27 goldens and the MANIFEST stay"
    requirement: STM-04
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 50min
completed: 2026-12-10
---

# Phase 96 Plan 17: TS helper callers cut over to the Rust channels Summary

**The bridge's native helper now runs only in Rust: the launch's readiness ensure, the three helper stops, the DRM-mode other-session check, Play here and the quit dialog's hosting read each go through one thin shim and a fail-closed narrower, and the TS helper files are left with test importers only.**

## What was built

**Task 1 (tracer), `95f7c5e5f7`.** `steambridgeHelperEnsure` and `parseHelperEnsureReply`. The narrower accepts the eight readiness words only, a port that is an integer in 1024..65535, a secret that is exactly 64 lowercase hex, and a `ready` that agrees with the status (`ready` and `fallback-identity` are the only ready ones and carry both port and secret). Anything else, a rejection included, is `{ status: 'unreachable', ready: false }`. Its warnings name a rejection's category word only, so no log line can hold the reply or the secret. `ensureLaunchHelperReady` shrank from a wait notice, an offline read and a guard around `ensureBridgeHelperReady` to `steambridgeHelperEnsure(...).then(parse, parse)`, sending the `offline` value `launchBridgeGameBody` already holds. The `helper_ready` oracle became a retired-cases file (27 case ids, floor 27). `removeCopies.test.ts` gained `steambridgeHelperEnsure` in its shim mock and lost its `bridge/helperProcess` mock.

**Task 2, `d2af27fada`.** `steambridgeHelperStop`, `steambridgeOtherSession`, `steambridgePlayHere` and their narrowers. The three `bridgeHelpers.stop` calls are `steambridgeHelperStop`: `onStopped` stays synchronous (`void ...then(parse, parse)`), the deadline and `stopBridgeSession` await it, and `parseHelperStopReply` logs one category word for a rejection and returns `{ stopped: false }`. `otherSessionBlocksDrmLaunch` sends one `steambridge_other_session`, still sends its own `other-session-playing` dialog, and blocks only on `playing`. `steamPlayHere` is a `handlePlayHere` that checks `string` and `^\d{1,10}$` before any call and answers `parsePlayHereReply`, false on a rejection.

**Task 3, `a43029a2be`.** `steambridgeHelperHosting` and `parseHelperHostingReply` (false only for exactly `{ hosting: false }`). `QuitHandlerDeps.isBridgeHosting` is `() => Promise<boolean>`; `handleExit` runs it inside a promise chain, so a rejection, a synchronous throw and any answer but `false` all read as hosting, in the same position as before (after `isLocked`, before `isRunning` and the game read). `bootstrap.ts` wires it to `steambridgeHelperHosting(requireHost(state))` read lazily.

## Raw importer pass (D-03)

`grep -rln "helperProcess|helperSpawn|helperRegistry|otherSessionPlaying|bridgeWaitNotice|steamOfflineMode|steamApiPin|playHere|bridgeHelpers" src meta`, comments intact, before any edit: 49 files.

- Production, cut over by this plan: `storeManagers/steam/gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`, `bridge/bridgeLaunchNotices.ts`, `bridge/bridgeStopProbe.ts`, `sidecar/steamFlowRegistration.ts`, `sidecar/bootstrap.ts` (hosting read).
- Production, the helper files themselves (orphaned: test importers only after this plan, deleted by 96-21 and 96-24): `bridge/helperProcess.ts`, `helperSpawn.ts`, `helperRegistry.ts`, `otherSessionPlaying.ts`, `steamApiPin.ts`, `steamOfflineMode.ts`, `bridgeWaitNotice.ts`, `playHere.ts`.
- Production, boot and typing that still hold the TS registry until 96-19 removes it: `sidecar/bootstrap.ts` (`createBridgeHelperRegistry`, `createSteamApiPinResolver`, `bridgeHelpers` wiring), `services/types.ts`, `services/managerDeps.ts`, `storeManagers/index.ts`, `testUtils/testServices.ts`, `testUtils/testBridgeHelpers.ts`, `meta/backendDiCeilings/storeManagers.steam.bridge.json`.
- Production, comment or unrelated mentions only (reported, not changed): `bridge/bridgeConfig.ts`, `host/openExternal.ts`, `frontend/.../SteamBridgeSetup.tsx` (the renderer side of Play here), `meta/steamApiPinCdnCheck.cjs`, `meta/logSecretGate.ts`, `meta/i18nCatalogPresenceBaseline.json`.
- Tests (the rest): the helper unit and integration tests, the `steamBridgeHelperSpawn`, `steamBridgeOtherSession`, `steamInstallHelper` oracles, `steamBridgeInstallPortComplete`, `diPhaseGates`, `steamLibShimSchedule`, `steamLaunchShimSchedule`, `bootstrap.test.ts`, `playtimeQueueBootDrain.test.ts`, `createStoreManagers.test.ts`, `playHere.test.ts`, `bridgeWaitNotice.test.ts`, `meta/__tests__/*` for the CDN check and log gate.

After the plan: `grep -rn "bridgeHelpers\.\|\.hasLive\|ensureBridgeHelperReady\|stopBridgeHelper"` over non-test `src` leaves only the definitions in the helper files and comments. No production TS reads or writes the TS helper registry; it is built at boot and never called (Pitfall 6, T-96-43).

## Carry-forward from 96-15

- [x] T-96-34: the caller narrows `secret` to exactly 64 lowercase hex and never logs it. `bridgeShims.test.ts#parseHelperEnsureReply` covers the narrowing (63 chars, uppercase, non-hex, missing secret on a ready status) and a "no log line holds the secret" case; `ensureLaunchHelperReady.test.ts` covers the same through the real caller with the logger spied.
- [x] `offline` is the Play's own reading: `ensureLaunchHelperReady(steamGame, connectivity.offline)` forwards it unchanged; tested for both `true` and `false`.
- [x] Error words: `steambridge_helper_ensure:not-macos`, `steambridge:shutting-down`, `steambridge:not-ready` and the `helper:*` words all answer `unreachable` (tested, five words). `steambridge_play_here` answers `{ ok: false, reason: 'bad-app-id' }` as false (tested), and a refusal or unreadable reply as false.

## Deviations from Plan

**1. [Rule 1 - Bug] `parseHelperEnsureReply` held a module-level `new Set`.** `moduleStateCensus.test.ts` (D-66.4-02) flags it as a site outside the sanctioned list. The pre-commit hook did not catch it, so Task 1's commit `95f7c5e5f7` carried it; commit `d2af27fada` replaced it with a `readonly string[]` and `includes`. Files: `bridgeReplies.ts`.

**2. [Rule 3 - Blocking] `appShellFlows.test.ts` quit tests hung on the dialog.** Its mock answers `undefined` for every channel, which now reads as "hosting" (fail closed), so the quit asked and never reached `app_exit`. The mock now answers `steambridge_helper_hosting` with `{ hosting: false }` by default. File not in the plan's list; commit `a43029a2be`.

**3. [Rule 3 - Blocking] The Play-here call has no `deps.rust`.** `SteamFlowDeps` has no such member; `deps.launcher` (already in the type) carries the same `requestRustInvoke`, so `handlePlayHere` takes `Pick<SteamFlowDeps, 'launcher'>` and `SteamFlowDeps` and `handlers.ts` are unchanged. The registration test lives in `storeManagers/steam/__tests__/` because `sidecar/__tests__/testContainment.test.ts` demands every new suite there be classified in its two lists.

**4. [Rule 2 - Test seam] `otherSessionBlocksDrmLaunch` is now exported** (`@public consumed by bridgeHelperStops.test.ts`) so its behaviour is testable without driving the whole launch body.

**5. [Plan wording] `parseHelperStopReply` logs.** The plan says the rejection is "logged as one word" at each site; the narrower does it once (category word only), so the three stop sites carry no logging code.

None of these changed the plan's contracts. The `onStopped` hook has no behavioural test of its own (the wine launch body is too large to drive); `bridgeHelperStops.test.ts` instead pins that its source calls `steambridgeHelperStop` and never names `bridgeHelpers`.

## Verification

- `pnpm codecheck`: clean after every task.
- Task 1, 2 and 3 verify suites green; the whole `src/backend` + `meta` jest run was green apart from `appShellFlows` (fixed, deviation 2) and `phase70PassthroughCensus`, which failed once under full-run load and passes on its own (pre-existing flake, not touched by this plan).
- `npx prettier --check` over every changed file: clean.
- Acceptance greps: `ensureBridgeHelperReady` outside comments 0 in `gameBridgeLaunch.ts`; `bridgeHelpers` 0 in all three stop files; `answerSteamPlayHere` 0 in `steamFlowRegistration.ts`; `bridge/otherSessionPlaying'` 0 in `gameBridgeLaunch.ts`; `bridge/helperProcess` 0 in `removeCopies.test.ts`; `isBridgeHosting(): Promise<boolean>` 1; `hasLive()` 0 and `steambridgeHelperHosting` 2 in `bootstrap.ts`; `name: 'steambridgeHelperEnsure'` 1 in the schedule.

## Known Stubs

None.

## Threat Flags

None. The ensure reply's secret still reaches the TS cfg write until 96.2 (T-96-40, mitigated by the narrower and by no log line holding it); no new endpoint, auth path or file access was added.

## Deferred

Nothing new. The pre-existing items in `deferred-items.md` (steamlaunch delete-route shell test, 12 shell clippy errors, a possibly flaky pin-resolve test) were not touched. `phase70PassthroughCensus.test.ts` failed once in a full run and passed alone; if it recurs, add it there.

## Self-Check: PASSED

- Commits `95f7c5e5f7`, `d2af27fada`, `a43029a2be` are ancestors of HEAD.
- Created files exist: `ensureLaunchHelperReady.test.ts`, `bridgeHelperStops.test.ts`, `steamPlayHereRegistration.test.ts`.
