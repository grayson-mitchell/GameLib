---
phase: 93-download-manager
plan: 20
subsystem: download-manager
tags: [docs, planning, download-queue, live-checks, state-ownership, validation]

requires:
  - phase: 93-download-manager
    provides: the Rust queue as the only download queue (93-17)
provides:
  - "The owed live checks as a `ready: live-gate` todo for the Phase 98 gate (D-09, plus the checks carried from 93-14 and 93-17)"
  - The 2026-12-04 Steam cancel todo narrowed to the TS bridge callers
  - State-ownership rows and crates README naming the `gamelib-downloads` actor
  - A filled 93-VALIDATION.md per-task map
affects: [98, 93 verification]

actuals:
  tokens: 7400
  tasks: 2
  commits: 2

plan_head_before: 213c5f72d34f049347b0bd011c97992fe935cb48
plan_head_after: 79cadab4fc98a7ee055802dfab2ff6fb81f0ad26
commits: 2

tech-stack:
  added: []
  patterns: []

key-files:
  created:
    - .planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md
  modified:
    - .planning/todos/pending/2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust.md
    - .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md
    - .planning/phases/93-download-manager/93-VALIDATION.md
    - src-tauri/crates/README.md

key-decisions:
  - "Row `downloadManager` keeps its RH token: the legend allows one flip per row, so the actor's ownership is an amendment note and the in-memory `download-queue` row carries the owner name"
  - "93-VALIDATION.md sets nyquist_compliant and wave_0_complete but leaves `status: draft` (validate-phase's field), approval pending and the latency box unchecked (not measured)"

patterns-established: []

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "The Phase 98 live checks are tracked in a pending todo with valid triage keys"
    requirement: STO-04
    verification:
      - kind: other
        ref: "pnpm planning-gates (13/13) and grep '^ready: live-gate$' on the todo"
        status: pass
    human_judgment: false
  - id: D2
    description: "The 2026-12-04 Steam cancel todo is re-scoped to the TS bridge callers and stays pending"
    requirement: STO-04
    verification:
      - kind: other
        ref: "grep -c cancel_until_settled on the todo = 1; pnpm planning-gates"
        status: pass
    human_judgment: false
  - id: D3
    description: "State-ownership rows and crates README name the gamelib-downloads actor and crate"
    requirement: STO-04
    verification:
      - kind: other
        ref: "Task 2 <automated> (prettier on README + greps); jest storeMirrorSchedule, shellLogCategoryOnly, steamServicesShimSchedule, steamLibShimSchedule (149 pass)"
        status: pass
    human_judgment: false
  - id: D4
    description: "93-VALIDATION.md maps each plan's automated command and points the deferred live checks at the todo"
    requirement: STO-04
    verification:
      - kind: other
        ref: "grep -q download-queue-live-checks .planning/phases/93-download-manager/93-VALIDATION.md"
        status: pass
    human_judgment: false

duration: 4min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 20: Owed checks and ownership records Summary

**The download queue's unrun live checks are a gated todo for Phase 98, and the ownership table, crates README and validation map name the Rust `gamelib-downloads` actor.**

## Performance

- **Duration:** about 4 min
- **Completed:** 2026-12-17T05:28Z
- **Tasks:** 2
- **Files modified:** 5, plus the plan file (carry-forward checklists)

## Accomplishments

- New `ready: live-gate` todo with the four D-09 checks, the bridge auto-update-while-playing check (93-14) and the basic flows against the Rust queue (93-17), plus the code Phase 98 inherits (hand-off deletion list, the `gogMacArchVerdict` listener).
- The 2026-12-04 Steam cancel todo now records that the queue's own Steam route is closed by `cancel_until_settled` and names what keeps the window.
- 82-STATE-OWNERSHIP rows `downloadManager` and `download-queue` name the actor; the crates README has the crate in section 1 and section 8.
- 93-VALIDATION.md has one row per task for all 22 plans, the manual-only table and its sign-off fields.

## Task Commits

1. **Task 1: live-checks todo and Steam cancel re-scope** - `7d99e047db` (docs; also commits the plan file with its carry-forward checklists)
2. **Task 2: ownership rows, crate README, validation map** - `79cadab4fc` (docs)

## Decisions Made

- Row `downloadManager` keeps its `RH` owner token (one flip per row); the actor's ownership is an amendment note.
- 93-VALIDATION.md keeps `status: draft` and approval pending: validate-phase owns the status, and 93-18, 93-19, 93-21 and 93-22 had not finished.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The crates README's CI command line was stale**
- **Found during:** Task 2
- **Issue:** besides `gamelib-downloads`, section 8's `cargo test` line was missing `gamelib-steamlib`, `gamelib-steamsvc`, `gamelib-steaminstall` and `gamelib-steamlaunch`, which `rust-test.yml` runs.
- **Fix:** replaced it with the workflow's current command.
- **Files modified:** src-tauri/crates/README.md
- **Committed in:** `79cadab4fc`

**2. [Rule 1 - Bug] The Steam cancel todo named deleted files**
- **Found during:** Task 1
- **Issue:** `updateBridge.ts` and `verifyBridge.ts` no longer exist (95.3). The TS bridge update and verify callers are in `bridgeMaintenanceDriver.ts`, and the bridge install driver shares the one-shot cancel listener in `installFlight.ts`.
- **Fix:** the re-scope section names the current files and includes the bridge install driver in the remaining window.
- **Files modified:** the 2026-12-04 todo
- **Committed in:** `7d99e047db`

---

**Total deviations:** 2 auto-fixed (both stale references). **Impact:** documentation accuracy only.

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

- Phase 98 runs `.planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md` and takes its "Code Phase 98 also inherits" section.
- 93-VALIDATION.md's rows for 93-18, 93-19, 93-21 and 93-22 are marked pending and need turning green when those plans have finished.

## Self-Check: PASSED

- The created todo and all four modified documents exist on disk.
- Commits `7d99e047db` and `79cadab4fc` are ancestors of HEAD.
- All four acceptance greps hold; `pnpm planning-gates` 13/13; prettier clean on the README (the `.planning` paths are prettier-ignored).
