---
phase: 100-game-page-without-the-menu
plan: 15
subsystem: ui
tags: [game-page, left-card, css, source-gates, gap-closure]

requires:
  - phase: 92.2-25
    provides: Task 1 of this plan (G-100-9), the sideload badge size rule and the grid items' min-width floor, commit 1086ee6eda
provides:
  - Left card body order is title row and heart, category row, store/developer/genre row, notices, About (D-23, G-100-1)
  - The sketch reference and UAT item 1 describe that order
affects: [game-page, 100-HUMAN-UAT re-run]

tech-stack:
  added: []
  patterns: []

key-files:
  created: []
  modified:
    - src/frontend/screens/Game/GamePage/index.tsx
    - src/frontend/screens/Game/GamePage/index.css
    - src/frontend/screens/Game/GamePage/__tests__/gamePageActionDock.test.ts
    - .claude/skills/sketch-findings-gamelib/references/game-page.md
    - .planning/phases/100-game-page-without-the-menu/100-HUMAN-UAT.md

key-decisions:
  - "Task 1 (G-100-9) was not re-run: 92.2-25 had already applied it at 1086ee6eda"

patterns-established: []

requirements-completed: [D-01, D-15, D-16, D-23]

duration: 3min
completed: 2026-12-27
status: complete

actuals:
  tokens: 838
  tasks: 1
  commits: 2
commits: 2
plan_head_before: 22eb3826906a8583a270bd3310b138cedd9c7154
plan_head_after: d0a390a57e17310d73764d06852dd1486d2d4236
---

# Phase 100 Plan 15: Title-first left card Summary

**The game page's left card now leads with the title and heart, then the category chips, then the store/developer/genre row (D-23)**

## Performance

- **Duration:** about 3 min (from dependency install to this summary)
- **Completed:** 2026-12-27
- **Tasks:** Task 2 run here; Task 1 done elsewhere
- **Files modified:** 5

## Accomplishments

- `.titleRow` and `LibraryRow` moved above `.gameMeta` inside `.mainInfoBody`. The elements are unchanged, including the h1's `art_logo ? 0 : 1` opacity.
- `.gameMeta` got `margin-top: var(--space-sm)` so it does not butt against the chips.
- The L6 order test now pins the new order and the h1 opacity expression.
- `game-page.md` (§1 and the left card HTML head) and UAT item 1's `expected:` line describe the new order. Item 1's `result:` stays `issue` for the operator's re-run.

## Task Commits

1. **Task 1 (G-100-9): done elsewhere** by plan 92.2-25, commit `1086ee6eda` (confirmed an ancestor of HEAD). The tree has the single `& > img` rule, two `min-width: 0` declarations and the two specs.
2. **Task 2 (G-100-1, D-23)**
   - RED: `8cf2efc1ba` (test)
   - GREEN: `d0a390a57e` (feat)

No refactor commit was needed.

## TDD evidence

`gsd_run check tdd-red-evidence` returned `RED_EVIDENCE_OK` (15 tests, 14 passed, 1 failed: the new L6 test). The classifier does not read Jest's default output, so a temporary reporter wrote Jest's own results as TAP; the reporter and record were removed afterwards. Semantic check: the failure was the needle-position assertion, because `gameMeta` preceded `titleRow`.

## Verification

| Check | Result |
| --- | --- |
| gamePageActionDock, leftCardSource, themeTokens | 3 suites, 399 tests passed |
| All `src/frontend/screens/Game` suites | 66 suites, 1002 tests passed |
| `pnpm codecheck` | exit 0 |
| `pnpm lint` | exit 0, 0 errors, 238 warnings, both ceilings PASS |
| Order check over `index.tsx` | exit 0 |
| UAT parser check | `uat ok` (20 items, item 1 ends `D-23)`, result still `issue`) |
| Sketch reference greps | head order 1, `D-23` 1 |
| Scoped `prettier --check` (3 source files) | clean |

The UAT file and `game-page.md` are prettier-ignored, so they got the parser and grep checks instead.

## Decisions Made

None beyond the plan.

## Deviations from Plan

None in Task 2. Task 1 was skipped, as the plan's overlap note directs.

`graphify update .` was not run: this worktree has no `graphify-out/`.

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

The layout is proven by source gates only; the app was not started. The operator still has to re-run UAT test 1 (title order, with and without an art logo) and test 9 (sideloaded game) through `/gsd-verify-work 100`.

## Self-Check: PASSED

The six files and three commits named above exist.
