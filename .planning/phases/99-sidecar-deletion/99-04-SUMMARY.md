---
phase: 99-sidecar-deletion
plan: 04
subsystem: testing
tags: [uat, live-gate, updater, carry-over, windows, linux, macos]

requires: []
provides:
  - '99-UAT.md: the live checklist of Phase 99, 95 items in three sittings (M 1-18, W 19-57, L 58-95)'
affects: [99-20, 99-21, 99-22]

actuals:
  tokens: 14722
  tasks: 2
  commits: 2
plan_head_before: 9b501f1c060df58f797be9166a69d290b9a59db9
plan_head_after: 556675a43116a4caf87640c4ed25baa2ae6b2e37

tech-stack:
  added: []
  patterns: []

key-files:
  created:
    - .planning/phases/99-sidecar-deletion/99-UAT.md
  modified: []
  deleted: []

key-decisions:
  - 'Each item carries optional steps and log lines before expected:, then result:, rule: and source:'
  - 'The GOG version 1 /ProductId check is item 49 (if to hand): its todo asks for the Phase 99 live check'
  - 'The GOG permission prompt is listed under Already done, and item 47 counts the prompts again because the 2026-11-27 check ran before the Rust port'

requirements-completed: [RET-02]

coverage:
  - id: D1
    description: 'One checklist with a sitting per operating system, written before the code it checks'
    requirement: RET-02
    verification:
      - kind: other
        ref: '99-04-PLAN.md Task 2 verify: 95 items, expected and result counts equal, no duplicate, five update items per sitting, all seven todo names present'
        status: pass
      - kind: other
        ref: 'pnpm planning-gates (12/12); gsd-core parseUatItemsWithStats: 95 items, headingsSeen 0'
        status: pass
    human_judgment: true
    rationale: 'Whether a person can run each step as written is only known from the sittings (99-20, 99-22); nothing was run live'

duration: 43min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 04: Live checklist Summary

**`99-UAT.md` holds 95 live checks in three sittings (macOS, Windows, Linux), with a pass rule and a source on each item,
an "Already done" table and a coverage table over the 19 research rows, the folded todos and the handed-over decisions.**

## Performance

- **Duration:** about 43 min
- **Started:** 2026-12-23T07:03:37Z
- **Completed:** 2026-12-23
- **Tasks:** 2
- **Files modified:** 1

## Task Commits

1. **Task 1: The macOS sitting** - `f5ad3b50d9` (docs)
2. **Task 2: The Windows and Linux sittings, coverage** - `556675a431` (docs)

The tracer gate after Task 1 was the automated verify only (end-of-phase mode); it passed and work continued.

## Deviations from Plan

**1. [Rule 2] One check beyond the 19 research rows.** Item 49 (GOG version 1 setup, `if to hand`), because
`2026-12-12-gog-v1-setup-passes-the-language-as-productid.md` asks for it in Phase 99's live check. The bug itself stays a
todo (D-08).

**2. [Rule 2] Items added so a result cannot be recorded that proves less than it says.** The Visual C++ prompt is two items
(39 with the runtime, 40 without it), and so is the Snap warning (89, 90).

No code changed, so no formatter check applies (`.planning` is prettier-ignored).

## For the plans that run this file

- **The signature test can pass without checking anything.** `the_production_signer_check_reads_a_signed_program` returns
  early when `C:\Program Files\PowerShell\7\pwsh.exe` is missing (`golden_flows_install.rs`, about line 1970). Item 50 says
  to look for it first.
- **Data folder case.** 99-20 names the data folder `gamelib`; `gamelib-core/src/paths.rs` builds it as `GameLib`. This
  matters on Linux (`~/.config/GameLib`), where 99-20 copies it before the first start.
- **Not verified here.** The update box text, its buttons and the `updater:` log lines come from plans 99-03 and 99-06, which
  are not built yet. Menu names were taken from the English catalogues, not from a running app. Item 11 assumes GameLib lets
  a GOG game be installed inside an Epic game's folder; the item says what to do if it does not.
- **Item 18** (library empty after sign-in) depends on the operator's answer in 99-01, which was not known when this was
  written.
- **91-UAT test 5** ran through `gamelib-legendary-cli`, not the app; items 37 and 44 cover the move and overlay in the app.

## Issues Encountered

None.

## Known Stubs

None. Every item is `result: pending` by design.

## Next Phase Readiness

99-20 can start the draft sittings from this file. RET-02 is not complete: other plans of the phase declare it too, and
`REQUIREMENTS.md`, `STATE.md` and `ROADMAP.md` were not touched.

## Self-Check: PASSED

Both files exist, and `f5ad3b50d9` and `556675a431` are ancestors of HEAD.
