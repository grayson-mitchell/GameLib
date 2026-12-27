---
phase: 100-game-page-without-the-menu
plan: 20
subsystem: ui
tags: [react, switch-row, optimistic-ui, i18n, jest]

requires:
  - phase: 100-18
    provides: the Auto-sync switch in IntegrationRows.tsx and the render harness for IntegrationRows
  - phase: 100-19
    provides: the macOS shortcut label effect in IntegrationRows.tsx
provides:
  - optimisticChecked(confirmed, pending) in actions/rowAction.ts
  - shortcut, Show in Steam and Runs for me switches that move at once and revert on failure (D-24)
  - the Runs for me busy aside ("Turning on…" / "Turning off…")
affects: [100-21, 100 UAT item 11]

actuals:
  tokens: 9121
  tasks: 2
  commits: 4
plan_head_before: cc87f1ffadecbb655a5b013d6d9aa46c57eef817
plan_head_after: a067c472ad30f3eb5d3a03f4a5259ef882e2c582

tech-stack:
  added: []
  patterns:
    - "Switch driver: checked = pending ?? confirmed; target set before the invoke, cleared in finally; confirmed set only from the answer"

key-files:
  created: []
  modified:
    - src/frontend/screens/Game/GamePage/actions/rowAction.ts
    - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
    - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts
    - src/frontend/screens/Game/GamePage/components/RunsForMeToggle.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx
    - src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts
    - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - .planning/phases/100-game-page-without-the-menu/deferred-items.md

key-decisions:
  - "The Runs for me aside follows the click-time direction (target ?? !confirmed), not the live slice, because the backend pushes runsForMeChanged before it answers"
  - "The invoke-timeout branches are wired as planned although nothing produces that string today"

patterns-established:
  - "A busy aside is never derived from the value the switch is showing"

requirements-completed: [D-01, D-12, D-18, D-24]

coverage:
  - id: D1
    description: "The shortcut switch moves at once with Adding…/Removing…, settles on the answer, snaps back with Retry on a failure or contradiction, and re-reads the disk on a timeout"
    requirement: "D-24"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/actions/__tests__/shortcutsToggle.test.ts#optimistic target (D-24)"
        status: pass
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#Switch rows (D-24) shortcuts row"
        status: pass
    human_judgment: false
  - id: D2
    description: "Show in Steam moves at once, settles or snaps back, and re-reads Steam on a timeout"
    requirement: "D-24"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#Switch rows (D-24) Show in Steam row"
        status: pass
    human_judgment: false
  - id: D3
    description: "Runs for me moves at once with Turning on…/Turning off…, snaps back with Retry on a rejection, and follows the slice on a timeout"
    requirement: "D-24"
    verification:
      - kind: unit
        ref: "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx#Switch rows (D-24) Runs for me row"
        status: pass
    human_judgment: false
  - id: D4
    description: "In the running app the knob visibly moves on click while the track pulses"
    requirement: "D-24"
    verification: []
    human_judgment: true
    rationale: "The tests inspect element props with no DOM or CSS; the app was not started. This is UAT test 11 part 3."

duration: 9min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 20: Switch rows move at once Summary

**The shortcut, Show in Steam and Runs for me switches now move on click, pulse while the call runs, and settle or snap back on what the backend answers (D-24, G-100-11b).**

## Performance

- **Duration:** 9 min
- **Started:** 2026-12-27T10:19:12Z
- **Completed:** 2026-12-27T10:28:23Z
- **Tasks:** 2
- **Files modified:** 9 source, test and catalog files

## Accomplishments

- `optimisticChecked(confirmed, pending)` gives all three drivers one rule; the confirmed value is still set only from the answer.
- A rejection or contradicting answer reverts the switch and shows the existing red text with Retry.
- Runs for me has a busy aside for the first time.

## Task Commits

1. **Task 1 (tracer): shortcut switch** - `50bc502ca7` (test), `6094d71d83` (feat)
2. **Task 2: Show in Steam and Runs for me** - `d80f481e59` (test), `a067c472ad` (feat)

The tracer gate passed: its verify was re-run after the commit (170 tests) before Task 2 began.

## TDD

- **RED, Task 1:** 15 tests failed, each on the planned behaviour (no `setPending` call, `setFailed(true)` after a timeout, the source gate, no `optimisticChecked`, the rendered row unchecked while pending).
- **RED, Task 2:** 6 tests failed (rows unchecked while pending, a failure shown after a timeout). The other new cases described behaviour that already held.
- The assessment is from reading the failures. The `tdd-red-evidence` classifier was not run (`tdd_mode` is off and this is not a `type: tdd` plan).

## Checks

- `jest src/frontend/screens/Game`: 66 suites, 1055 tests passed.
- Meta i18n suites: 236 passed, 1 skipped.
- `codecheck`, `lint` (0 errors), `find-deadcode`, `jest-mock-ceiling` (582 calls, unchanged), scoped prettier: all pass. `public/locales/en/gamelib.json` is prettier-ignored.
- All acceptance counts met.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The planned Runs for me aside would turn round mid-call**
- **Found during:** Task 2
- **Issue:** The plan derived the aside from `confirmed`. `set_runs_for_me` pushes `runsForMeChanged` before answering, so the slice flips while the row is still busy and "Turning off…" would become "Turning on…".
- **Fix:** `turningOn = target ?? !confirmed`, the direction captured at click. A test writes the slice mid-call.
- **Files modified:** RunsForMeToggle.tsx, installTabRows.test.tsx
- **Committed in:** `a067c472ad`

**2. [Amendment] `backend-di-ceilings` replaced by `jest-mock-ceiling`**, as the plan's amendment directs.

**3. [Rule 1 - Bug] Stale comment on `isInvokeTimeout`** pointed at a bound in `main.rs` that no longer exists. Reworded in `6094d71d83`.

**Total deviations:** 2 auto-fixed, 1 directed by the amendment.

## Issues Encountered

**Invoke timeouts no longer reach the renderer.** The amendment asked for this check. `sidecar_invoke` awaits its handler with no bound, and no Rust code produces `sidecar invoke timed out`. The timeout branches were still built, since the plan's must-haves require them, but only tests exercise them. A handler that never answers would leave a switch pulsing at the requested position until the page remounts. Logged in `deferred-items.md`.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

- For plan 100-21: the design record should not describe the 60 s timeout as a live path, and should say the Runs for me aside follows the click-time direction.
- The app was not started. Live proof of the knob moving is UAT test 11.

## Self-Check: PASSED

The four commits are ancestors of HEAD and every listed file exists.
