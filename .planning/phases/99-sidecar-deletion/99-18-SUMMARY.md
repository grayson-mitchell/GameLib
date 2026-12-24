---
phase: 99-sidecar-deletion
plan: 18
subsystem: infra
tags: [ci, release, dry-run, macos, windows, linux]

requires:
  - phase: 99-sidecar-deletion
    provides: package inspection (99-16), one workspace test command (99-27), sidecar removal (99-15)
provides:
  - "Release candidate 4bde43d01e: five workflows green, Rust workspace green on macOS, Ubuntu and Windows"
  - "Dry run 51495888576: three packages built and inspected, no Node runtime, macOS app signed and notarized"
affects: [99-19, 99-20, 99-21]

actuals:
  tokens: 2500
  tasks: 3
  commits: 2

tech-stack:
  added: []
  patterns:
    - "A job GitHub never gave a runner (0 steps) is re-run on the same commit; it is not a red and not a new round"

key-files:
  created: []
  modified:
    - .planning/phases/99-sidecar-deletion/99-CI-LOG.md
    - .github/workflows/release-tauri.yml

key-decisions:
  - "Operator, 2026-12-24: push and dry run, for all rounds of this plan, at most three. Two were used."
  - "Inspection floors are half of the measured file count: 122 Windows, 259 Linux, 259 per tree on macOS"

requirements-completed: [RET-02, RET-03]
---

# Phase 99 Plan 18: CI rounds and release dry run

**One commit, `4bde43d01e`, is green on all three systems, and the installers built one commit earlier hold no Node runtime.**

## Task results

1. **Local gates:** 16 commands on `248588e2ab`, all exit 0 (99-CI-LOG.md, Round 4). The orchestrator ran them after merging wave 8, once for both
   the post-merge gate and this task.
2. **Permission:** the operator answered push and dry run, for all rounds.
3. **Rounds:** Round 4 (`ce5108d5f0`, 96 commits) green at the first try; dry run green on that commit; Round 5 (`4bde43d01e`) green.

| Package | v0.15.6 | Dry run | Difference |
|---|---|---|---|
| macOS dmg | 104362732 | 65737621 | -38625111 (-37 %) |
| macOS app.tar.gz | 106083534 | 66312088 | -39771446 (-37 %) |
| Linux AppImage | 176953848 | 133261816 | -43692032 (-25 %) |
| Windows setup.exe | 119639793 | 96059970 | -23579823 (-20 %) |

Assumptions A2, A3 and A4 are confirmed.

## Deviations

- The orchestrator ran the plan itself, without an executor: the work was watching runs and one small edit.
- The plan's Task 1 names `Round 3`; that number was taken by 99-26, so the rounds here are 4 and 5.
- `pnpm test:ci` ran as two parallel jest runs over the same five projects.
- The macOS dry-run leg ran at attempt 4 and the macOS test leg of Round 5 at attempt 2. The attempts before them got no runner and ran nothing.

## Not proved

- The new floors (122, 259, 259) have not run on a runner. The tagged build in 99-19 is their first run.
- The packages say 0.11.0; the version is raised in 99-19.
- The Windows package is unsigned, as before.
- RET-02 and RET-03 are copied from the plan. The phase verifier decides whether they are met.

## Self-Check: PASSED
