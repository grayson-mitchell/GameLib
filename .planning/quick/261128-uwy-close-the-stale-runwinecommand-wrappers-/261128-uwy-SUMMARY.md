---
phase: quick-261128-uwy
plan: 01
subsystem: planning-todos
tags: [todo-closure, runWineCommand, wrappers]
status: complete
commits: 1
plan_head_before: f1953c9cd
plan_head_after: 7924dc74c
actuals:
  tokens: 1000
  tasks: 1
  commits: 1
key-files:
  modified:
    - .planning/todos/completed/2026-11-27-run-wine-command-shifts-the-first-wrapper-off-the-callers-wrappers-array.md
completed: 2026-11-28
---

# Quick 261128-uwy: Close the stale runWineCommand wrappers-shift todo

Moved the todo from `pending/` to `completed/` with `git mv` and appended a `## Resolution`. The defect cannot happen any more, so no code changed.

## What was done

- Task 1 (commit `7924dc74c`): moved the todo and appended a `## Resolution` section. The first 27 lines (frontmatter, Problem, Solution) are byte-identical to HEAD `e2c0ba2b2`. `severity: minor`, `platform: any` and `ready: code` are kept.
- The Resolution cites `686537757` (the TS runner deleted), the adapter copies at `runnerAdapter.ts` lines 259 and 287, the Rust by-value list at `command.rs:304`, the jest test at `runnerAdapter.test.ts:330`, and the existing `caller-arrays-mutated` delta. It closes with `No follow-ups filed.`

## Verification (all measured)

- Pending path gone; the completed file has one `## Resolution`.
- First 27 lines identical to HEAD (`diff` printed `same`); all 3 triage keys present.
- Resolution opening and closing lines both present; all 6 anchors cited.
- `npx jest src/backend/__tests__/runnerAdapter.test.ts -t runWineCommand`: 6 passed (27 skipped, 33 total).
- `src/backend/commandRunner.ts` absent; `runnerAdapter.ts` has 0 `shift`/`unshift`/`splice` calls.
- `caller-arrays-mutated` appears 3 times across `deltas.json` and `golden_wine_launch.rs`.
- Task commit holds exactly the two todo paths (A completed, D pending).
- `pnpm planning-gates`: 12/12.
- `npx prettier --file-info` reports the path ignored, so the `--check` was omitted as planned.

## Deviations from Plan

None. The plan was executed as written. Nothing was staged by anyone else before the commit (`git diff --cached --name-only` was empty). The commit is on `main`; `git.allow_default_branch_commits` is `true` in `.planning/config.json`, and the commit guard reported not protected.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: the completed todo file.
- FOUND: commit `7924dc74c` (HEAD).
