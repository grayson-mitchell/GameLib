---
phase: quick-261220-gt1
plan: 01
subsystem: frontend-settings
tags: [launch-arguments, validation, i18n, shlex]
requires: []
provides:
  - 'launchOptionsQuotingProblem(text), pinned to Rust gamelib_launch split by a shared fixture'
  - 'inline quoting error under the Launch arguments field'
affects: [LauncherArgs, gamelib locale catalogue, i18n gate scope]
key-files:
  created:
    - src/frontend/helpers/launchOptionsQuoting.ts
    - src/frontend/helpers/__tests__/launchOptionsQuoting.test.ts
    - src/frontend/screens/Settings/components/__tests__/LauncherArgs.test.tsx
    - src/common/__fixtures__/launchOptionsQuotingCases.json
    - src-tauri/crates/gamelib-launch/tests/split_validity.rs
  modified:
    - src/frontend/screens/Settings/components/LauncherArgs.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - meta/i18nGateScope.json
    - meta/i18nForkTouchedFiles.json
    - meta/__tests__/genI18nGateScope.test.ts
decisions:
  - 'Quoting is checked before the %command% and env checks: it is the only one Play refuses'
  - 'Message wording makes no claim about what Play does (plan Decision for user 1)'
actuals:
  tokens: 11700
  tasks: 2
  commits: 4
plan_head_before: dc29289ad46510b3d09c7cdf6452e771e943a73d
plan_head_after: 1f615d51682e2491f026c7725e0868f82e6f8103
status: complete
completed: 2026-12-20
---

# Quick 261220-gt1: Launch argument quoting validation Summary

An unterminated quote or a trailing lone backslash in the Launch arguments field is now flagged inline as
it is typed, with a verdict tied to the Rust launch-time `split` by one fixture that jest and cargo both read.

## Commits

On branch `quick/261220-gsv-frontend` (worktree `GameLib-wt-frontend-batch`), not pushed.

| Commit | What |
| --- | --- |
| 1f2a969f1a | RED component test (4 of 11 failing before the code) |
| 6a83e08dcc | TS helper, inline error, two `gamelib:` keys, presence baseline |
| f6bd0c5abf | shared fixture (22 cases), jest test, cargo test |
| 1f615d5168 | i18n gate scope refresh for the new module |

## Verification

- LauncherArgs, fieldLabels, lintTranslations, i18nParserConfig: 72 passed.
- launchOptionsQuoting jest: 23 passed. `cargo test -p gamelib-launch --test split_validity`: passed.
- codecheck, i18n churn guard, `cargo fmt -p gamelib-launch -- --check`, prettier on the written paths: clean.
- All 22 fixture cases agreed with the Rust function, so no expected value changed.
- Not checked in the running app.

## Deviations from Plan

1. **[Rule 3 - Blocking] i18n gate scope.** The new module made the A-17 anti-rot test fail. Added
   `helpers/launchOptionsQuoting.ts` to `meta/i18nGateScope.json`, regenerated
   `meta/i18nForkTouchedFiles.json` and updated the counts (scope 361, fork-touched 487). Commit 1f615d5168.
2. **Coordinator brief over plan:** ran in the worktree, with cargo target `GameLib-frontend-target`.

## Outside this plan

Commit c066cdd782 (`fix(quick-261220-gsx)`) fixes the two `machineFillGamelib` failures. Item gsx retired
`humbleKeys.activateConfirmBody` and `activateConfirmBodyRevealed` but left their notes in
`meta/i18nTranslatorNotes.json`. The notes moved to `activateConfirmClaimBody` and
`activateConfirmFinishBody`, reworded for the new strings; no test changed.

Full jest run at c066cdd782: 1048 suites passed, 3 skipped, 0 failed; 23075 tests passed, 32 skipped.

## Known Stubs

None.

## Self-Check: PASSED
