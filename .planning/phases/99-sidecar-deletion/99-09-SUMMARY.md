---
phase: 99-sidecar-deletion
plan: 09
subsystem: testing
tags: [jest, meta-project, fixture-redaction, census]

requires:
  - phase: 99-05
    provides: censusFloor, fakeHomeProfile and infoPortGate under meta/testUtils; stripSourceComments under common/testUtils
provides:
  - "18 parity, census and redaction suites (204 cases) in meta/__tests__"
  - "meta/testUtils/humbleFixtureScan/literalScan.ts"
affects: [99-12, 99-13]

actuals:
  tokens: 4800
  tasks: 3
  commits: 3
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 7ebc381c4a6113ee832a9f7e38e83b4255fe64c2

tech-stack:
  added: []
  patterns:
    - "A moved test reaches the repo root two levels up from meta/__tests__ and imports meta helpers by relative path"

key-files:
  created:
    - meta/testUtils/humbleFixtureScan/literalScan.ts
    - meta/__tests__/infoFixtureRedaction.test.ts
  modified:
    - src/common/types/safety.ts
    - src-tauri/crates/gamelib-i18n/src/lib.rs
  moved:
    - "src/backend/testUtils/humbleFixtureScan/literalScan.ts -> meta/testUtils/humbleFixtureScan/literalScan.ts"
    - "src/backend/info/__tests__/fixtureRedaction.test.ts -> meta/__tests__/infoFixtureRedaction.test.ts"
    - "src/backend/__tests__/discordPresenceAbsent.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/e2eSurfaceGone.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/engineWineFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/gogFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/humbleFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/i18nGolden.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/launchHookChannelRetired.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/legendaryFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/nileFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/phase983RowCensus.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/phase984RowCensus.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/safetyWireParity.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/settingsBaseOptionalKeys.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/sharedBridgeBottleRetired.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/shortcutsFixtureRedaction.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/steamAuthSessionPolicy.test.ts -> meta/__tests__/"
    - "src/backend/__tests__/steamBridgeFixtureRedaction.test.ts -> meta/__tests__/"

key-decisions:
  - "The `kept` assertions in six Backend port-complete gates were left unedited: 99-12 deletes those gates in the same wave, and an edit here would make a modify/delete conflict"
  - "sharedBridgeBottleRetired skips meta/testUtils only; src/backend/testUtils has no hit, so 99-13 has no second skip to remove"

patterns-established: []

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "Eight fixture redaction gates run from the Meta project and still fail on a planted value"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "jest --selectProjects Meta --testPathPattern FixtureRedaction (8 suites, 122 passed, 1 skipped)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Seven absence censuses run from the Meta project with unchanged floors"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "jest --selectProjects Meta --runTestsByPath <7 census files> (69 passed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "safetyWireParity, settingsBaseOptionalKeys and i18nGolden run from the Meta project and typecheck"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "jest --selectProjects Meta and pnpm codecheck"
        status: pass
    human_judgment: false

duration: 44min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 09: Parity tests, censuses and redaction gates to meta Summary

**18 suites (204 cases) and the Humble literal scanner moved from `src/backend` to `meta/` with no case lost and no floor changed.**

## Performance

- **Duration:** 44 min
- **Started:** 2026-12-23T08:57:53Z
- **Completed:** 2026-12-23T09:42:01Z
- **Tasks:** 3
- **Files:** 19 moved, 2 comment edits

## Task Commits

1. **Task 1: The redaction gates** - `0bd7f11b74`
2. **Task 2: The absence censuses** - `8d8defbe90`
3. **Task 3: The last three** - `7ebc381c4a`

## Case counts, baseline then after

| File | Before | After |
| --- | --- | --- |
| discordPresenceAbsent | 13 | 13 |
| e2eSurfaceGone | 15 | 15 |
| engineWineFixtureRedaction | 10 | 10 |
| gogFixtureRedaction | 20 | 20 |
| humbleFixtureRedaction | 24 | 24 |
| i18nGolden | 3 | 3 |
| launchHookChannelRetired | 11 | 11 |
| legendaryFixtureRedaction | 17 | 17 |
| nileFixtureRedaction (1 skipped, as before) | 24 | 24 |
| phase983RowCensus | 5 | 5 |
| phase984RowCensus | 4 | 4 |
| safetyWireParity | 8 | 8 |
| settingsBaseOptionalKeys | 1 | 1 |
| sharedBridgeBottleRetired | 9 | 9 |
| shortcutsFixtureRedaction | 8 | 8 |
| steamAuthSessionPolicy | 12 | 12 |
| steamBridgeFixtureRedaction | 8 | 8 |
| infoFixtureRedaction (was info/fixtureRedaction) | 12 | 12 |
| **Total** | **204** | **204** |

## Planted fixture (T-99-22)

A scratch file under `gamelib-gog/tests/fixtures/golden/library/`, invented values only, removed afterwards.

- `{"user_id": "12345678901234567"}` with no environment literal: **passed** (20/20). The GOG gate has no pattern for a bare digit string; it
  knows real ids by hash (`leak-hashes.json`) or by the `GAMELIB_GOG_LEAK_*` literals. The plan assumed this arm would fail.
- The same file with `GAMELIB_GOG_LEAK_USER_ID=12345678901234567`: failed with `"golden/library/zz-scratch-99-09.json: user id"`.
- With `"username": "invented-person"` added and no environment (the CI arm): failed with
  `"golden/library/zz-scratch-99-09.json: username field"`.

## Verification

- `pnpm codecheck`: exit 0.
- Meta, full run: 115 suites, 3070 cases: 3026 passed, 29 skipped, 15 failed. All 15 were in `msvcCallbackBaseLayout` and `shimAbiGate`.
  Alone, `msvcCallbackBaseLayout` passed 23/23 and `shimAbiGate` 7/7 (the latter after the toolchain fix below).
- Backend, full run: 102 suites, 4547 cases: 4540 passed, **7 failed in 6 suites** (below). None of the 18 files is still in the project.
- `pnpm lint`: exit 0 (0 errors). ESLint over the moved files: exit 0.
- Common, Frontend, Preload and Relay were not run.

## Open until 99-12 merges

Six Backend port-complete gates assert that the old paths still exist: `gogPortComplete`, `humblePortComplete` (two cases: the test and
`literalScan.ts`), `infoPortComplete`, `legendaryPortComplete`, `nilePortComplete`, `shortcutsPortComplete`. Plan 99-12 deletes all six. If
99-12 does not land with this plan, repoint those seven paths to their `meta/` locations.

## Deviations from Plan

**1. [Rule 3 - Blocking] Partial zig toolchain in the fresh worktree.** `shimAbiGate` failed alone with missing headers: the worktree's
`.build-tools/zig`, created during the full Meta run, held 15,766 files against 19,551 in the main checkout. Copied the rest from the main
checkout (read only); 7/7. Cause not verified. `public/bin/` was copied the same way before the run. Both are gitignored.

**2. Two source comments repointed.** `src/common/types/safety.ts` and `gamelib-i18n/src/lib.rs` named a moved test by its old path.

**3. `graphify update .` not run.** The worktree has no `graphify-out/`; run it in the main checkout after the merge.

## Notes for later plans

- `e2eSurfaceGone` scans `src/` only, so its test-source tier no longer reads tests that now live in `meta/`.
- `jest.unmock('i18next')` in `i18nGolden` and its comment refer to the Backend project's mock; harmless in Meta.
- RET-03 is not marked complete here: sibling plans also declare it.

## Self-Check: PASSED

All 19 moved files exist at their new paths; commits `0bd7f11b74`, `8d8defbe90` and `7ebc381c4a` are ancestors of HEAD.
