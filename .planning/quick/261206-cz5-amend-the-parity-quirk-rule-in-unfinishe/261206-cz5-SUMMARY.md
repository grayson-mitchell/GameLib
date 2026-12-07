---
phase: quick-261206-cz5
plan: 01
subsystem: planning-docs
tags: [parity-quirk-rule, context-md, docs-only]
status: complete
requirements:
  - "user-decision:2026-12-06-fix-parity-quirks-as-you-go"
key-files:
  modified:
    - .planning/phases/90-steam-services-and-typescript-depot-path/90-CONTEXT.md
    - .planning/phases/91-epic-legendary-runner/91-CONTEXT.md
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-CONTEXT.md
    - .planning/phases/93-download-manager/93-CONTEXT.md
    - .planning/phases/94-humble-bundle-and-shortcuts/94-CONTEXT.md
decisions:
  - "Parity quirks are fixed as you go (own commit after the golden lands); a todo only when the fix is large, risky, or needs a human or live check"
plan_head_before: fc8119777a7aba05d9890c58c49154617688fc62
plan_head_after: 71f63ac1700c895635deec5e7bef9cf695d4aace
actuals:
  tokens: 2500
  tasks: 2
  commits: 2
completed: 2026-12-06
---

# Quick 261206-cz5: Amend the parity-quirk rule in unfinished phases Summary

Five unfinished-phase CONTEXT files now say a found quirk is copied for parity, then fixed in its own commit after its golden lands, with a todo only for large, risky or human/live-check fixes.

## What changed

- 90 D-18 (governs 90.1 and 90.2 only; todos 90.2 already filed stand) and its Deferred Ideas bullet (commit 9c3ae1b82).
- 91 D-15 (status-check tail kept, with an "Apart from quirk fixes" qualifier and a `deltas.json` note) and the D-10 simplification sentence re-pointed at the amended D-15 (commit 71f63ac17).
- 92 D-13 quirk sentence (`deltas.json` note, governs 92 and 92.1), 93 D-11 quirk sentence (D-01/D-02 tail qualified), 94 D-20 (D-25's already-filed todo noted as standing) (commit 71f63ac17).
- Each amended decision keeps its ID, carries the dated note, and keeps its 86 D-03 / 88 D-20 citations marked as the superseded origin.
- History sentences untouched: 90's D-18 record section and two 90.2 execution notes, 94 D-25's "Top-left is filed as a D-20 quirk todo."

## Verification

All plan gates pass: new wording present (6/6 in 90, 16/16 in 91-94), old phrasing 0 across all five files, coherence strings 6/6, history/tails 3 and 4 as expected, five paths prettier-ignored (no `prettier --check` carried), each commit holds only its intended files.

## Deviations from Plan

None - plan executed exactly as written.

## Notes for the orchestrator

- 91-CONTEXT.md Deferred Ideas still has "Simplifying the sign-out wipe -> a todo if research sees a simplification (D-10)." It was not among the five anchored sentences (the plan said to report any extra rather than edit), and it still reads acceptably against the amended D-10 (a todo when large/risky; otherwise own commit). Left unchanged.
- The tree's unrelated dirty `.planning` files were not touched or staged.

## Self-Check: PASSED

Both commits (9c3ae1b82, 71f63ac17) exist on main and contain exactly the intended CONTEXT files.
