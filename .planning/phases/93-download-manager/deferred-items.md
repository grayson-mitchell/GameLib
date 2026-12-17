# Phase 93: deferred items

- **`store.oracle.test.ts` is red** (found during 93-17, not caused by it).
  `src/backend/testUtils/downloadQueueOracle/__tests__/store.oracle.test.ts`, case "has cases at or above the floor, and
  the MANIFEST agrees", asserts that `tests/fixtures/golden/store/deltas.json` is `{}`. Commit `87695fa100` (93-13) wrote a
  delta into that file when it keyed the finished history on app name and runner, and did not update the assertion. It is
  outside `src/backend/__tests__` and `src/backend/sidecar`, so the usual pre-commit jest run does not reach it. 93-18
  should either drop the assertion with the TS oracle or make it accept the recorded delta.
