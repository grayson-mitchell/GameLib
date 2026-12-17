# Phase 93: deferred items

- **`store.oracle.test.ts` is red** (found during 93-17, not caused by it).
  `src/backend/testUtils/downloadQueueOracle/__tests__/store.oracle.test.ts`, case "has cases at or above the floor, and
  the MANIFEST agrees", asserts that `tests/fixtures/golden/store/deltas.json` is `{}`. Commit `87695fa100` (93-13) wrote a
  delta into that file when it keyed the finished history on app name and runner, and did not update the assertion. It is
  outside `src/backend/__tests__` and `src/backend/sidecar`, so the usual pre-commit jest run does not reach it. 93-18
  should either drop the assertion with the TS oracle or make it accept the recorded delta.
- **`pnpm backend-di-ceilings` is red** (found during 93-21, not caused by it: neither test file nor its baseline is touched
  by 93-21). `storeManagers/steam/__tests__/downloadHandOff.test.ts` has 5 `jest.mock` sites and no baseline entry, and
  `meta/backendDiCeilings/sidecar-tests-flows-2.json` still lists `downloadQueueFlows.test.ts`, which 93-17 left with no sites.
- **`pnpm find-deadcode` has three findings that predate 93-21**: `hostSteamDepotOs` (`steam/gameRequirements.ts`),
  `sideloadGameInfoFixture` (`testUtils/gameInfoFixtures.ts`) and `DownloadQueueInfo` (`downloads/queueClient.ts`). Each has
  the same references at 93-21's base `43eaf14de0`.
