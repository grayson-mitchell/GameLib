---
phase: quick-261209-usd
plan: 01
subsystem: planning
tags: [91.2, legendary, todos, D-54]
requires: []
provides:
  - "D-54 recorded in 91.2-CONTEXT.md, consistent with D-48, Folded Todos, canonical_refs and deferred"
  - "Five legendary todos actioned per operator decision"
affects: [91.2 planning]
key-files:
  modified:
    - .planning/phases/91.2-epic-stub-cut-over-ts-deletion-and-the-live-gate/91.2-CONTEXT.md
    - .planning/todos/pending/2026-12-02-legendary-eos-enabled-probe-is-a-per-chunk-substring-test.md
    - .planning/todos/pending/2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws.md
    - .planning/todos/pending/2026-12-02-legendary-store-content-request-carries-no-user-agent.md
    - .planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md
    - .planning/todos/completed/2026-12-08-legendary-app-context-never-loads-the-library.md
decisions:
  - "D-54: app-context todo closed as fixed by 91.1; EOS enabled-probe, EOS declined-prefix and store-content User-Agent folded into 91.2 (ready: code); third-party installer (a)+(b) scheduled for Phase 99"
metrics:
  tasks: 2
  files: 7
status: complete
commits: 2
plan_head_before: 831241c580cdebf52343b0f0a8baac30dc12af01
plan_head_after: ef7e04d9dedad9914d1ed0eb1802f50265b0bb38
actuals:
  tokens: 4000
  tasks: 2
  commits: 2
---

# Phase quick-261209-usd Plan 01: Record D-54 and action five legendary todos Summary

D-54 is in the 91.2 context, so the 91.2 planner will see that three more legendary todos are folded, one is closed as fixed by 91.1, and one is scheduled for Phase 99.

## Tasks

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | 10df55202 | 91.2-CONTEXT.md: D-54 between D-53 and Claude's Discretion; D-48 "Not folded" kept verbatim plus an "Amended by D-54" pointer; Folded Todos, canonical_refs, Deferred Ideas and Reviewed Todos updated; Gathered line names D-54 |
| 2 | ef7e04d9d | App-context todo moved to completed/ with RESOLVED status, `resolves_phase: "91.1"` and a Resolution section; four pending todos set to `ready: code` with a dated `## Decision` section citing D-54 |

## Deviations from Plan

None - plan executed as written. Task 1's verify script was run with two section-range anchors adjusted to the file's actual headings (the plan's `## Canonical References` and `D-49` range ends, replaced by `</decisions>` and `### Carried`); the assertions themselves are unchanged and TASK1-OK / TASK2-OK both printed.

One stray no-op Edit call (a malformed placeholder replacement) failed with "string not found" and changed nothing.

## Notes

- The app-context todo's Resolution says plainly that the suggested shell test was not checked for, per operator instruction.
- All edited paths are prettier-ignored (`.planning`), so no `prettier --check` was run; the verify asserted the ignore.
- `pnpm planning-gates`: 12/12 passed.
- Docs only: no stubs, no threat surface.

## Self-Check: PASSED

Both commits exist (10df55202, ef7e04d9d); commit 1 holds only the CONTEXT path, commit 2 holds exactly the six todo paths (including the pending-side deletion of the moved file); state.json remains an unstaged modification.
