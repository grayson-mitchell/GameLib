---
phase: 100-game-page-without-the-menu
plan: 16
subsystem: ui
tags: [themes, contrast, css, uat, gap-closure]

requires:
  - phase: 100-game-page-without-the-menu
    provides: the Phase 100 every-theme contrast describe (plan 100-01) and the + Category popover (plan 100-02)
provides:
  - The + Category popover is painted with the modal surface token
  - Every-theme contrast cases for the popover text, hint and input outline
  - UAT item 21, a light-theme walk (Nord Light and GameLib Light), pending
affects: [100 UAT test 12, 100 UAT test 21, gap G-100-12]

actuals:
  tokens: 2101
  tasks: 2
  commits: 3
commits: 3
plan_head_before: fa6c809b1f5d239dbb394339c5df78707a336bb9
plan_head_after: 19f0cab4d30136a580fa681633ece106d14af169

tech-stack:
  added: []
  patterns:
    - "A floating surface pairs --modal-background with the body text tokens; nav-chrome surfaces pair with the navbar text tokens"

key-files:
  created: []
  modified:
    - src/frontend/screens/Game/GamePage/components/LeftCard/index.css
    - src/frontend/components/UI/NavShell/__tests__/themeTokens.test.ts
    - .planning/phases/100-game-page-without-the-menu/100-HUMAN-UAT.md

key-decisions:
  - "The popover surface is --modal-background; its text, hint and outline tokens are unchanged"
  - "UAT item 21 walks GameLib Light as well as Nord Light, since the app now has two light themes"

requirements-completed: [D-15, D-22]

coverage:
  - id: D1
    description: "+ Category popover text and hint are at least 4.5:1 and its input outline at least 3:1 against the popover surface in all 11 built-in themes"
    requirement: D-22
    verification:
      - kind: unit
        ref: "src/frontend/components/UI/NavShell/__tests__/themeTokens.test.ts#left card + Category popover (G-100-12)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The popover and left card read correctly on screen in Nord Light and GameLib Light"
    requirement: D-15
    verification: []
    human_judgment: true
    rationale: "Appearance is adjudicated by the live theme walk (UAT item 21, pending)"

duration: 10min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 16: Light-theme + Category popover Summary

**The + Category popover now uses the modal surface, a contrast gate measures its text, hint and input outline in all 11 themes, and the live walk has a light-theme item.**

## Performance

- **Duration:** about 10 min
- **Completed:** 2026-12-27
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments

- `.categoryPopover` paints `var(--modal-background)` in place of `var(--navbar-background)`.
- 34 new cases: one non-vacuity case and 11 themes times text, hint and outline.
- UAT item 21 added as `pending`; the launch recipe names the 100-11 and 100-17 shell changes.

## Task Commits

1. **Task 1 (RED): popover contrast cases** - `0e60fae3c2` (test)
2. **Task 1 (GREEN): modal surface** - `46af36936c` (fix)
3. **Task 2: UAT item 21 and recipe** - `19f0cab4d3` (docs)

## TDD evidence

`check tdd-red-evidence` returned `RED_EVIDENCE_OK` (`target_test_failed`, 379 pass, 6 fail) for the target
`body.nord-light popover hint is >= 4.5:1 against the popover surface`. Jest has no TAP reporter, so a small
throwaway reporter outside the repo produced the TAP output. Semantic check: each failure was the planned assertion.

| Failing at RED | Ratio |
|---|---|
| nord-light hint | 2.74 |
| nord-light outline | 1.50 |
| dracula hint | 4.27 |
| dracula outline | 2.32 |
| marine outline | 2.95 |
| non-vacuity (surface token) | n/a |

## Deviations from Plan

The plan's description of the themes was out of date. Quick tasks 261122-qwk, 261122-rz8 and 261123-pnl landed after
it was written. No code rule was needed; these are adjustments to expectations and wording.

1. **11 themes, not 10.** `gamelib-light` was added, so there are 33 per-theme cases, not 30.
2. **Nord Light's chrome is no longer dark slate.** Its navbar is `#81a1c1` with dark text, so popover labels already
   passed at HEAD (4.64:1). The hint and outline still failed, so the planned fix stands. The CSS comment describes the
   current reason and not the old "stays dark" one.
3. **UAT item 21 also walks GameLib Light**, and the intro and recipe name it. "Nord light is the one light theme" is
   no longer true. GameLib Light started as the earlier Nord Light, but its chrome is now light.
4. **Amendment applied:** `pnpm jest-mock-ceiling` replaced the deleted `backend-di-ceilings`; the recipe drops the
   sidecar sentence.

## Checks

- `themeTokens.test.ts` and `leftCardSource.test.ts`: 418 passed.
- `src/frontend/screens/Game` and `NavShell` suites: 97 suites, 1827 tests passed.
- `pnpm jest-mock-ceiling`: PASS (582 calls in 149 files). `pnpm codecheck`: exit 0.
- Scoped prettier check on the CSS and test files: clean. UAT parser check: `uat ok`.

## Issues Encountered

None.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

UAT item 21 is waiting for `/gsd-verify-work 100`. STATE.md and ROADMAP.md were not touched (worktree executor).
`graphify update .` was not run in this worktree.

## Self-Check: PASSED
