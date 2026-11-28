# Quick-batch 261128-r4z — executor brief

You execute ONE quick-batch item on the main checkout (no worktree; items run strictly one at a time, so earlier items' commits are already on HEAD — re-read current code before editing; locate edit spots by text, not line numbers).

Required reading: your item's PLAN.md, .planning/STATE.md (READ ONLY), ./CLAUDE.md, and Skill("gamelib-conventions") where the plan touches a convention.

Constraints:
- Execute all tasks in the plan; commit each task atomically, staging EXPLICIT paths only (`git add <path>`; never `git add -A`/`.`). The working tree has unrelated untracked files under .planning/debug/, .planning/quick/261114-*, and .planning/todos/pending/ — never stage or touch them.
- The todo move (git mv pending → completed + Resolution) is part of your plan; commit it as the plan says.
- Create summary at: <item dir>/<quick_id>-SUMMARY.md with `status: complete` in frontmatter (or `status: partial`/`failed` honestly, with the reason). Do NOT commit SUMMARY.md, PLAN.md or STATE.md — the orchestrator commits docs at completion.
- NEVER invoke /gsd-quick or any other GSD command; NEVER write .planning/quick-batches/261128-r4z/BATCH.json; do NOT edit STATE.md or ROADMAP.md.
- Never use --no-verify. If a pre-commit/pre-push hook fails, fix the cause.
- Never commit a RED (failing) test on its own: run RED locally, then commit the test together with the fix that makes it pass, so every commit on main is green (bisect-safe).
- Windows dev machine: ~95 of 1011 jest suites already fail for environment reasons (CI is ubuntu-only). Judge only the tests your plan names, against their pre-change state; record any pre-existing failure you observe in the SUMMARY rather than "fixing" unrelated tests.
- If a plan precondition fails (e.g. an earlier sibling's helper is missing), STOP, write the SUMMARY with status: failed and the reason, and return.
- After code changes, run `graphify update .` (AST-only) if graphify is on PATH; do not commit graphify-out if it is gitignored.
- Return in under 200 words: status, commit hashes, test counts before/after, and anything the user must review.
