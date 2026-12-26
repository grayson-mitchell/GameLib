---
phase: 99-sidecar-deletion
plan: 23
subsystem: documentation
tags: [evidence, todos, release, readme, workflows]

requires:
  - phase: 99-sidecar-deletion
    provides: "99-RELEASE.md and 99-UAT.md with the release and live results (99-19 to 99-22), the planted-return result (99-15), the deleted-subject todo list (99-17)"
provides:
  - "99-RELEASE.md '## Success criteria': one verdict for each of SC1 to SC5 and D-01 to D-09"
  - "The todos of the phase cut to what is still open; one completed"
  - "Workflow headers and README that match the published releases"
affects: [phase-99-verification, milestone-v0.11]

actuals:
  tokens: 10600
  tasks: 2
  commits: 2
plan_head_before: 93e5102deed641f387891277ac1d80b5756ca1ab
plan_head_after: e999fe5ca38aec99f913b1af42cf418baaf32c47

key-files:
  created: []
  modified:
    - .planning/phases/99-sidecar-deletion/99-RELEASE.md
    - .planning/todos/pending/
    - .planning/todos/completed/
    - .github/workflows/release-tauri.yml
    - .github/workflows/promote-updater-feed.yml
    - README.md

key-decisions:
  - "A criterion that leans on an issue or skipped UAT item is 'met with open gap', even where the items it names all pass (SC2, D-01)"
  - "Linux item 64 is closed on the result of item 93, which observed the same thing on the published 0.16.0; item 64's own line still says skipped"
  - "99-UAT #6 stays in pending/ for the operator to accept: the result is 'issue' and the recorded answer is one word"
  - "Severity lowered on four todos whose defect is fixed and only a check or a confirmation is left"

requirements-completed: [RET-02, RET-03]

coverage:
  - id: D1
    description: "Evidence table with fourteen verdicts"
    requirement: RET-02
    verification:
      - kind: other
        ref: "Task 1 verify: no 'NO VERDICT'; Meta, codecheck, find-deadcode, planning-gates pass"
        status: pass
    human_judgment: true
    rationale: "The check proves each row has a verdict, not that the verdict is right."
  - id: D2
    description: "Todo folder reduced to what is open"
    verification:
      - kind: other
        ref: "pnpm planning-gates 12/12; no todo in both folders"
        status: pass
    human_judgment: true
    rationale: "What counts as still open is a reading of the UAT results. One acceptance criterion is not met (see below)."
  - id: D3
    description: "Workflow headers and README match what is published"
    verification:
      - kind: unit
        ref: "jest Meta releaseWorkflow, readmeDisclosure, noNodeInPackageWorkflow: 118 passed; prettier --check clean"
        status: pass
    human_judgment: false

duration: 20min
completed: 2026-12-27
status: complete
---

# Phase 99 Plan 23: Evidence table and todos Summary

**No row is `not met`: nine of the fourteen criteria and decisions are `met`, and SC2, D-01, D-03, D-04 and D-08 are `met with open gap`.**

**Changed after this plan:** `6a6b1e17d3` (2026-12-27) records that the operator accepted 99-UAT #6. In `99-RELEASE.md` D-03 and D-04 are
now `met` (eleven `met`; SC2, D-01 and D-08 keep open gaps), and the finished-list todo is in `completed/`. The verdict and todo tables
below show the state when this plan ended.

## Performance

- **Duration:** about 20 min
- **Started:** 2026-12-26T22:26:27Z (2026-12-27 local)
- **Tasks:** 2 of 2
- **Files changed:** 16

## Task Commits

1. **Task 1: Five criteria, nine decisions, one line each** - `f36675ea4d` (docs)
2. **Task 2: Todos and public text** - `e999fe5ca3` (docs)

## Verdicts

| Key | Verdict | Open gap |
|---|---|---|
| SC1 | met | |
| SC2 | met with open gap | Linux relaunch keeps the old AppImage's paths (fixed, not released, not checked live); Epic and GOG carry-over on Linux never checked |
| SC3, SC4, SC5 | met | |
| D-01 | met with open gap | Epic and GOG carry-over on Linux |
| D-02 | met | |
| D-03 | met with open gap | 99-UAT #6: a hand-paused download resumed on macOS |
| D-04 | met with open gap | 99-UAT #6 is marked `must pass` and is still an `issue` |
| D-05, D-06, D-07 | met | |
| D-08 | met with open gap | The EA/Ubisoft signature check's Windows items 50 and 51 were not run |
| D-09 | met | |

SC4's three jobs are run 52013020459 on `93e5102dee`, the head of `origin/main` when this plan started.

## Todos

All paths are in `.planning/todos/`. "Kept" means still in `pending/`.

### The six folded ones

| Todo | Outcome | Evidence |
|---|---|---|
| `2026-11-27-phase-99-real-title-launches-...-linux` | Kept: a native title GameLib starts itself, gamescope, MangoHud and GameMode; `ready: human` | 99-UAT #67, #71, #73 pass; #68 to #70 with a stand-in; #72, #74 skipped |
| `2026-11-27-phase-99-real-title-launches-...-windows` | Kept: the launcher-style `Start-Process -Wait` case (A7); `ready: human` | #30 to #32 pass; #33 used a Steam game, which does not exercise it |
| `2026-12-21-phase-99-windows-checks-carried-from-the-98-family` | Kept: #40, #44, #48, #50, #51; `ready: human` | #34, #35, #37 to #39 pass |
| `2026-12-21-phase-99-linux-checks-carried-from-the-98-family` | Kept: #82, #87, #90; `ready: blocked` | #89 pass; #93 closes #64 |
| `2026-12-11-live-check-move-over-a-folder-...` | Kept: the DLC half; `ready: blocked` | #11 pass; #12 skipped |
| `2026-12-17-phase-99-finished-list-survives-an-upgrade` | Kept: accept #6 or not; `ready: human` | #24, #63, #15, #55, #93 pass; #6 issue |

### Others touched

| Todo | Outcome | Evidence |
|---|---|---|
| `2026-12-22-prove-the-release-needle-step-with-a-dry-run-dispatch` | Moved to `completed/` | Run 51932770899, job 160721572964: step green on the Linux runner, 3 min 23 s of 45 |
| `2026-12-19-library-empty-after-sign-in-...` | Result written; `ready: human` | #18 pass, not reproduced; the trace is still in the source |
| `2026-12-25-steam-game-end-not-seen-on-windows` | Kept, marked fixed and ready to close; `major` to `minor`, `ready: human` | Live pass in `19812cb5e2`; kept because #33 and #43 name it |
| `2026-12-25-store-helpers-flash-console-windows-on-windows` | Kept: a start and opening a library; `medium` to `minor`, `ready: human` | Refresh passed live (`19812cb5e2`) |
| `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome` | Kept: the Steam client started by GameLib; `major` to `medium` | #58, #71, #73, #75 |
| `2026-12-25-yes-in-a-two-button-box-counts-as-dismissed-on-linux` | Kept: the Steam update question's third button; `major` to `medium` | #68, #92, #93 |

No other todo was moved. The CI log's red tests already had their todos in `completed/`. 99-17's finding still holds: the pending todos
that name `src/backend` or a sidecar are the same thirteen, and none has deleted code as its only subject. The GOG version 1 todo was not
touched.

## Public text

- Both workflow headers name the observed update, 0.16.0 to 0.16.1 on 2026-12-27.
- README had two false statements: that GameLib publishes no prebuilt binaries, and that v0.16.0 is the first published signed macOS
  release. v0.8.0 is published, and its build log (run 36900898500) shows the app notarized and stapled.

## Deviations from Plan

**1. [Rule 2 - Missing] Five todos outside the plan's named sets were updated or moved.** The needle step, the Steam game end, the console
windows, the AppImage environment and the Linux button box still described as unproven what the phase had since proven. Commit `e999fe5ca3`.

**2. The Meta suite was run a second time on `e999fe5ca3`**, because the table's gate results were taken before Task 2 changed the workflows
and README: 4670 passed, 18 skipped, 0 failed; `nodeRetired.test.ts` 22 of 22.

No package was installed, nothing was pushed, and no workflow was started. STATE.md, ROADMAP.md and REQUIREMENTS.md were not edited, so
RET-02 and RET-03 are still `Pending` there. `requirements-completed` above is copied from the plan's frontmatter.

## Where the result differs from the plan

- **Acceptance criterion not met:** `2026-12-25-windows-test-harness-faults-in-jest-and-steampoll`, named by 99-UAT #52, is in `completed/`,
  not `pending/`. Quick 261227-d5n closed it before this plan, with a run on Windows. It was not moved back.
- **D-08's "both todos stay open":** the Windows move progress todo had been completed on 2026-12-23 by quick 261223-mnh, outside the phase.
- **Task 1's `fails_when`:** the Meta output holds one line `FAIL crash code=0xc0000005`. It is console output from a test whose C harness
  prints that text; all 170 suites pass.
- **RET-02's wording** says auto-update "from the previous release". What is proven is 0.16.0 to 0.16.1 (D-09); v0.15.6 cannot update itself.

## Still open

- The gate folders with copies of the data folder, on all three machines. They wait for the operator's word; none was touched.
- `c45b88ac97` and `5a4d775f21` are in no release. The second needs the next real Linux update for its live check.
- `2026-09-17-packaged-app-renders-blank-...` asked for a look at a release-build log during 99-20. No record of that look was found; the
  todo was not changed.

## Known Stubs

None.

## Next Phase Readiness

The table and the todo folder are ready for the phase verifier.

## Self-Check: PASSED

`f36675ea4d` and `e999fe5ca3` are ancestors of HEAD; `99-RELEASE.md`, `README.md` and the moved todo exist. No edit to STATE.md, ROADMAP.md
or REQUIREMENTS.md.
