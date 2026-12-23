---
phase: 99-sidecar-deletion
plan: 13
subsystem: testing

requires:
  - phase: 99-sidecar-deletion
    provides: "99-07 to 99-12: tests and data moved out of src/backend; 99-02: the 124-row test ledger"
provides:
  - "src/backend does not exist; jest runs five projects"
  - "99-TEST-BASELINE.md with a fate for all 124 rows and totals that reconcile"
  - "no high npm advisory in the production audit"

actuals:
  tokens: 55658
  tasks: 3
  commits: 5
plan_head_before: 9668240b90b0e68d9100a6f5940f6981efe94531
plan_head_after: b860607032

tech-stack:
  added: []
  patterns: []

key-files:
  created: []
  modified:
    - jest.config.js
    - eslint.config.mjs
    - vite.config.ts
    - knip.jsonc
    - package.json
    - pnpm-lock.yaml
    - meta/gameInfoNarrowingCeiling.cjs
    - meta/__tests__/sidecarBackendAbsent.test.ts
    - meta/__tests__/rustSourceRules.test.ts
    - src/common/types/sidecarTransport.ts
    - .planning/phases/99-sidecar-deletion/99-TEST-BASELINE.md

key-decisions:
  - "Audit fix by two pnpm.overrides entries (axios, domutils); `pnpm update` rewrote unrelated @babel and rollup locks and was discarded"
  - "Relocked with a 7-day minimum release age, so axios is 1.22.0 and not 1.23.0, which was two days old"
  - "GameInfo narrowing floor 525 -> 512 (569 files scanned)"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "src/backend is gone and no build, lint, test or dead-code configuration reads it"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/sidecarBackendAbsent.test.ts; pnpm codecheck, lint, find-deadcode"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every test file that stood under src/backend has a fate and the totals add up"
    requirement: RET-03
    verification:
      - kind: other
        ref: "99-TEST-BASELINE.md '## Reconciliation'; per-file and per-name comparison with a run at 9b501f1c06"
        status: pass
    human_judgment: false

duration: 43min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 13: Delete the rest of src/backend and close the test ledger Summary

**`src/backend` is deleted (17 files), no configuration reads it, `pnpm find-deadcode` is green again, and the test ledger reconciles: 16257 - 3091 - 11 + 137 + 51 = 13343.**

## Performance

- **Duration:** 43 min (2026-12-23T18:53:48Z to 19:36:26Z)
- **Tasks:** 3
- **Files:** 41 changed, 291 insertions, 3153 deletions (before this summary)

## Task Commits

1. **Task 1 (tracer): the tree goes** - `c7f5fde286`
2. **Task 2: ratchets, dead-code config, leftovers** - `b4e9f38ce5`
3. **Orchestrator item: npm audit** - `13eecff500`
4. **Task 3: ledger** - `cb2d477af7`
5. **Follow-up: a test that started from `src/backend`** - `b860607032`

## Verification

| Check | Result |
| --- | --- |
| `git ls-files src/backend` | empty |
| `jest --listTests` | 660 files, five projects, none under `src/backend` |
| jest Meta | 173 suites (2 skipped); 4694 passed, 29 skipped, 0 failed |
| jest Common, Frontend, Preload, Relay | 487 suites; 8620 passed, 0 failed |
| `signMachOResources` alone, after `b860607032` | 38/38 |
| `pnpm codecheck`, `pnpm lint` | exit 0; both lint ceilings PASS |
| `pnpm find-deadcode` | PASS, 298 baselined findings, none new |
| `gameinfo-narrowing-ceiling` | PASS, 569 files scanned |
| `jest-mock-ceiling` | PASS, 582 calls in 149 files |
| `check:ipc-contract`, `planning-gates` | up to date; 12/12 |
| `pnpm exec vite build` | built |
| `pnpm audit --prod --audit-level high` | exit 0, 4 moderate |
| `npx prettier --check .` | clean (`.planning` is ignored, so the ledger and this file have no format check) |
| Ledger verify | 124 rows with a fate, reconciliation present, no missing `moved to` path |

The full jest run was two invocations (Meta alone, then the other four), not one `pnpm exec jest`.

The first Meta run had 33 failures in four suites (`downloadHelperBinaries`, `shimAbiGate`, `wireExtendedCompile`,
`msvcCallbackBaseLayout`). The fresh worktree lacked the gitignored `public/bin/.release_tags` and the pinned zig, and the zig download
overran the hook timeout. With both copied from the main checkout the four suites passed (91/91) and the whole project passed.

Test names were also compared before and after for all 85 moved files, against a run of those files at the baseline commit. The only
differences are the single cases the ledger names (-1 in `quitTeardownWiring`, -2 in `ipcDomainCensus`, +1 in `bridgeAllowlist`).

## History comments that still say `src/backend`

The acceptance grep also prints these, all left as they are:

- `meta/gameInfoNarrowingCeiling.cjs` (the floor comment) and `meta/jestMockCeiling.cjs` (what 99-02 removed).
- `src-tauri/crates/*/tests/fixtures/**` (recorded goldens and their provenance; 99-14 owns `src-tauri`).
- `.claude/skills/spike-findings-gamelib/sources/**` and `.planning/**` (spike and milestone snapshots).

## Deviations from Plan

**1. [Rule 3] `meta/__tests__/rustSourceRules.test.ts` had `src/backend` as a rule root.** Removed in `c7f5fde286`.

**2. [Rule 1] Two comments named moved tests as if still there** (`meta/sidecarStartupSmoke.cjs`,
`meta/fixtures/tray-set-icon-wire-args.json`). Repointed. `signMachOResources` used `src/backend` as its "subdirectory" case; it now
uses `src/frontend` (`b860607032`).

**3. Already done before this plan:** `scripts/verify-branding.cjs` went in `7f69d3b51f` (92.1). Only its two knip globs were left.

**4. Plan text:** the ledger has 124 rows, not 125, so the verify was run with 124. `sharedBridgeBottleRetired` had no second skip to
remove, and `runnerLiteralSelectors.test.ts` needed no change.

**5. Test-name comparison and baseline re-run (beyond the plan).** The reconciliation needed a per-file "before" for the other projects,
so Common, Frontend and Meta were run again at `9b501f1c06` in a scratch clone, since removed. They gave 11060 tests, equal to the ledger.

## Open items

- **`.claude/skills/gamelib-conventions/SKILL.md` names dead paths:** `src/backend/testUtils/fakeHomeProfile.ts` (now
  `meta/testUtils/fakeHomeProfile.ts`), `src/backend/__tests__/fakeHomeIsolation.test.ts` (now `meta/__tests__/`) and
  `jest.setupContainment.ts` (deleted). No plan in this phase names that file. It was not edited.
- **`.github/copilot-instructions.md`** still describes `src/backend`. 99-17 rewrites it.
- **Audit:** CI Round 1 showed four high advisories including `plist`. Today's audit shows three, with no `plist`, both before and after
  this change. `plist` is used only by `meta/__tests__/signMachOResources.test.ts` but sits in `dependencies`.
- **`graphify update .` was not run:** the worktree has no `graphify-out/`. Run it in the main checkout after the merge.

## Next Phase Readiness

A branch that still imports a `backend/...` path will fail `codecheck` after merging; fix the import to the new location.
`meta/__tests__/sidecarBackendAbsent.test.ts` now fails on any tracked file under `src/backend`, tests included; 99-15 renames it.

## Self-Check

## Self-Check: PASSED

The five commits are ancestors of HEAD, the named files exist and `git ls-files src/backend` is empty.
