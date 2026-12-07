---
phase: 89-steam-library-state
plan: 18
subsystem: steam-library-state
tags: [typescript, rust, sidecar, shims, session-flags, native-in-flight, bridge-failed, delete-gate, steam]
status: complete

requires:
  - phase: 89-10
    provides: the owner's session flags (max registers per op, SessionReply.bridge_failed) and the golden/session permutation replay
  - phase: 89-11
    provides: StateSink::native_in_flight
  - phase: 89-12
    provides: the steamlib_session_native and steamlib_bridge_failed channels
  - phase: 89-14
    provides: the install poll reading the in-flight flag per tick
  - phase: 89-17
    provides: the shim pattern, steamLibShimFake and the apply-shim schedule shape
provides:
  - "mirror/sessionShims.ts: steamlibSessionNative (fire-and-forget run tokens, no reply applied) and steamlibBridgeFailed (awaited, the app's flag applied to the mirror before it resolves)"
  - "gameSessionState.ts: TokenedInFlightMap (per-boot run tokens; set sends Begin, delete and clear send End, markAborted sends Aborted; a failure logged once) and markBridgeFailedThisSession / clearBridgeFailedThisSession as awaited functions over deps"
  - "SteamLibraryMirror.applyBridgeFailedReply: the bridge-failed set is versioned per app, so a whole-set frame crossing a reply on the pipe cannot undo it"
  - "the install poll reads the in-flight flag from the owner through StateSink::native_in_flight; steampoll_native_in_flight is deleted from the crate, shell route, contract, constant, schema, op list and source gates"
  - "the schedule grows a push-shim shape and a callAndApplyFlag helper; two session rows, deletedBy 90"
affects: [89-19, 89-20, 89-21, 90]

actuals:
  tokens: 60000
  tasks: 3
  commits: 4
plan_head_before: b6b9b043750133a7672c1c41eadfa3a77e6d48de
plan_head_after: 3314cc8d68cd7b3d39002ce1e1ef79faa970065a

tech-stack:
  added: []
  patterns:
    - "a flag that a Rust poll reads and the TS only joins promises to is pushed as run tokens, not as a boolean: the owner's max registers make any delivery order converge, so the sender no longer serialises its pushes on a promise chain"
    - "a shim whose reply is a per-app flag (not an entry) goes through a third helper, callAndApplyFlag, ending in a per-app versioned apply on the mirror"
    - "a terminal failure branch awaits its owner call but never throws from it: an unreachable owner is logged and the branch goes on to tell the user"

key-files:
  created:
    - src/backend/storeManagers/steam/mirror/sessionShims.ts
    - src/backend/storeManagers/steam/mirror/__tests__/sessionShims.test.ts
  modified:
    - src/backend/storeManagers/steam/gameSessionState.ts
    - src/backend/storeManagers/steam/games.ts
    - src/backend/storeManagers/steam/gameEligibility.ts
    - src/backend/storeManagers/steam/gameLaunch.ts
    - src/backend/storeManagers/steam/gameBridgeLaunch.ts
    - src/backend/storeManagers/steam/gameInstallBridge.ts
    - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
    - src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts
    - src/backend/storeManagers/steam/pollRust/steamPollTypes.ts
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/steampoll_dispatch.rs
    - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
    - src-tauri/crates/gamelib-steampoll/src/dispatch.rs
    - src-tauri/crates/gamelib-steampoll/src/lib.rs
    - src-tauri/crates/gamelib-steampoll-cli/src/replay.rs
    - src/backend/testUtils/steamLibShimFake.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
  deleted:
    - src/backend/__tests__/oracle/steamLibSession.oracle.test.ts

key-decisions:
  - "The run token lives in a private map beside the entries, not on the entry: callers build `{ promise, aborted }` literals and a suite shares one entry object across keys, so writing a token onto the caller's object would have made the keys collide. The plan said entries gain a token; the behaviour (one token per run, End and Aborted carry the Begin's) is the same"
  - "The bridge-failed reply is a per-app boolean, not a list, so the mirror's bridge-failed set became a versioned per-app slot map (the one the entries use). A reply applies `app -> failed` at its rev; a whole-set frame replaces only the apps that are not newer. The old whole-set register would have let an older frame (the other app's mark) crossing the reply drop it"
  - "markBridgeFailedThisSession and clearBridgeFailedThisSession are functions over deps, not session-state methods: the session state is built before the library mirror and without the transport in every test, and the call sites all hold steamGame.deps. They await the shim and swallow a rejection with one log: every caller is a terminal failure branch that goes on to tell the user, and the old Set could not fail"
  - "fireBridgeWineLaunch's reportLaunchFailure became async and its two callers await it, so the mark still lands before launcherExited()"
  - "The session oracle was deleted in Task 1, not Task 3: it imports RUST_STEAMPOLL_NATIVE_IN_FLIGHT, so codecheck (Task 1's verify) cannot pass with it in the tree"

patterns-established:
  - "the owner double in steamLibShimFake answers the two session channels by default (a bridge-failed set and a rising rev), so a suite that marks and reads back needs no script"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "A native install registered in TS sends a Begin token and its End or Aborted with the same token, fire and forget after the synchronous register; the install poll reads the flag from the owner through the sink on every tick; the push channel is gone"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/sessionShims.test.ts (TokenedInFlightMap, 10 tests) and pollsRustBranch.status.test.ts (4 tests)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steampoll (tests/install_loop.rs drives the poll's in-flight branch through the sink; tests/dispatch.rs; src/steampoll_dispatch.rs the_installed_owner_is_the_polls_sink)"
        status: pass
    human_judgment: false
  - id: D2
    description: "bridgeFailedThisSession is the owner's: mark and clear are awaited, the app's flag is in the mirror when they resolve, the two readers read mirror.bridgeFailedHas, the Set is gone, and a whole-set frame crossing a reply cannot undo it"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "mirror/__tests__/sessionShims.test.ts (steamlibBridgeFailed, 4 tests), SteamLibraryMirror.test.ts (per-app reply vs a crossing frame), gameSessionState.test.ts, games.test.ts (the fallback-bypass and retry cases through the owner double)"
        status: pass
      - kind: command
        ref: "git grep for bridgeFailedThisSession.add|delete|has over non-test src/backend: no line (rc 1)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Both session shims are schedule rows deletedBy 90 (a push-shim and an apply-shim over callAndApplyFlag, with planted fixtures); steamLibPortComplete lists the session oracle as deleted and forbids MirroredInFlightMap, RUST_STEAMPOLL_NATIVE_IN_FLIGHT and steampoll_native_in_flight"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibShimSchedule.test.ts (41 tests) and steamLibPortComplete.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "What the owner does with a token (any delivery order, a stale token, an End before its Begin) is the Rust goldens' (golden/session, 89-10); a live Mac run of a native install, a stop and a bridge failure is not done (the no-live-run window, D-14)"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib (golden_session permutation replay)"
        status: pass
    human_judgment: true
    rationale: "No live run in Phase 89 (A11, D-14); the install poll reading the owner's flag is unit-tested through a scripted sink, not observed on a native install"

duration: about 2 h
completed: 2026-11-29
---

# Phase 89 Plan 18: The session flags behind shims, and the native in-flight push deleted Summary

**A native install's in-flight flag is now the Rust owner's (the TS sends per-run tokens, the install poll reads the flag through `StateSink::native_in_flight`, and `steampoll_native_in_flight` is gone from the crate, shell, contract and gates), and `bridgeFailedThisSession` is the owner's set behind an awaited `steamlibBridgeFailed` shim that the two readers see through the mirror.**

## Performance

- **Duration:** about 2 h (the start time was not captured at the start of the run)
- **Tasks:** 3 (a tracer and two auto tasks), 4 commits (the last is a one-line census fix)
- **Files:** 2 created, 21 modified, 1 deleted

## Accomplishments

- **The tracer.** `TokenedInFlightMap` replaces `MirroredInFlightMap`. Each new entry takes the next per-boot token and `set` sends `steamlib_session_native` Begin; `delete` and `clear` send End with that token; `markAborted` (used at `stop()`'s flip) sends Aborted. All three are `void ... .catch`, sent after the synchronous register and never awaited, and a failure is logged once per boot. `InstallPolls` reads `self.sink.native_in_flight(app_id)` on every tick; `set_native_in_flight`, its set and the `steampoll_native_in_flight` op are deleted from the crate, the shell route, the generated contract, the TS constant and zod entry, `STEAMPOLL_OPS` and the three source-gate lists, and the steampoll-cli replay's sink now holds the timeline's `nativeInFlight` tick itself.
- **The bridge-failed flag.** `steamlibBridgeFailed(deps, appId, 'mark' | 'clear')` makes one typed call and applies the app's flag to the mirror at the reply's `rev` before it resolves. The mirror's bridge-failed set is now a versioned per-app slot map (frames and the snapshot replace it whole, a reply applies one app), so neither arrival order of a reply and an older frame regresses it. The Set is gone from `SteamGameSessionState`; `gameEligibility.ts` and `gameLaunch.ts` read `mirror.bridgeFailedHas`; the 14 mark sites and the one clear site await the call.
- **The gates.** Two schedule rows (deletedBy 90): `steamlibBridgeFailed` in the `apply-shim` shape through a new `callAndApplyFlag` helper, and `steamlibSessionNative` in a new `push-shim` shape (exactly one `requestRustInvoke`, exactly one `RUST_STEAMLIB_*` channel, no applied reply), with planted fixtures for both. `steamLibPortComplete` lists the session oracle as deleted and forbids the three names. `steamLibShimFake` answers the two session channels from a small owner double by default.

## Task Commits

1. **Task 1 (tracer): a native install registered in TS sends a Begin token, the owner flags it, and the install poll reads it through the sink** - `383592816` (feat). Tracer gate: `<verify>` re-run green before expanding (check:ipc-contract, `cargo test` for steampoll, steampoll-cli, steamlib and the shell bin, steampoll clippy, the two jest suites, codecheck, prettier, the delete grep).
2. **Task 2: bridgeFailedThisSession behind an awaited shim, readers on the mirror** - `0014205c0` (feat)
3. **Task 3: the suites, the retired session oracle and the delete gate** - `221e81cc9` (test)
4. **Census fix: the steampoll channel parity test counts 28 ops** - `3314cc8d6` (test)

**Plan metadata:** the docs commit that follows this file.

## Acceptance checks

- `nativeInstallsInFlight.set` still runs before the first await in `installDepotDownload` (diff-reviewed): `gameInstallDepot.ts`, `verifyBridge.ts` and `updateBridge.ts` are untouched, and `TokenedInFlightMap.set` registers synchronously then sends without awaiting.
- No non-test source names `steampoll_native_in_flight`, `RUST_STEAMPOLL_NATIVE_IN_FLIGHT` or `MirroredInFlightMap`: the plan's final `git grep` finds two lines in `golden/session` fixtures (see Deviations 2); with that directory excluded it returns rc 1.
- No non-test backend file uses `bridgeFailedThisSession.add|delete|has` (rc 1). Both session shims have a schedule row with `deletedBy: 90`.
- `steamLibSession.oracle.test.ts` is gone and the `golden/session` fixtures remain; `steamLibPortComplete` forbids the three names.

## Decisions Made

See `key-decisions` above. The one a later plan leans on: a call site that awaits `markBridgeFailedThisSession` is awaiting Rust, so it must stay outside the single-flight check-then-register (all fifteen sit in failure branches after it).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The session oracle is deleted in Task 1, not Task 3**
- **Found during:** Task 1 (`pnpm codecheck` in the verify block)
- **Issue:** `steamLibSession.oracle.test.ts` imports `RUST_STEAMPOLL_NATIVE_IN_FLIGHT`, so deleting the constant leaves codecheck red until the oracle goes.
- **Fix:** `git rm` in the Task 1 commit; Task 3 adds it to `DELETED`.
- **Commit:** `383592816`, `221e81cc9`

**2. [Rule 3 - Blocking] The plan's final `git grep` also matches two recorded goldens**
- **Found during:** Task 1
- **Issue:** `golden/session/session--native-push-rejected-*.json` hold the TS oracle's recorded warning text (`steampoll native in-flight push failed (steampoll_native_in_flight, ...)`) in a `warnings` field. The Rust replay does not read `warnings`, the oracle that recorded them is deleted so they cannot be regenerated, and the plan keeps the golden slice.
- **Fix:** left as recorded; the command with `':!src-tauri/crates/gamelib-steamlib/tests/fixtures/golden'` added returns no line. The standing gate (`steamLibPortComplete`) scans `.ts` and `.rs` only.

**3. [Rule 3 - Blocking] Op-count censuses outside the plan's file list**
- **Found during:** Tasks 1 and 3
- **Issue:** dropping one op moves the counts that pin it: `gamelib-steampoll` `tests/contracts.rs` and `gamelib-steampoll-cli` `tests/cli.rs` (29 to 28), `tauriShellSource.test.ts` router arms (240 to 239), `rustInvokeSchemas.test.ts` (240 to 239), `steamPollChannelParity.test.ts` (29 to 28).
- **Commit:** `383592816`, `221e81cc9`, `3314cc8d6`

**4. [Rule 2 - Missing critical] An owner call in a failure branch must not mask the failure**
- **Found during:** Task 2
- **Issue:** the plan has the mark awaited and a rejection propagating (D-16). Every caller is a terminal failure branch that goes on to send `steamBridgeSetupRequired` or return the error; a rejecting mark would skip that, and the old Set could not throw.
- **Fix:** the wrappers log once and resolve; the flag is then unset, so the bridge is retried (the safe direction). `steamlibBridgeFailed` itself still rejects, and the wrapper's behaviour is tested.
- **Commit:** `0014205c0`

**5. [Rule 3 - Blocking] `fireBridgeWineLaunch`'s failure reporter became async**
- **Found during:** Task 2 (`await` inside a sync arrow); its two callers await it, so the mark still lands before `launcherExited()`.

**6. [Rule 3 - Blocking] The plan's Task 2 file list omits the suites that stop compiling**
- `games.test.ts`, `gameSessionState.test.ts`, `bridgeUpdateFollowUps.test.ts`, `steamLibShimFake.ts` and `SteamLibraryMirror.test.ts` change in the Task 2 commit, because codecheck covers tests.

**Total deviations:** 6 (1 missing-critical, 5 scoping). **Impact:** deviation 4 is the only behavioural one and it keeps the existing guarantee (a failure branch always reaches its user-facing step).

## Issues Encountered

- The full backend jest run (`src/backend src/common meta`) showed `nativeSeamPortComplete` ("slice knownfix") failing once under load and passing alone, and `humble/__tests__/oracle/realCapture.oracle.test.ts` failing (the untracked `gamelib-humble/tests/fixtures/recorded/real/` is outside this plan). Neither involves the session code.

## Deferred Issues

- `valveClient.test.ts` ("rejects a symlink entry", host unzip), `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` still fail as before (deferred-items.md). `cargo fmt --check` reports only the generated `ipc_contract.rs` (never rewritten by hand); the 12 `cargo clippy --bin gamelib-shell -D warnings` errors in unrelated files were not run (`gamelib-steampoll` is clean).
- A native install's Begin, End and Aborted reaching the owner and the install poll seeing the flag is unit-tested through scripted transports, not observed on a Mac (A11, D-14); the first live run after 89-20 should start, stop and finish a native install with the poll running.
- `gameSessionState.ts` still exports `NativeInstallEntry` for the table's type; knip passes.

## Known Stubs

None.

## Threat Flags

None. `steamlib_session_native` and `steamlib_bridge_failed` already existed (89-12, numeric appId and token bounded); the plan deletes a channel and adds no endpoint, auth path or file access. T-89-33 (out-of-order in-flight pushes) is mitigated as planned: per-entry tokens over the owner's max registers, and the TS no longer relies on send order.

## Self-Check: PASSED

- Created files exist: `src/backend/storeManagers/steam/mirror/sessionShims.ts`, `src/backend/storeManagers/steam/mirror/__tests__/sessionShims.test.ts`; deleted: `src/backend/__tests__/oracle/steamLibSession.oracle.test.ts` is absent and `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/` fixtures remain.
- Commits exist on `main`: `383592816`, `0014205c0`, `221e81cc9`, `3314cc8d6`; `git rev-list --count b6b9b0437..HEAD` is 4.
- Plan verification: `pnpm check:ipc-contract`; `cargo test -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib` and `cargo test --bin gamelib-shell` (1067 pass); `cargo clippy -p gamelib-steampoll --all-targets -D warnings` clean; `cargo fmt --check` only the generated `ipc_contract.rs`; `pnpm exec jest src/backend/storeManagers/steam/__tests__ src/backend/sidecar/__tests__ src/backend/__tests__/oracle` plus the two gates (236 suites pass); `pnpm codecheck` clean; `pnpm lint` PASS (0 errors); `pnpm find-deadcode` PASS; `npx prettier --check` over every written path clean; the delete grep returns rc 1 outside the two recorded goldens.
