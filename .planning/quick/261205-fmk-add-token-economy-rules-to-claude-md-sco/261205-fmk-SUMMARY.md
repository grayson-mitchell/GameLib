---
phase: quick-261205-fmk
plan: 01
subsystem: project-instructions
tags: [claude-md, token-economy, subagent-dispatch, discipline]
status: complete
requires: []
provides:
  - "CLAUDE.md `## Token economy (subagent dispatch)` section (executor dispatch context, carry-forward obligations, filtered test/build/lint output)"
affects: [every session and subagent that loads CLAUDE.md]
tech-stack:
  added: []
  patterns: ["unmarked CLAUDE.md section outside every GSD-marked region"]
key-files:
  created: []
  modified: [CLAUDE.md]
decisions:
  - "Token-economy rules live in an unmarked CLAUDE.md section between Conventions and Architecture, not as a seventh Conventions row, so the six-row index and the 7-marker count stay true"
metrics:
  duration: "~2 min"
  completed: 2026-12-05
actuals:
  tokens: 600
  tasks: 1
  commits: 1
plan_head_before: 608b0531caa5692b2df12c97b66d0ca90223164c
plan_head_after: 399249f37299c27c04a342ed2c9ca06432a0018e
---

# Quick 261205-fmk Plan 01: Token economy rules in CLAUDE.md Summary

CLAUDE.md now has a 25-line, discipline-only `## Token economy (subagent dispatch)` section. It
covers three rules. Executors get only the SUMMARY.md files their plan depends on, and read only
the frontmatter or the relevant section. Carry-forward obligations go into the receiving PLAN.md.
Test, build and lint output is filtered to failures plus the summary line. The section also states
the 2026-12-05 evidence: 26 → 101 calls per executor, 70k → 344k median peak context, ~36k of
test/build output per executor.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 | Insert the Token economy section between Conventions and Architecture | 399249f37 | CLAUDE.md |

## Verification

- The plan's `<automated>` chain printed `ALL-GATES-PASS`. That chain covers: prettier file-info
  not-ignored, `prettier --check` green, section order, a byte-identical diff of the rest against
  608b0531c, "Six conventions", 8 table lines, 7 start markers, a 25-line section inside the
  14-28 band, and all 11 literals.
- `git show --stat HEAD` lists CLAUDE.md alone (25 insertions). The commit deletes nothing.

## Deviations from Plan

None. The plan ran exactly as written. The commit landed on `main`. This is sanctioned because
`.planning/config.json` sets `git.allow_default_branch_commits: true` and this was a sequential
dispatch.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: CLAUDE.md section `## Token economy (subagent dispatch)`
- FOUND: commit 399249f37 (ancestor of HEAD)
