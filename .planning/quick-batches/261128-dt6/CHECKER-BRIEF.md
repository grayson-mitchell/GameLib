# Quick-batch 261128-dt6 — plan-checker brief

Mode: quick-batch-item. This is one item of a quick-batch, not a full phase: skip checks that need a ROADMAP phase goal.
Batch context: .planning/quick-batches/261128-dt6/PLANNER-BRIEF.md (11 launch-funnel items executed SEQUENTIALLY in catalog order; later plans intentionally build on helpers earlier plans introduce — that is not a defect, but a plan relying on something NO earlier plan creates is).

Check dimensions:
- Requirement coverage: does the plan fix what the item's todo file describes (read the todo)?
- Task completeness: files, action, verify, done present per task; 1-3 tasks
- Key links: referenced files/functions real in the current code or created by an earlier sibling plan
- Scope sanity: no unrequested behaviour changes beyond what the todo needs (flag scope creep as WARNING)
- depends_on / files_modified / files_deleted / must_haves frontmatter present and plausible
- CLAUDE.md conventions: scoped prettier --check in <verify> where prettier covers the paths; Rust spawn/shutdown rules if relevant

Do NOT edit any file. Return either `## VERIFICATION PASSED` or `## ISSUES FOUND` with a structured list (each: severity BLOCKER|WARNING|INFO, required_property, evidence, fix_hint). Keep the return under 300 words.
