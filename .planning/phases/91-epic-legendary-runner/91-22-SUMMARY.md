---
phase: 91-epic-legendary-runner
plan: 22
subsystem: planning
tags: [gap-closure, validation, nyquist, legendary, todo, roadmap, sto-01]
status: complete

requires:
  - phase: 91-21
    provides: pnpm find-deadcode green on the phase branch (recorded here as a Step 1 run)
provides:
  - "the legendary_launch_options uncached-title item as a gate-checked todo (medium / any / code)"
  - "a Carried from 91 line in the Phase 91.1 ROADMAP entry naming the todo, the (91.1) validation rows and the STO-01 traceability rule"
  - "91-VALIDATION.md at the executed state: real targets, green Phase 91 rows from this plan's runs, Wave 0 and sign-off ticked by command, status validated, Validation Audit block"
affects: [91.1-planning, phase-91-verification]

actuals:
  tokens: 3300
  tasks: 2
  commits: 2
plan_head_before: 72e656a77f93cc3ce0cb6d7cd30f8fe362c942ee
plan_head_after: 0c9a2e870383fbc37701ca8ddc7e2fa468f5017d

tech-stack:
  added: []
  patterns:
    - "validation statuses are written only from a run in the same plan, with each result line pasted into the SUMMARY"

key-files:
  created:
    - .planning/todos/pending/2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached.md
  modified:
    - .planning/ROADMAP.md
    - .planning/phases/91-epic-legendary-runner/91-VALIDATION.md

key-decisions:
  - "REQUIREMENTS-v0.11.md is left untouched: STO-01 | Phase 91 | Pending is correct, and the rule that it stays Pending until 91.1's live gate lives in the Phase 91.1 ROADMAP entry, not in the traceability table"
  - "Row commands for gamelib-legendary carry --features harness, because the stub-backed test binaries need it; that is how Step 1 ran them"

requirements-completed: [STO-01]

duration: 5min
completed: 2026-12-03
---

# Phase 91 Plan 22: Carried items to 91.1 and validation contract to the executed state Summary

**The launch-options gap is now a todo (medium/any/code) that the Phase 91.1 ROADMAP entry names, along with the STO-01 traceability rule. 91-VALIDATION.md is `validated`: all 11 Phase 91 rows passed in this plan's own runs.**

## Performance

- **Duration:** about 5 min (the crate test run started in the background before Task 1)
- **Started:** 2026-12-03T03:26Z
- **Completed:** 2026-12-03T03:31Z
- **Tasks:** 2
- **Files modified:** 3 (1 created, 2 modified)

## Accomplishments

- Wrote `.planning/todos/pending/2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached.md`. It has `severity: medium`, `platform: any` and `ready: code` on consecutive lines, and `pnpm planning-gates` passed 12/12.
- Added one `**Carried from 91**` line to the `### Phase 91.1:` entry, directly after `**Success Criteria**:`. Apart from that line, the 91.1 section is identical to c57d548f9. `REQUIREMENTS-v0.11.md` has no diff against c57d548f9.
- 91-VALIDATION.md:
  - Each of the 11 Phase 91 rows names real targets and reads `✅ green`. The stale `--test golden_flows` is gone, and the Epic status row names `every_golden_epic_status_case_replays`.
  - The five (91.1) rows still read `⬜ pending` / `❌ W0`.
  - The four Phase 91 Wave 0 items were ticked after a `test -e` check of each path. The two (91.1) items are still unticked.
  - Manual-Only gained a row for the capture-machine literal arm and a row for the Phase 99 Windows host check. None of the six Manual-Only rows is marked done.
  - All six sign-off boxes were ticked by command, and the frontmatter now reads `status: validated` / `nyquist_compliant: true` / `wave_0_complete: true`.
  - A `## Validation Audit 2026-12-03` block (Gaps found 0) was appended through `verification.append-audit`.

## Step 1 results (run in this plan; result lines only)

| # | Command | Result |
|---|---------|--------|
| 1 | `cd src-tauri && cargo test -p gamelib-legendary -p gamelib-legendary-cli --features gamelib-legendary/harness --no-fail-fast` | exit 0. lib 46 passed; legendary_stub 0; eos_stub 4; flows_stub 4; golden_argv 2; golden_classify 2; golden_eos 8; golden_extra 15; golden_flows_install 11; golden_flows_other 14; golden_library 12; golden_library_runner 6; golden_move 9; golden_progress 3; runner_stub 5; scaffold 14; shutdown_install_stub 1; shutdown_stub 1; transcripts 3; cli main 0; cli tests 6; doctests 0. Each line read `0 failed` |
| 2 | `cd src-tauri && cargo test -p gamelib-launch --test utils_pieces --test move_install_real` | exit 0. move_install_real `ok. 5 passed; 0 failed`; utils_pieces `ok. 8 passed; 0 failed`. A filtered re-run printed `test every_golden_epic_status_case_replays ... ok` |
| 3 | `cd src-tauri && cargo test -p gamelib-proc` | exit 0. lib 47 passed; standin 0; orphans 23 passed; runner 1 passed; spec_runner 16 passed; doctests 0. Each line read `0 failed` |
| 4 | `cd src-tauri && cargo test --bin gamelib-shell legendary` | exit 0. `ok. 10 passed; 0 failed; 1067 filtered out` |
| 5 | `pnpm exec jest --runTestsByPath` (the five legendary suites) | exit 0. 5 PASS: legendaryChannelParity, flows.shims, legendaryFixtureRedaction, installShimCutover, legendaryShimSchedule. `Tests: 73 passed, 73 total` |
| 6 | `pnpm check:ipc-contract` | exit 0. `ipc_contract.rs is up to date`, `ipcSchemaSnapshot.json is up to date` |
| 7 | `pnpm codecheck` | exit 0 with no output |
| 8 | `pnpm planning-gates` | exit 0. `12/12 planning gates passed.` |
| 9 | `pnpm find-deadcode` | exit 0. `PASS (308 baselined knip findings; ...)` |
| t | `time (cd src-tauri && cargo test -p gamelib-legendary --lib)`, warm | `ok. 46 passed; 0 failed`, **0.125 s total** (under 120 s) |

Sign-off checks: every `91-[0-2][0-9]-PLAN.md` (91-01..91-22) has as many `<automated>` blocks as `<task ` lines, and the watch-flag count is 0 in each.

**Task 2 verify printed:** `branch: validated (Phase 91 rows green, sign-off ticked)`. It printed the same line under bash and under zsh.

Task 1 verify printed `12/12 planning gates passed.` and exited 0. The tracer gate re-ran it end-to-end before Task 2 (interactive mode, end-of-phase, automated-only verify).

## Task Commits

1. **Task 1: hand the launch-options item and the STO-01 traceability note to 91.1** — `7d7d4c392` (docs)
2. **Task 2: bring 91-VALIDATION.md to the executed state** — `0c9a2e870` (docs)

## Files Created/Modified

- `.planning/todos/pending/2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached.md`: the carried item, which the 91.1 launch-flow plan closes.
- `.planning/ROADMAP.md`: one `**Carried from 91**` line in the Phase 91.1 entry.
- `.planning/phases/91-epic-legendary-runner/91-VALIDATION.md`: the map, Wave 0, Manual-Only, sign-off, frontmatter and the Validation Audit block.

## Decisions Made

- The gamelib-legendary row commands carry `--features harness`, matching how Step 1 ran them. The stub-backed binaries (`flows_stub`, `eos_stub`, `shutdown_*`) need the feature.
- `requirements-completed: [STO-01]` follows the 91-19..91-21 SUMMARYs: it means this plan worked under STO-01. It does not mean STO-01 is closed. `requirements.mark-complete STO-01` was deliberately not run. It would flip the traceability row, but this plan requires REQUIREMENTS-v0.11.md to stay byte-identical to c57d548f9, and the row stays `Phase 91 | Pending` until 91.1's live gate passes.
- The approval covers the Phase 91 rows only. The (91.1) rows, the Manual-Only rows, three-OS CI (D-32b), the capture-machine literal arm and the 91-HUMAN-UAT.md live gate all stay open.

## Deviations from Plan

None. The plan was executed as written.

## Issues Encountered

None. Every command in Step 1 exited 0 on the first run.

## Known Stubs

None. No source file was touched.

## User Setup Required

None.

## Next Phase Readiness

- 91.1 planning reads the Carried line and the todo. The `getLaunchOptions` cut-over has to wire `get_install_info` on a cache miss first.
- Still owed: the three-OS CI legs (push, D-32b), the capture-machine redaction literal arm, the Phase 99 Windows host check, and the 91-HUMAN-UAT.md live gate at the end of 91.1.

## Self-Check: PASSED

- FOUND: .planning/todos/pending/2026-12-03-legendary-launch-options-uncached-title-answers-install-info-not-cached.md
- FOUND: .planning/phases/91-epic-legendary-runner/91-VALIDATION.md (verify: branch validated)
- FOUND: 7d7d4c392 and 0c9a2e870 are ancestors of HEAD
