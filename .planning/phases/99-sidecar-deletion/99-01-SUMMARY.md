---
phase: 99-sidecar-deletion
plan: 01
subsystem: infra
tags: [ci, github-actions, cargo, clippy, cargo-deny, pnpm-audit]

# Dependency graph
requires: []
provides:
  - "99-CI-LOG.md Round 1: local push gates, operator answers, first CI round with red tests and owners per OS"
  - "local main pushed to origin at 7856dbca72 (by the orchestrator)"
affects: [99-14, 99-18, 99-24, 99-26, 99-27]

actuals:
  tokens: 5055
  tasks: 3
  commits: 1
plan_head_before: 7b41e0fe09f6144311ba11ac9946463c7e7a670d
plan_head_after: 74516a0ccdb9fc441ef6a0e413033c675c3221e8

tech-stack:
  added: []
  patterns: []

key-files:
  created:
    - .planning/phases/99-sidecar-deletion/99-CI-LOG.md
  modified:
    - src/frontend/state/__tests__/SteamRequestNotice.test.ts
  deleted: []

key-decisions:
  - "The operator authorised one push; later pushes (99-26, 99-18) are asked for each time"
  - "Linux desktop, Windows machine and titles, store accounts and the library-empty bug are not answered"

requirements-completed: [RET-02]

coverage:
  - id: D1
    description: "The nine push checks and the macOS workspace tests at START are recorded"
    requirement: "RET-02"
    verification:
      - kind: other
        ref: "99-01-PLAN.md Task 1 <automated> (check rows=9)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every red CI test and job on the pushed commit is named per OS with an owner, and the steps that never ran are listed"
    verification:
      - kind: other
        ref: "99-01-PLAN.md Task 3 <automated> (counts 1, 1, 27)"
        status: pass
    human_judgment: true
    rationale: "The command only counts headings and owner words; whether the table matches the logs is not asserted by it"
  - id: D3
    description: "The operator's reply is recorded verbatim, with each unanswered question marked"
    verification: []
    human_judgment: true
    rationale: "Mapping one short reply onto the questions is a reading, not a testable fact"

duration: about 15min (Task 3 only)
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 01: Local gates, the first push and the first CI round Summary

**CI on 7856dbca72 is red on all three Rust legs and in the supply-chain audit, and the 43-crate test step never ran on Windows or Ubuntu**

## Performance

- **Duration:** about 15 min for the Task 3 continuation; Task 1 and the wait for the operator are not included
- **Completed:** 2026-12-23
- **Tasks:** 3
- **Files modified:** 2

## Accomplishments

- Local gates at START `9b501f1c06`: eight of nine push checks passed, `lint` failed on one error, 11538 Rust tests passed on macOS.
- Local `main` is on origin at `7856dbca72` (START plus the lint fix). `Test`, `Lint` and `Code check` are green there.
- `99-CI-LOG.md` names every red test and job with an owner.

## What later plans must know

| OS      | Failed steps                                    | Red tests                                                          | Owner                                      |
| ------- | ----------------------------------------------- | ------------------------------------------------------------------ | ------------------------------------------ |
| macOS   | multi-crate `cargo test`                        | 2, both timing-dependent                                           | 99-14                                      |
| Ubuntu  | `gamelib-proc` test, shell test                 | 2 `kill_tree`, 1 shell                                             | 99-14                                      |
| Windows | safety/testutil test, shell test, clippy        | 1 `golden_protected_roots`, 12 shell; 34/13/1 clippy warnings      | 99-14                                      |
| all     | `cargo-deny`, `pnpm-audit`                      | 3 `serde_json` advisories; 4 high npm advisories                   | 99-14 (cargo-deny); `pnpm-audit` has none  |

- **99-24 has no new measurement.** The `gamelib-steambridge` tests did not run on Windows. The last list is stale.
- **The steps are chained.** The multi-crate step runs only after safety/testutil and `gamelib-proc` pass on that OS. 99-26 will
  show nothing for 99-24 unless the Windows `golden_protected_roots` red (and any `gamelib-proc` red behind it) is fixed first.
  99-14 may not edit `rust-test.yml`, verifies on macOS only, and names none of the `golden_protected_roots`, `kill_tree`,
  `uninstall_native`, `settings_native`, `steam_refresh_facts`, `app_shell_native` or `wine_facts` reds.
- **`pnpm-audit` has no owning task.** 99-14's must-have says the supply-chain audit passes, but its task only updates
  `serde_json`. The four high advisories are in `axios`, `plist` and `domutils` (under `sanitize-html`).

## Task Commits

1. **Task 1: local push gates and workspace tests** - `f6020f6ce9` (docs, merged before this continuation)
2. **Task 2: operator decision** - no commit
3. **Task 3: first CI round** - `74516a0ccd` (docs)

The orchestrator's lint fix is `7856dbca72`.

## Deviations from Plan

**1. The pushed commit is START plus one fix, not START.**
The push gate failed on START, and the operator answered "yes, fix and push". The orchestrator committed the lint fix
`7856dbca72` directly on START and pushed exactly that commit with the hook active (fast-forward `26050b1473..7856dbca72`).
Task 3's precondition "`origin/main` equals START" was therefore checked against `7856dbca72`, and holds. The executor pushed
nothing.

**2. Commit trailer.** The executor contract named one model in `Co-Authored-By`; the Task 3 commits name the model that wrote
them.

**Total deviations:** 2, neither auto-fixed by the executor. No code was changed by the executor.

## Issues Encountered

- The planned jest red for 99-02 did not occur in CI; `Test` is green.
- `requirements-completed` copies the plan's `requirements` field, as the template asks. This plan does not by itself satisfy
  RET-02, and `REQUIREMENTS.md` was not touched.
- The pre-commit hook skipped prettier in this worktree (no `node_modules`). The committed files are under `.planning`, which
  prettier ignores.

## User Setup Required

None.

## Next Phase Readiness

99-14 can start from the red table. The questions about a Linux desktop, the Windows machine and the store accounts are still
open and are needed before the live sittings.

## Self-Check: PASSED

- FOUND: `99-CI-LOG.md`
- FOUND: `f6020f6ce9`, `7856dbca72`, `74516a0ccd` (all ancestors of HEAD)

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-23*
