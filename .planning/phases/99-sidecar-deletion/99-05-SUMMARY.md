---
phase: 99-sidecar-deletion
plan: 05
subsystem: testing
tags: [jest, test-helpers, relocation, fake-home, source-gates]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-02 test baseline (99-TEST-BASELINE.md) and ratchet removal
provides:
  - src/common/testUtils/stripSourceComments.ts
  - meta/testUtils/fakeHomeProfile.ts, censusFloor.ts, infoPortGate.ts
  - fake-HOME gate running in the Meta project (meta/__tests__/fakeHomeIsolation.test.ts)
  - temporary re-exports at the five old src/backend/testUtils paths (99-13 deletes them)
affects: [99-07, 99-08, 99-09, 99-10, 99-11, 99-12, 99-13, 99-15, SC5 docs]

actuals:
  tokens: 47737
  tasks: 3
  commits: 4
plan_head_before: 93140453fa940a77ec7a5c497d91c8045382fd2e
plan_head_after: 171885627154f81a880996757a7813110e2888e7

tech-stack:
  added: []
  patterns:
    - "Helpers for frontend, common and meta live in src/common/testUtils; helpers only meta needs live in meta/testUtils and are imported by relative path"

key-files:
  created:
    - src/common/testUtils/stripSourceComments.ts
    - meta/testUtils/fakeHomeProfile.ts
    - meta/testUtils/censusFloor.ts
    - meta/testUtils/infoPortGate.ts
  modified:
    - src/backend/testUtils/stripSourceComments.ts
    - src/backend/testUtils/fakeHomeProfile.ts
    - src/backend/testUtils/censusFloor.ts
    - src/backend/testUtils/infoPortGate.ts
    - src/backend/testUtils/indexed.ts
    - meta/__tests__/sidecarBackendAbsent.test.ts
    - src/backend/sidecar/__tests__/structuralContainment.test.ts
    - src/backend/__tests__/steamAuthSessionPolicy.test.ts
  moved:
    - "src/backend/__tests__/stripSourceComments.test.ts -> src/common/testUtils/__tests__/stripSourceComments.test.ts"
    - "src/backend/__tests__/fakeHomeIsolation.test.ts -> meta/__tests__/fakeHomeIsolation.test.ts"
    - "src/backend/testUtils/__tests__/censusFloor.test.ts -> meta/testUtils/__tests__/censusFloor.test.ts"
    - "src/backend/testUtils/stripSourceComments.ts -> src/common/testUtils/stripSourceComments.ts (old path kept as re-export)"
    - "src/backend/testUtils/fakeHomeProfile.ts -> meta/testUtils/fakeHomeProfile.ts (old path kept as re-export)"
    - "src/backend/testUtils/censusFloor.ts -> meta/testUtils/censusFloor.ts (old path kept as re-export)"
    - "src/backend/testUtils/infoPortGate.ts -> meta/testUtils/infoPortGate.ts (old path kept as re-export)"
  deleted: []

key-decisions:
  - "meta/testUtils/infoPortGate.ts imports the stripper by relative path, not 'common/...': knip reads the bare specifier from meta/ as an unlisted dependency"
  - "All five re-exports use export *; knip reports no new finding"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "No file in src/frontend, src/common, src/preload or meta imports any of the five helpers from src/backend"
    requirement: RET-03
    verification:
      - kind: other
        ref: "git grep for from/require/import of backend/testUtils/(five names) over the four trees: 0 matches"
        status: pass
    human_judgment: false
  - id: D2
    description: "The fake-HOME rule is enforced from the Meta project against meta/testUtils/fakeHomeProfile.ts"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/fakeHomeIsolation.test.ts (7/7; a planted spawn with env HOME turned the first case red, then removed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "sidecarBackendAbsent still fails on a new production file under src/backend and no longer fails when a listed file leaves"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/sidecarBackendAbsent.test.ts#a planted production file is reported and a planted test is not"
        status: pass
    human_judgment: false

duration: 36min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 05: Move the outside-used test helpers Summary

**The comment stripper now lives in `src/common/testUtils/`, and `fakeHomeProfile`, its enforcing gate, `censusFloor` and `infoPortGate` in `meta/`, with two-line re-exports left for the backend tests that have not moved.**

## Performance

- **Duration:** 36 min
- **Started:** 2026-12-23T08:12:08Z
- **Completed:** 2026-12-23T08:48:24Z
- **Tasks:** 3
- **Files changed:** 165

## Task Commits

1. **Task 1: stripSourceComments (tracer)** - `443fe55b01` (refactor)
2. **Fix for a Backend self-test Task 1 broke** - `f0cad1e8f7` (fix)
3. **Task 2: fakeHomeProfile and its gate** - `d5100eb06b` (refactor)
4. **Task 3: censusFloor, infoPortGate, indexed** - `1718856271` (refactor)

## Verification

Final run of all five non-relay jest projects (`--maxWorkers=9`): 15912 tests, 0 failed. `pnpm codecheck` and `pnpm lint` exit 0. `pnpm find-deadcode` PASS (299 baselined, none new). `jest-mock-ceiling` PASS (582 calls in 149 files).

| Project | Suites / tests now | Baseline | This plan's share |
| --- | --- | --- | --- |
| Backend | 120 / 4751 | 124 / 4787 | -3 suites, -29 tests |
| Common | 30 / 810 | 29 / 795 | +1 suite, +15 tests |
| Frontend | 425 / 7259 | 425 / 7259 | none |
| Preload | 12 / 226 | 12 / 226 | none |
| Meta | 97 / 2866 | 99 / 3006 | +2 suites, +12 tests |

This plan's net is -2 tests, the two removed `sidecarBackendAbsent` cases. The moved suites kept their counts (15, 7, 7). The rest of the gap to the baseline (-7 Backend, -152 Meta) is from earlier plans; it was derived by subtraction and not checked against their summaries.

Tracer gate: the Task 1 verify was re-run after its commit and passed (10893 passed, 28 skipped, 0 failed).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] structuralContainment self-test read the old stripper path**
- **Found during:** Task 2 (first run that included the Backend project; Task 1's verify does not)
- **Issue:** `prose alone does NOT trip the gate` expects the stripper's source to mention `jest.mock(` in a comment, and the old path had become a re-export.
- **Fix:** the control now reads `src/common/testUtils/stripSourceComments.ts`. The assertions are unchanged.
- **Files modified:** `src/backend/sidecar/__tests__/structuralContainment.test.ts` (not in the plan's file list)
- **Committed in:** `f0cad1e8f7`
- Between `443fe55b01` and `f0cad1e8f7` that one Backend test is red.

**2. [Rule 3 - Blocking] Relative import in infoPortGate**
- **Found during:** Task 3
- **Issue:** the plan named `common/testUtils/stripSourceComments`; knip failed with `unlisted | meta/testUtils/infoPortGate.ts | common`.
- **Fix:** relative import.
- **Committed in:** `1718856271`

**Total deviations:** 2 auto-fixed (1 bug, 1 blocking). No scope added.

## Issues Encountered

- One full run had 6 failures in `meta/__tests__/msvcCallbackBaseLayout.test.ts` (`spawn Unknown system error -88`, three projects running together). The file passed 23/23 alone, and the next two full runs passed.

## Carry-forward

- **SC5 docs plan:** `.claude/skills/gamelib-conventions/SKILL.md` still names `src/backend/__tests__/fakeHomeIsolation.test.ts` and `src/backend/testUtils/fakeHomeProfile.ts`. The new paths are `meta/__tests__/fakeHomeIsolation.test.ts` and `meta/testUtils/fakeHomeProfile.ts`.
- **99-13:** delete the five re-exports, and drop `src/backend/jest.setupContainment.ts` from `ALLOWED_TO_ASSIGN` in the moved gate. The `eslint.config.mjs` comment about production importing `testUtils/fakeHomeProfile` goes with that block.
- **99-15:** the `meta/sidecarStartupSmoke.cjs` exemption; that file's header comment still gives the gate's old path.
- Other comments with old paths (no effect on behaviour): `meta/__tests__/isTauriRemoved.test.ts`, `meta/__tests__/tarDriveLetterSafety.test.ts`, `meta/__tests__/electronAbsence.test.ts`, `src-tauri/src/tray/recent.rs`.

## Known Stubs

None.

## Self-Check: PASSED

The 12 new and re-export files exist, and commits `443fe55b01`, `f0cad1e8f7`, `d5100eb06b` and `1718856271` are ancestors of HEAD.
