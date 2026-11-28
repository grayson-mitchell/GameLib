---
phase: 89-steam-library-state
plan: 03
subsystem: testing
tags: [jest, test-seam, steam-library, codemod, refactor]
status: complete

requires:
  - phase: 89-steam-library-state
    provides: D-01 (no Steam test writes the library Map directly) and the RESEARCH finding 10 census of writers
provides:
  - "steamLibraryTestHandle and createTestSteamLibraryState: the one test seam that writes the Steam library"
  - "33 Steam and sidecar suites seeded through it, with unchanged assertions and unchanged pass counts"
affects: [89-15]

actuals:
  tokens: 11507
  tasks: 2
  commits: 2
plan_head_before: 1a7f454a36a8ff3b61ae141f2a498d2fd23a049d
plan_head_after: ba1937f8305010114b6fe37e44b2df6532a8419a

tech-stack:
  added: []
  patterns:
    - "Tests seed the Steam library through steamLibraryTestHandle(libraryState) or createTestSteamLibraryState(entries), never through libraryState.library"

key-files:
  created:
    - src/backend/testUtils/steamLibrarySeed.ts
    - src/backend/testUtils/__tests__/steamLibrarySeed.test.ts
  modified:
    - src/backend/storeManagers/steam/__tests__/library.test.ts
    - src/backend/storeManagers/steam/__tests__/games.test.ts
    - src/backend/sidecar/__tests__/installFlows.test.ts
    - src/backend/sidecar/__tests__/settingsFlows.test.ts
    - "29 further suites under src/backend/storeManagers/steam/__tests__ (listed in the pass-count table)"

key-decisions:
  - "The handle's set takes SteamGameInfo, the same type the Map took, so no existing call site loosened; only createTestSteamLibraryState accepts Partial<SteamGameInfo>, because the hand-built fakes only filled the fields the code under test reads"
  - "The three multi-line fakes (bridgeWaitNotice, playAdoption, gameMetadata.rust) were converted by hand, although the plan's verify grep only matches the single-line form; D-01 covers them"
  - "installFlows and settingsFlows type their handle as SteamLibraryTestHandle instead of Map<string, GameInfo>"

patterns-established:
  - "89-15 changes one helper: steamLibraryTestHandle's set, delete and clear reroute to the read-only mirror's test seeding; no suite changes"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "steamLibraryTestHandle and createTestSteamLibraryState delegate to today's Map and are pinned by their own test"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/testUtils/__tests__/steamLibrarySeed.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every Steam and sidecar suite seeds the library through the helper, with the same pass count per file as at HEAD"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "pnpm exec jest src/backend/storeManagers/steam/__tests__ src/backend/sidecar/__tests__ (234 files, per-file counts compared against a HEAD baseline, 0 differences)"
        status: pass
      - kind: other
        ref: "git grep for libraryState.library.(set|delete|clear)( and libraryState: { library: new Map outside the allowed files prints nothing"
        status: pass
    human_judgment: false

duration: 25min
completed: 2026-11-28
---

# Phase 89 Plan 03: Steam Library Test Seam Summary

**Every Steam test writes the in-memory library through `steamLibraryTestHandle` / `createTestSteamLibraryState`, delegating to today's Map, so 89-15 can make the production library a read-only mirror by changing one helper.**

## Performance

- **Duration:** about 25 min (the start time was not captured, so this is an estimate)
- **Completed:** 2026-11-28
- **Tasks:** 2 (one tracer, one auto)
- **Files modified:** 35 (2 created, 33 modified)

## Accomplishments

- `src/backend/testUtils/steamLibrarySeed.ts` exports `SteamLibraryTestHandle`, `steamLibraryTestHandle` and `createTestSteamLibraryState`. No jest APIs, no timers. Reads and writes both delegate to `libraryState.library`.
- `steamLibrarySeed.test.ts` (9 tests) pins that a set is visible through the state's own `library.get`, `delete` and `clear` work, iteration is insertion order through `keys`, `values`, `entries`, `forEach` and the iterator, two states never share entries, and `createTestSteamLibraryState` returns a state with the given entries and a working limiter.
- 32 suites converted by a scratchpad codemod (aliases, direct `set`/`delete`/`clear`, single-line fakes) plus hand fix-ups for the three multi-line fakes, `gameMetadata.rust` and the two sidecar suites whose handle was typed `Map<string, GameInfo>`. The codemod script lives in the scratchpad and is not committed.
- No assertion changed: the diff touches no `expect(` line. Typecheck, eslint (errors only) and scoped prettier are clean.

## Pass counts, before and after

Baseline: `pnpm exec jest src/backend/storeManagers/steam/__tests__ src/backend/sidecar/__tests__` at HEAD `1a7f454a3`, 234 files, 6258 passed, 1 skipped. After: the same 234 files compared per file on passed, total and skipped counts, 0 differences. The converted files:

| File (under src/backend/) | Before | After |
|---|---|---|
| storeManagers/steam/__tests__/library.test.ts (Task 1) | 17 | 17 |
| sidecar/__tests__/installFlows.test.ts | 60 | 60 |
| sidecar/__tests__/settingsFlows.test.ts | 20 | 20 |
| storeManagers/steam/__tests__/adoptionStatus.test.ts | 54 | 54 |
| storeManagers/steam/__tests__/bottledSteam.test.ts | 17 | 17 |
| storeManagers/steam/__tests__/bridgeRemovalSafety.test.ts | 13 | 13 |
| storeManagers/steam/__tests__/bridgeRouteVerdict.test.ts | 4 | 4 |
| storeManagers/steam/__tests__/bridgeWaitNotice.test.ts | 8 | 8 |
| storeManagers/steam/__tests__/cancelDelete.test.ts | 32 | 32 |
| storeManagers/steam/__tests__/gameMetadata.rust.test.ts | 13 | 13 |
| storeManagers/steam/__tests__/games.test.ts | 773 | 773 |
| storeManagers/steam/__tests__/launchWithoutSteam.test.ts | 24 | 24 |
| storeManagers/steam/__tests__/library.installRoot.test.ts | 11 | 11 |
| storeManagers/steam/__tests__/library.localLibrary.test.ts | 6 | 6 |
| storeManagers/steam/__tests__/library.macArch.test.ts | 22 | 22 |
| storeManagers/steam/__tests__/library.macSteamRefresh.test.ts | 6 | 6 |
| storeManagers/steam/__tests__/library.refresh.rust.test.ts | 7 | 7 |
| storeManagers/steam/__tests__/library.refresh.test.ts | 42 | 42 |
| storeManagers/steam/__tests__/library.resumeBreadcrumbs.test.ts | 4 | 4 |
| storeManagers/steam/__tests__/library.rustRefresh.test.ts | 13 | 13 |
| storeManagers/steam/__tests__/macArchKnownFix.test.ts | 12 | 12 |
| storeManagers/steam/__tests__/macArchKnownFixRouting.test.ts | 3 | 3 |
| storeManagers/steam/__tests__/playAdoption.test.ts | 17 | 17 |
| storeManagers/steam/__tests__/pollsRustBranch.acf.test.ts | 18 | 18 |
| storeManagers/steam/__tests__/pollsRustBranch.install.test.ts | 8 | 8 |
| storeManagers/steam/__tests__/pollsRustBranch.uninstallRunning.test.ts | 10 | 10 |
| storeManagers/steam/__tests__/queueHeadRevalidation.test.ts | 7 | 7 |
| storeManagers/steam/__tests__/removeCopies.test.ts | 27 | 27 |
| storeManagers/steam/__tests__/staleQueueHeadCancel.regression.test.ts | 3 | 3 |
| storeManagers/steam/__tests__/steamDirectRemovalSafety.test.ts | 14 | 14 |
| storeManagers/steam/__tests__/steamStartupKeyringDeferral.test.ts | 17 | 17 |
| storeManagers/steam/__tests__/updateDetection.exit.test.ts | 2 | 2 |
| storeManagers/steam/__tests__/updateDetection.test.ts | 13 | 13 |

`state.test.ts` was not converted: it tests `createSteamLibraryState()` itself and keeps its direct `.library.set` calls. It is the one allowed direct writer besides the helper. The two handler suites (`steamPollEventRegistration.test.ts`, `steamPollStateEventParity.test.ts`) are deleted in 89-15 and were not converted. The gog and legendary files are untouched (`git diff --stat` over the plan's two commits prints nothing for them).

## Task Commits

1. **Task 1: Tracer, the helper and library.test.ts through it** - `d69b1f66d` (test)
2. **Task 2: Every other Steam suite through the helper** - `ba1937f83` (test)

## Deviations from Plan

None - plan executed exactly as written.

The three multi-line fakes were converted although the plan's verify grep (single-line form) would not have flagged them. That is inside the plan's stated goal (D-01), so it is not a deviation.

## Issues Encountered

- A first codemod run aborted on a mangled file name (`staleQueueHeadCancel.regression`); the script is idempotent, so a second run finished the remaining five files.
- `pnpm exec jest src/backend/testUtils` (run once as a wider check) shows one failure in `testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts`: `MANIFEST.json is missing`. That oracle's golden manifest is not tracked in this checkout and the file has nothing to do with the Steam library, so it is out of scope; it is recorded in `deferred-items.md` in this phase directory.
- Four other sidecar suites (`dismissedSignInNoticesSetting`, `engineOverrideWriteGuard`, `focusRowFirstLaunchHydration`, `steamNativeInstallDefault`) mock the `steam/state` module with `{ library: new Map() }`. That is a stale module-shape mock nothing writes to, not a `libraryState` writer, so D-01 does not apply and they were left alone.

## Known Stubs

None.

## Threat Flags

None. Test-only refactor; no production code or data path changed. T-89-04 (a codemod silently weakening a test) is mitigated: per-file pass counts are tabulated above and no `expect(` line appears in the diff.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

89-15 can turn `libraryState.library` into a read-only mirror by rerouting `steamLibraryTestHandle`'s `set`, `delete` and `clear` (and `createTestSteamLibraryState`, which seeds through them). Only `state.test.ts` and the two to-be-deleted handler suites still write the Map directly.

## Self-Check: PASSED

- `src/backend/testUtils/steamLibrarySeed.ts` and `src/backend/testUtils/__tests__/steamLibrarySeed.test.ts` exist.
- Commits `d69b1f66d` and `ba1937f83` are ancestors of HEAD.
- Task 1 and Task 2 acceptance criteria re-run: pass.

---
*Phase: 89-steam-library-state*
*Completed: 2026-11-28*
