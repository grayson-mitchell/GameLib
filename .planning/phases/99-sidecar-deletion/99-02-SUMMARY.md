---
phase: 99-sidecar-deletion
plan: 02
subsystem: testing
tags: [jest, ratchet, ci, pre-push, log-redaction, baseline]

requires:
  - phase: 98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate
    provides: the sidecar backend deletion that left these ratchets with almost no subject
provides:
  - 99-TEST-BASELINE.md, per-project and per-file test counts at 9b501f1c06
  - pnpm jest-mock-ceiling (src/frontend, src/preload, src/common), in the hook and in lint.yml
  - logSecretGate over DEFAULT_SCOPE_ROOTS, .ts and .tsx
  - no file-count floor over src/backend or src/ left, so tests can move out of src/
affects: [99 wave 3 move plans, 99-13]

actuals:
  tokens: 48427
  tasks: 3
  commits: 4
plan_head_before: 9b501f1c060df58f797be9166a69d290b9a59db9
plan_head_after: b30598b88507e6360880702699cd241e30b2d51b

tech-stack:
  added: []
  patterns:
    - "A scope-walking gate refuses each empty root, so one root cannot hide behind the others"

key-files:
  created:
    - .planning/phases/99-sidecar-deletion/99-TEST-BASELINE.md
    - meta/jestMockCeiling.cjs
    - meta/__tests__/jestMockCeiling.test.ts
  modified:
    - meta/logSecretGate.ts
    - meta/__tests__/logSecretGate.test.ts
    - src/frontend/screens/Game/GamePage/actions/cloudSync.ts
    - src/frontend/screens/Game/GamePage/actions/__tests__/cloudSync.test.ts
    - meta/__tests__/gameInfoNarrowingWiring.test.ts
    - meta/__tests__/runnerLiteralSelectors.test.ts
    - meta/gameInfoNarrowingCeiling.cjs
    - src/backend/testUtils/censusFloor.ts
    - eslint.config.mjs
    - package.json
    - pnpm-lock.yaml
    - .husky/pre-push
    - .github/workflows/lint.yml
  moved:
    - "meta/backendDiCeilings/*.json (14 shards) -> meta/jestMockCeilings/, contents unchanged"
    - "meta/__tests__/backendDiCeilingsWiring.test.ts -> meta/__tests__/jestMockCeilingWiring.test.ts"
    - "meta/backendDiCeilings.cjs -> meta/jestMockCeiling.cjs (rewritten)"
    - "meta/__tests__/backendDiCeilings.test.ts -> meta/__tests__/jestMockCeiling.test.ts (rewritten)"
  deleted:
    - .dependency-cruiser.cjs
    - meta/__tests__/boundaryGates.test.ts
    - meta/__tests__/boundaryWiring.test.ts
    - meta/__tests__/steamLineCeiling.test.ts
    - meta/__tests__/steamLineCeilingWiring.test.ts
    - meta/steamLineCeiling.cjs
    - meta/steamLineCeilingBaseline.json
    - meta/backendDiCeilings/_root.json
    - src/backend/__tests__/moduleStateCensus.test.ts

key-decisions:
  - "The GOG save sync logs a fixed sentence instead of gogdl's output, so logSecretGate has no exemption"
  - "logSecretGate reads .tsx as well as .ts; the floor is 618 (95% of 650 files)"

patterns-established:
  - "Renderer log calls are scanned by logSecretGate; Rust log lines are not"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "Test baseline: six projects and 124 src/backend test files, no failed test"
    requirement: "RET-03"
    verification:
      - kind: other
        ref: ".planning/phases/99-sidecar-deletion/99-TEST-BASELINE.md (jest --json reports)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The jest.mock ratchet stands on its own as pnpm jest-mock-ceiling, 582 calls in 149 files"
    requirement: "RET-03"
    verification:
      - kind: unit
        ref: "meta/__tests__/jestMockCeiling.test.ts and jestMockCeilingWiring.test.ts"
        status: pass
      - kind: other
        ref: "pnpm jest-mock-ceiling"
        status: pass
    human_judgment: false
  - id: D3
    description: "Import boundary and Steam line limit retired with scripts, hook lines, CI steps and tests"
    requirement: "RET-03"
    verification:
      - kind: unit
        ref: "meta/__tests__/gameInfoNarrowingWiring.test.ts (seven checks, in order)"
        status: pass
    human_judgment: false
  - id: D4
    description: "logSecretGate scans renderer, preload and common code; a GOG save sync no longer logs raw output"
    requirement: "RET-03"
    verification:
      - kind: unit
        ref: "meta/__tests__/logSecretGate.test.ts"
        status: pass
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/actions/__tests__/cloudSync.test.ts"
        status: pass
    human_judgment: false

duration: 55min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 02: Baseline and backend ratchets Summary

**The "before" test count is on disk, the one live ratchet is now `jest-mock-ceiling`, two backend-only gates are gone, and `logSecretGate` watches the renderer, preload and common code.**

## Performance

- **Duration:** about 55 min
- **Started:** 2026-12-23T07:00:28Z
- **Tasks:** 3 of 3

## Task Commits

1. **Task 1 (tracer): baseline and jest.mock ratchet** - `5752b6fa60` (refactor)
2. **Task 2: import boundary and Steam line limit retired** - `583af6907d` (chore)
3. **Task 3 (tdd) RED** - `f90d950caa` (test)
4. **Task 3 (tdd) GREEN** - `b30598b885` (feat)

The tracer verify was re-run after its commit and passed before Task 2 started. No refactor commit.

## TDD record (Task 3)

- **RED:** three gate tests (default roots, `.tsx` scanned, file floor) and one `cloudSync` test failed on their assertions. `gsd_run check tdd-red-evidence` answered `RED_EVIDENCE_OK` for both reports (a scratch TAP reporter transcribed jest's results; no TAP or JUnit reporter is installed).
- **semanticAssessment:** the floor test received 24 where it needs 618, and the `cloudSync` test saw no fixed log sentence. The `.tsx` and empty-root cases at RED failed or passed through a missing `src/backend` in the scratch repo, so they are not the evidence relied on.
- **GREEN:** gate 60/60, `cloudSync` 10/10.

## Verification

| Check | Result |
| --- | --- |
| `codecheck`, `prettier`, `i18n --fail-on-update`, `find-deadcode`, `gameinfo-narrowing-ceiling` | exit 0 |
| `jest-mock-ceiling` | PASS, 582 calls in 149 files |
| `jest-mock-ceiling` with one `jest.mock` added to `engineDownloadLabel.test.ts` | exit 1 (`grew: ... 2 > baseline 1`), then reverted |
| `planning-gates` | 12/12 |
| `lint` | **exit 1**, one error in a file this plan did not change (see Issues) |
| Backend | 123 suites; 4779 passed, 1 skipped |
| Meta | 93 passed, 2 skipped suites; 2826 passed, 28 skipped |
| Frontend (on its own) | 425 suites; 7259 passed |

Against the baseline: Backend is down by `moduleStateCensus` only (7 tests). Meta is down from 3006 to 2854 tests, all in the retired or rewritten files. Preload, Common and Relay were not re-run; nothing they read changed.

## Deviations from Plan

**1. Ledger has 124 rows, not 125.** Quick 261223-nv7 (`d8bef8ec52`) deleted `seamBranchParity.test.ts` after the plan was measured. The verify's `-eq 125` was run as `-eq 124`.

**2. The pre-existing red named in the plan was already fixed** (`25f3f946aa`); `shellLogCategoryOnly` passed 45/45. No commit for it and `game_control_native.rs` is unchanged.

**3. [Rule 3] Files outside the task lists that the rename broke or falsified.** `gameInfoNarrowingWiring.test.ts` pinned the old hook name (changed in Task 1). Comments in `censusFloor.ts`, `eslint.config.mjs` and `gameInfoNarrowingCeiling.cjs` described removed checks. The ESLint rule itself is unchanged.

**4. [Rule 3] The plan's two requirements on the old hook chain conflicted.** It asked to keep the historical chain string, and its verify grep forbids the `boundaries` and `steam-line-ceiling` words that string held. `PRE_78_CHAIN` is now built from `EXPECTED_ORDER`; the near-miss still shows an `&&` chain hiding later checks.

**5. [Rule 2] Two ESLint wiring cases moved.** `boundaryWiring.test.ts` was also the only pin that the runner-literal ban is enforced at `error`. They are now in `runnerLiteralSelectors.test.ts`.

**6. [Rule 2] `logSecretGate` also reads `.tsx`.** The plan's 299 files counted `.ts` only, which skips 351 renderer `.tsx` files (T-99-14, high). With them: 650 files, the same single violation, no exemption. Each default root must also match at least one file. Committed in `b30598b885`.

**7. One grep hit remains by intent.** `src/backend/__tests__/storeHostPortComplete.test.ts:108` pins the already-deleted path `meta/backendDiCeilings/storeVersioning.json`; the old name is what a restore would bring back.

The lockfile diff adds one line, `optional: true` on the existing `resolve` entry, and no package.

## Issues Encountered

- **Lint is red at the base commit:** `src/frontend/state/__tests__/SteamRequestNotice.test.ts:259`, `no-unnecessary-type-assertion`, from `4fb9129beb`. Out of scope, not fixed. It fails the pre-push hook and the CI lint step.
- **Two full runs failed under load and passed on their own.** Baseline Meta: 8 tests (`shimAbiGate` `zig` spawn errors, and the gitignored `public/bin/.release_tags` missing from the fresh worktree, copied from the main checkout). Final Frontend: 16 tests in `steamLoginPollLifecycle.test.tsx`.
- **`.husky/post-checkout` runs `pnpm i` and `download-helper-binaries`** on any `git checkout`, including a single-file revert.

## Notes for later plans

- The ratchet no longer counts `src/backend`. A test moved into `src/frontend` with `jest.mock` calls needs a shard entry; one moved into `meta/` is not counted.
- `meta/` tests still import `src/backend/testUtils/fakeHomeProfile`, including the new `jestMockCeiling.test.ts` (99-13).

## Next Phase Readiness

Ready for the move and delete plans.

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-23*

## Self-Check: PASSED

The four task commits are ancestors of HEAD and the created files exist.
