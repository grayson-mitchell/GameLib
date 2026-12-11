---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 01
subsystem: testing
tags: [live-gate, uat, gog, amazon, sideload, structural-reachability-review]

requires:
  - phase: 91-epic-legendary-runner
    provides: the 91-HUMAN-UAT.md gate shape and the Structural Reachability Review layout copied here
provides:
  - 92.2-HUMAN-UAT.md, the one operator gate for STO-02 and STO-03, written before any Phase 92 code
  - a Required-literals table that tells 92-14, 92-17, 92-18, 92-20 to 92-24, 92.1 and 92.2 the exact text each Rust line must carry
  - 92-VALIDATION.md gate references pointing at the 92.2 gate
affects: [92-14, 92-17, 92-18, 92-20, 92-21, 92-22, 92-23, 92-24, 92-25, 92.1, 92.2]

actuals:
  tokens: 15700
  tasks: 3
  commits: 4
plan_head_before: f5f0a6a79c3491f10bb817de677f75580ab6ad72
plan_head_after: ff5fbc67596f436b50991cc2cdf933e4f362b957

tech-stack:
  added: []
  patterns:
    - "a gate whose literals are all CONDITIONAL with an owner and a named re-check task, because the Rust emitters do not exist at authoring"

key-files:
  created:
    - .planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-01-SUMMARY.md
  modified:
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-VALIDATION.md

key-decisions:
  - "Base build recorded as v0.15.5, the newest signed draft at authoring, not the plan's v0.15.4 (91.2-32 rebuilt it the same day)"
  - "Item 7's launch proof is the runner-independent launch funnel line at gamelib-launch/src/funnel/run.rs:466, because the sideload manager has no launch prefix of its own"
  - "P3 copies nothing: GOG and nile state is compared by presence, entry counts and named-title presence, never by bytes; auth.json and current_user.json are never read, copied or hashed"

patterns-established:
  - "Shared-text runner lines prove the Rust path only paired with the build commit passing gogPortComplete.test.ts (92.1); native-path notes and the full-frame line are Rust-only and prove it alone"

requirements-completed: []  # STO-02 is this plan's requirement, but its traceability row stays Pending until the 92.2 gate passes (92-PLAN-OUTLINE.md)

coverage:
  - id: D1
    description: "92.2-HUMAN-UAT.md parses as eight pending items, each with a proof line, and holds all seven reachability tests, 23 Required literals and the evidence-capture standard"
    requirement: STO-02
    verification:
      - kind: other
        ref: "node uat.cjs parseUatItemsWithStats: 8 items, 8 pending, headingsSeen 0; pnpm planning-gates 12/12"
        status: pass
    human_judgment: false
  - id: D2
    description: "92-VALIDATION.md names the 92.2 gate on its Wave 0 and Manual-Only lines and no old 92.1 gate file"
    requirement: STO-02
    verification:
      - kind: other
        ref: "grep -c 92.2-HUMAN-UAT 92-VALIDATION.md is 2; grep for 92.1-HUMAN-UAT is 0"
        status: pass
    human_judgment: false

duration: 14min
completed: 2026-12-11
status: complete
---

# Phase 92 Plan 01: The 92.2 operator gate contract Summary

**One live macOS gate for GOG, Amazon and sideload with eight pending items, a seven-test Structural Reachability Review (126 pairs considered, 10 flagged) and 23 owner-named Required literals, committed before any Phase 92 code.**

## Performance

- **Duration:** about 14 min
- **Started:** 2026-12-11T10:48Z
- **Completed:** 2026-12-11T11:02Z
- **Tasks:** 3 (one tracer, two auto)
- **Files modified:** 2 created or amended, plus this summary

## Accomplishments

- Task 1 (tracer): the gate skeleton with item 1 end to end: builds under test, deliberate behaviour changes, named inputs N1 to N8, preflight P1 to P6, the item with its `proof:` line, and the first reachability rows. Committed alone (`e0b38cebfd`).
- Task 2: items 2 to 8, preflight P7 to P11, run order (item 8 in launch 1, item 5 last), summary, and the two stale gate references in `92-VALIDATION.md` pointed at `92.2-HUMAN-UAT.md` items 1 to 5 and 8 (`57f22b5b4f`). Lines 60 and 71 are untouched.
- Task 3: Tests 1 to 7 for every item, Required literals (23 rows, each CONDITIONAL with `re-check: 92.2 gate plan Task 1` and a 92-NN, 92.1 or 92.2 owner), golden-invisible coverage, withdrawn items and the dual-sink evidence-capture standard (`ff5fbc6759`).
- No result other than `pending` was written; nothing was run.

## Task Commits

1. Task 1 (tracer): `e0b38cebfd` docs(92-01): the 92.2 gate contract skeleton with item 1 end to end
2. Task 2: `57f22b5b4f` docs(92-01): items 2-8 with proof lines, run order and summary; 92-VALIDATION points at the 92.2 gate
3. Task 3: `ff5fbc6759` docs(92-01): full structural reachability review, required literals, coverage, withdrawn items, evidence capture

`commits: 4` in the frontmatter is the measured `git rev-list --count` from the ledger base. One of the four, `a47a0be880`
(docs(91.2-33)), is a concurrent commit by the 91.2 run on the same tree and is not this plan's; the plan's own commits are the
three above.

## Tracer gate

The tracer's verify (parse: 1 item, pending, `headingsSeen` 0, proof line, section headings, the `| Item 1` row) passed
end to end before expansion. Docs-only, interactive mode, automated `<verify>` only, so the gate re-ran it and expanded.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Stale plan fact] Base build version**
- **Found during:** Task 1
- **Issue:** the plan named draft v0.15.4 as the newest signed build; `gh release list` shows v0.15.5 (91.2-32's rebuild, 2026-12-11T07:16Z) is newer, and 91-HUMAN-UAT.md records it signed and notarized.
- **Fix:** `## Builds under test` names v0.15.5 as the base at authoring and tells the gate plan to record the version actually installed.
- **Files modified:** 92.2-HUMAN-UAT.md
- **Commit:** e0b38cebfd

**2. [Rule 1 - Unverified claim] Item 7's launch line**
- **Found during:** Task 2
- **Issue:** the sideload manager sets no `logMessagePrefix`, so a `Launching <title>:` line from it would not exist.
- **Fix:** item 7's proof names the launch funnel's `Launching <title> (<appName>)` (`src-tauri/crates/gamelib-launch/src/funnel/run.rs:466`), which is runner-independent; it is a Required-literals row.
- **Commit:** 57f22b5b4f

**3. [Rule 2 - T-92-01] P3 narrowed to presence and counts**
- **Found during:** Task 1
- **Issue:** a first draft allowed `ditto` of the installed files; the plan and threat T-92-01 ask for presence and counts only.
- **Fix:** P3 copies nothing; P4 copies only per-game settings files; `auth.json` and `current_user.json` are never read, copied or hashed.
- **Commit:** e0b38cebfd

**4. [Note] GOG has one cookie host**
- `GOG_COOKIE_HOSTS` is `['gog.com']` at HEAD, so "once per GOG host" is one census line at authoring; the contract says so and leaves the count to the Rust twin.

**Total deviations:** 3 auto-fixed, 1 note. No plan scope change.

## Authentication Gates

None.

## Known Stubs

The Named inputs N1 to N8 carry `<operator names>` placeholders by design: the operator names every title at the gate (D-03,
D-04, D-06, D-07) and Claude never picks one. They are not data-flow stubs. The `started:` and `updated:` frontmatter keys are
empty by plan and are set by the gate plan.

## Threat Flags

None. Docs only; no code, endpoint or schema was touched.

## Owed forward

- 92.1: every log line the gate names (the native-path line per GOG channel, the mirror full-frame line, the `[Gog]` runner lines) exists with that exact text and is pinned by a reachability test.
- 92.2: runs the gate on a signed build installed over the previous signed build.
- The Required literals table in `92.2-HUMAN-UAT.md` is the source of the exact text for 92-14, 92-17, 92-18 and 92-20 to 92-24.

## Next Phase Readiness

The gate file exists and parses; every later 92 plan can name its literal from the table. The 92.2 gate plan Task 1 must
re-check all 23 rows, re-trace the game-page rows of Test 7 (Phase 100 may move them), append the `deltas.json` entries of
92, 92.1 and 92.2 to `## Deliberate behaviour changes`, and set the build under test.

## Self-Check: PASSED

- FOUND: `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` (8 items, 8 pending, headingsSeen 0)
- FOUND: `.planning/phases/92-gog-amazon-and-sideloaded-runners/92-VALIDATION.md` amended (2 lines name the 92.2 gate)
- FOUND commits: `e0b38cebfd`, `57f22b5b4f`, `ff5fbc6759` (all ancestors of HEAD)
- `pnpm planning-gates`: 12/12
