---
phase: 89-steam-library-state
plan: 16
subsystem: steam-library-state
tags: [typescript, sidecar, shims, mirror, read-your-writes, resume-breadcrumb, install-state, delete-gate, survivor-schedule, steam]
status: complete

requires:
  - phase: 89-12
    provides: the seventeen steamlib_* channels and the `{ rev, entry }` reply of a write op
  - phase: 89-15
    provides: SteamLibraryMirror.applyReply, the per-app rev guard, the two gates this plan extends and the seed helper
  - phase: 89-14
    provides: Rust persists the library, so a TS writer of the map and its store would race it
provides:
  - "mirror/libraryShims.ts: steamlibResume, steamlibInstallClear, steamlibBridgeInstalled, steamlibBridgeUninstalled, steamlibUninstallObserve (each one callAndApply: one typed steamlib_* call, the reply applied to the mirror before the promise resolves)"
  - "testUtils/steamLibShimFake.ts: createSteamLibShimFake (recording requestRustInvoke with scripted replies) and routeSteamLib; steamLibrarySeed.nextSteamLibraryTestRev (one rev counter for seeds and fake replies)"
  - "the 'apply-shim' row shape in steamLibShimSchedule with five rows (deletedBy 90), each pinning its channel and the exact files that call it"
  - "steamLibPortComplete rules: breadcrumbAppIsFullyInstalledOnDisk forbidden, the on-disk channel forbidden in sidecar code, no direct library write in twelve converted modules, steamLibResume.oracle deleted"
affects: [89-17, 89-18, 89-19, 89-20, 89-21, 90]

actuals:
  tokens: 16100
  tasks: 3
  commits: 4
plan_head_before: 6cd6b53c590832e6677e7fb504187d2cb816b95b
plan_head_after: 3230b3002bd3c686af38fbe3de012310fa884492

tech-stack:
  added: []
  patterns:
    - "a shim is one callAndApply: send one typed call, validate the strict { rev, entry } answer, applyReply, return the entry; the mirror's per-app rev rule makes the reply and the owner's frame order-independent"
    - "a suite that drove a converted writer asserts the shim call (channel and args) and the mirror after a reply it scripted, never a TS re-derivation of the entry; Rust's goldens pin what the owner does"
    - "a retired oracle case keeps its golden and manifest row (retiredCases) and the Rust replay keeps comparing it; an oracle whose every case is retired is deleted, its golden directory kept"
    - "a per-file delete-gate rule forbids the persisted-store write and the mirror's transitional writers in each converted module, with planted fixtures proving the detector"

key-files:
  created:
    - src/backend/storeManagers/steam/mirror/libraryShims.ts
    - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.test.ts
    - src/backend/testUtils/steamLibShimFake.ts
  modified:
    - src/backend/storeManagers/steam/library/resumeBreadcrumbs.ts
    - src/backend/storeManagers/steam/library/resume.ts
    - src/backend/storeManagers/steam/library/uninstallPolling.ts
    - src/backend/storeManagers/steam/library/index.ts
    - src/backend/storeManagers/steam/games.ts
    - src/backend/storeManagers/steam/bridgeInstallState.ts
    - src/backend/storeManagers/steam/gameInstallBridge.ts
    - src/backend/storeManagers/steam/gameUninstall.ts
    - src/backend/storeManagers/steam/gameInstallDepot.ts
    - src/backend/storeManagers/steam/cancelDelete.ts
    - src/backend/storeManagers/steam/queueHeadRevalidation.ts
    - src/backend/testUtils/steamLibrarySeed.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts
    - src/backend/storeManagers/steam/__tests__/games.test.ts
    - src/backend/storeManagers/steam/__tests__/library.resumeBreadcrumbs.test.ts
    - src/backend/storeManagers/steam/__tests__/staleQueueHeadCancel.regression.test.ts
    - src/backend/storeManagers/steam/__tests__/pollsRustBranch.acf.test.ts
    - src/backend/storeManagers/steam/depotRust/__tests__/rustSecondary.test.ts
  deleted:
    - src/backend/__tests__/oracle/steamLibResume.oracle.test.ts

key-decisions:
  - "One private callAndApply carries every shim: one typed requestRustInvoke, then the strict { rev, entry } parse, then applyReply, then the entry is returned. A rejection from Rust propagates (no TS fallback, D-16); an answer that is not { rev, entry } is logged by channel name and not applied (returns null), because the owner's own frame for the same op fills the mirror anyway"
  - "steamlibUninstallObserve takes (deps, appId, source) as planned and computes bridgeAuthoritative itself from isBridgeAuthoritativeForInstallState beside the pollRootsFor call, so the two TS-only inputs travel in the one call"
  - "pollUninstallOnce stays exported as a thin delegate to steamlibUninstallObserve, so its eight callers (all already awaiting) and the suites that spy on it are unchanged; its body is the shim call and nothing else"
  - "The new schedule shape 'apply-shim' checks the function is async, makes exactly one callAndApply naming exactly one RUST_STEAMLIB_ constant equal to the row's channel, and that callAndApply makes one request and one applyReply after it; a row's usedBy pins the exact non-test files that call the export by name"
  - "resumeInterruptedSteamInstall catches a refused clearPending and carries on: its documented contract is that it never throws, and a flag that stays set is cleared by the owner's next reconcile"
  - "The steampoll_breadcrumb_installed_on_disk channel stays (the owner's reconcile reads the same predicate in Rust); the gate forbids its constant in sidecar code outside tests, not repo-wide"
  - "A converted suite's owner double lives at file level in games.test.ts: install_clear, bridge_installed, bridge_uninstalled and uninstall_observe answer the entry the owner would leave (no entry held answers null), resume answers the held entry unchanged; a test that needs another answer scripts the channel"

patterns-established:
  - "seed writes and faked shim replies draw revs from one counter (nextSteamLibraryTestRev), so a reply is newer than every seed before it and a seed after a reply is not dropped as stale"
  - "routeSteamLib(fake, base) sends the steamlib_* channels to the fake and everything else to the suite's existing transport"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "markSteamNativeInstallStarted is the owner's markStarted resume op, awaited before downloadSteamDepots starts and after nativeInstallsInFlight is registered; the breadcrumb is on disk (Immediate in Rust) before the download"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/games.test.ts#260821-rb5 — case-C residue breadcrumb (order markStarted, download, clear, poll)"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/staleQueueHeadCancel.regression.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every shim resolves only after its reply is in the mirror: an older rev does not regress a newer entry, an owner with no entry removes nothing newer, a Rust rejection propagates and a malformed reply is logged and not applied"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/libraryShims.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "The install and resume writers (forceUninstall, markBridgeGameInstalled/Uninstalled, pollUninstallOnce, the three breadcrumb writers, resumeInterruptedSteamInstall's clear) all call the owner; none of twelve converted modules writes steamLibraryStore or the mirror's set/delete/clear"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibPortComplete.test.ts#no converted module writes the library store or the mirror directly (89-16)"
        status: pass
      - kind: command
        ref: "git grep over resumeBreadcrumbs, resume, uninstallPolling and bridgeInstallState for steamLibraryStore.set and library.set/delete/clear returns no line"
        status: pass
    human_judgment: false
  - id: D4
    description: "Each shim is a steamLibShimSchedule row (deletedBy 90) with its channel and exact callers; the resume oracle is deleted, the write_sites and persist cases the shims replaced are retired with their goldens kept for the Rust replays"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibShimSchedule.test.ts (apply-shim rows and planted fixtures)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts and steamLibPersist.oracle.test.ts (retired ids equal the converted cases)"
        status: pass
      - kind: command
        ref: "pnpm exec jest src/backend/storeManagers/steam src/backend/sidecar src/backend/__tests__/oracle (315 suites pass; valveClient is the one known failure)"
        status: pass
    human_judgment: false

duration: about 50 min
completed: 2026-11-29
---

# Phase 89 Plan 16: The install and resume writers as awaited shims over the owner Summary

**Every TS writer of the install and resume field groups is now one awaited call to the Rust Steam library owner (`steamlibResume`, `steamlibInstallClear`, `steamlibBridgeInstalled`, `steamlibBridgeUninstalled`, `steamlibUninstallObserve`), each applying the owner's `{ rev, entry }` reply to the mirror before it resolves, with the crash-critical `markStarted` breadcrumb awaited before the download starts and the resume oracle replaced by Rust's goldens.**

## Performance

- **Duration:** about 50 min (the start time was not captured at the start of the run; the four code commits are at 17:36, 17:36, 17:38 and 17:49 by the machine clock)
- **Tasks:** 3 (a tracer and two auto tasks), 4 code commits (the extra one is a lint fix to Task 1)
- **Files:** 3 created, 21 modified, 1 deleted

## Accomplishments

- **The tracer.** `markSteamNativeInstallStarted` is `await steamlibResume(deps, appId, { op: 'markStarted', … })`, and `runNativeDepotDownload` awaits it before `downloadSteamDepots`. The `nativeInstallsInFlight.set` is untouched: `installDepotDownload` still registers the run right after `runNativeDepotDownload(...)` returns its promise, and the new await sits after that function's earlier awaits (target resolution, `readInstalledAtStart`), so no Rust call is inside the check-then-register (RESEARCH Pitfall 1, T-89-29; reviewed in the diff, `gameInstallDepot.ts` changes only the three breadcrumb calls). `games.test.ts` proves the order `markStarted`, `download`, `clear`, `poll`.
- **The shims.** `libraryShims.ts` holds five exported async functions over one private `callAndApply`. The reply is parsed with a strict `{ rev, entry }` schema (the entry is the strict Steam GameInfo schema, as the frames use) and applied with `applyReply`, so the mirror's per-app rev rule makes the reply and the owner's `steamLibraryChanged` frame order-independent.
- **The writers.** `forceUninstall`, `markBridgeGameInstalled`, `markBridgeGameUninstalled` (now without the TS `gameStatusUpdate` done or `pushGameToLibrary`, both Rust's), `pollUninstallOnce` (a delegate to the observe shim: Rust reads the manifests, picks a survivor, flips the badge, sends the toast and the status), `markSteamInstallIncomplete`, `clearSteamResumeBreadcrumb`, `markSteamNativeInstallStarted` and `resumeInterruptedSteamInstall`'s clear. `getSteamResumeBreadcrumbAppIds` reads the mirror. `breadcrumbAppIsFullyInstalledOnDisk` and its init self-heal are deleted.
- **The gates.** `steamLibShimSchedule` gets the `apply-shim` shape (AST check of the shim and of `callAndApply`, plus `usedBy` set-equality against the files that call each export), five rows and planted fixtures proving each rejection. `steamLibPortComplete` forbids `breadcrumbAppIsFullyInstalledOnDisk`, the on-disk channel constant in sidecar code outside tests and any direct library write in twelve converted modules, and lists the deleted resume oracle.
- **The oracles.** `steamLibResume.oracle.test.ts` is deleted (every case drove a shim; `golden/resume` stays for the Rust replay). The write_sites cases of sites 4, 5, 6 and 14 (fifteen cases) and the two persist cases driven by `markSteamNativeInstallStarted` are retired through `retiredCases`, goldens and manifest rows kept.
- **The dead-code finding.** 89-12's `transport.RustSteamLibChannel` is now used by `libraryShims.ts`; `pnpm find-deadcode` passes.

## Task Commits

1. **Task 1 (tracer): `markSteamNativeInstallStarted` through `steamlibResume` to the owner and back into the mirror, awaited before the download** - `16f7fd3d0` (feat). Tracer gate: `<verify>` (shim, schedule and breadcrumb suites, codecheck, prettier) re-run green before expanding. A lint run then found an unused import and a redundant union: `bb9a7079a` (fix).
2. **Task 2: the other resume writers and the install-group writers to shims, every caller awaiting** - `c21395e89` (feat)
3. **Task 3: the suites, the retired oracle cases and the delete gate** - `3230b3002` (test)

**Plan metadata:** the docs commit that follows this file.

## Suites whose assertions moved to shim calls

- `games.test.ts`: a file-level owner double (`steamLibFake`, routed in `engineTransportFor`); `SteamGame.forceUninstall()` (three tests: the call, no TS push or store write, the mirror holds the owner's answer incl. `mac_arch: '32'`), `260821-rb5` (order of markStarted, download, clear and poll; the restart reads what the owner wrote; the StateFlags=4 self-heal test became "init() no longer self-heals in TS"), `promptI386Recovery` (the install_clear call), quick 261029-mbi and the two D-UAT-24-07 uninstall tests (the observe call, no TS status or push).
- `library.resumeBreadcrumbs.test.ts`: rewritten around the shim fake (call, mirror after the scripted reply, read-your-writes).
- `staleQueueHeadCancel.regression.test.ts`: the three tests route `steamlib_resume` to a scripted owner so the cancel-delete decision still reads the breadcrumb from the mirror, and assert `installedAtStart` in the markStarted call.
- `rustSecondary.test.ts`: the resume asserts the `clearPending` call.
- `pollsRustBranch.acf.test.ts`: the `breadcrumbAppIsFullyInstalledOnDisk` test is deleted with the function.
- `steamLibWriteSites`, `steamLibPersist` oracles and `steamLibShimSchedule`, `steamLibPortComplete` gates as above.

## Decisions Made

See `key-decisions` above. The ones a later plan leans on: `steamLibShimFake` plus `routeSteamLib` and the shared rev counter are the way 89-17 and 89-19 suites script their own channels; a new shim in `mirror/libraryShims.ts` needs an `apply-shim` row with `channel` and `usedBy`, and the file's own exports are discovered in both directions; 89-17 replaces `library/index.ts`'s startup surface (and its remaining `library.clear`/`set`) with the boot reconcile.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The init self-heal call vanishes with its predicate, so the startup self-heal is not run until 89-17**
- **Found during:** Task 1
- **Issue:** the plan lists `library/index.ts:140` (the clear in the startup self-heal) as a call site to await, and also deletes `breadcrumbAppIsFullyInstalledOnDisk`, which is the self-heal's only test. With the predicate gone the branch cannot stay.
- **Fix:** the self-heal branch is removed from `init()`; the comment names the owner's boot reconcile (D-13), which 89-17 wires in. Between this plan and 89-17 a breadcrumb whose manifest is already fully installed is surfaced as resumable at startup instead of cleared (the pre-RB5 nag), inside the no-live-run window. `games.test.ts` pins that `init()` neither clears nor probes.
- **Files modified:** `library/index.ts`, `games.test.ts`
- **Commit:** `16f7fd3d0`, `3230b3002`

**2. [Rule 2 - Missing critical] A refused `clearPending` must not stop the resume**
- **Found during:** Task 3 (`rustSecondary.test.ts` failed: the clear sat inside the function's outer `try`, so a refusal skipped the whole resume)
- **Issue:** `resumeInterruptedSteamInstall` is documented to never throw and to always reach the verify and the poller; the old clear could not fail, the shim can.
- **Fix:** the clear is wrapped, logs a warning and the resume carries on.
- **Files modified:** `library/resume.ts`
- **Commit:** `3230b3002`

**3. [Rule 3 - Blocking] The new-callers count is smaller than the plan's list**
- **Found during:** Task 2
- **Issue:** the plan names `gameUninstall.ts`, `gameInstall.ts` and `removeAllCopies.ts` as callers gaining an `await` for `pollUninstallOnce`. All of them already awaited it. Only `gameInstallBridge.ts` (`markBridgeGameInstalled`) and `gameUninstall.ts` (`markBridgeGameUninstalled`) gained one; `gameInstall.ts` and `removeAllCopies.ts` are unchanged.
- **Fix:** none needed beyond the two awaits; the schedule's `usedBy` pins the real callers.
- **Commit:** `c21395e89`

**4. [Rule 3 - Blocking] The on-disk breadcrumb channel is forbidden in sidecar code, not repo-wide**
- **Found during:** Task 3
- **Issue:** the plan adds `RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK` to FORBIDDEN, but the constant, its schema and its Rust arm are the channel the owner's reconcile trait mirrors (`reconcile.rs`), `steamLibReconcile.oracle.test.ts` (89-17 deletes it) still scripts it, and the generated contract carries it. Removing the channel is a Rust and contract change outside this plan.
- **Fix:** a `SCOPED_FORBIDDEN` rule: the constant may not appear in `src/backend` outside `__tests__`. The channel's own removal is a follow-up (suggested for 89-20 with the last oracle).
- **Files modified:** `steamLibPortComplete.test.ts`
- **Commit:** `3230b3002`

**5. [Rule 3 - Blocking] `steamLibrarySeed.ts` gained one export**
- **Found during:** Task 1
- **Issue:** a faked reply and a seeded write both carry revs; with two counters a seed after a reply, or a reply after a seed, is silently dropped as stale by the mirror's own rule.
- **Fix:** `nextSteamLibraryTestRev()` exposes the seed helper's one counter; the fake draws from it. The file was not in the plan's list.
- **Files modified:** `steamLibrarySeed.ts`
- **Commit:** `16f7fd3d0`

**6. [Rule 3 - Blocking] `pollUninstallOnce` no longer stops the Rust uninstall poll**
- **Found during:** Task 2
- **Issue:** the old TS tick called `stopUninstallPolling` after a completed uninstall. In the shim the stop is gone: every manual tick (`gameUninstall`, `gameInstall`, `removeAllCopies`) follows a direct file removal with no Rust poll running, and the Rust poll ends itself on completion (`StateEvent::Uninstalled`).
- **Fix:** none; `startUninstallPolling` and `stopUninstallPolling` stay (D-30) for their Phase 90 callers.
- **Commit:** `c21395e89`

**Total deviations:** 6 (2 on behaviour a later plan relies on, 4 scoping). **Impact:** deviation 1 is a real, temporary regression of a startup nicety inside the no-live-run window; the rest change no behaviour a user sees.

## Issues Encountered

- `games.test.ts` (18.6k lines) needed an owner double rather than per-test scripting: 162 install tests failed only because `steamlib_*` reached a transport that does not know it. A first `str.replace(..., count=1)` patched the wrong test of three with the same body (the `stop()` D-02 test), found by the failing `order is not defined` and fixed the same minute.

## Deferred Issues

- `valveClient.test.ts` ("rejects a symlink entry", host unzip), `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` still fail at HEAD as before (deferred-items.md); no Rust file was touched, so the pre-existing clippy and `cargo fmt` findings are unchanged.
- The `steampoll_breadcrumb_installed_on_disk` channel (constant, schema, Rust arm, generated contract) has no sidecar caller left; deleting it is a Rust and contract change for 89-20 or later.
- `library/index.ts` still holds `library.clear()`, `library.set()` (cache load, startup surface) and `steamLibraryStore.set` (art migration); 89-17 replaces them.

## Known Stubs

None.

## Threat Flags

None. No file adds a network endpoint, auth path or schema at a trust boundary: the new surface is the existing `rustInvoke` channels, already in the 89-12 threat model.

## Self-Check: PASSED

- Created files exist: `libraryShims.ts`, `libraryShims.test.ts`, `steamLibShimFake.ts` (found); `steamLibResume.oracle.test.ts` absent; `golden/resume` fixtures present (15 files).
- Commits exist on `main`: `16f7fd3d0`, `bb9a7079a`, `c21395e89`, `3230b3002`; `git rev-list --count 6cd6b53c5..HEAD` is 4.
- Acceptance: `gameInstallDepot.ts` awaits `markSteamNativeInstallStarted` before `downloadSteamDepots`; `steamlibResume` row has `deletedBy: 90`; the four writer modules hold no `steamLibraryStore.set` and no mirror `set`/`delete`/`clear` (`git grep` exit 1); `breadcrumbAppIsFullyInstalledOnDisk` absent from `src` outside the gate's own forbidden list; each of the five shims has a schedule row with `deletedBy: 90`.
- Plan verification: `pnpm exec jest src/backend/storeManagers/steam src/backend/sidecar src/backend/__tests__/oracle src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts` (315 suites pass, `valveClient` the one known failure); wider `src/backend/__tests__ src/backend/testUtils src/common` (163 pass, the two known failures); `pnpm codecheck` clean; `pnpm lint` production PASS and tests scope clean after the last fix (the one error was an unused import, fixed and re-linted on the touched files); `pnpm find-deadcode` PASS; `npx prettier --check` over every written path and `src/backend/storeManagers/steam/__tests__/` clean.
