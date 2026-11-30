# Orchestrator notes — batch 261128-dt6 (run unattended overnight)

Deviations from the quick-batch workflow, and why:
- Task file copied into .planning/ (create refuses paths outside .planning/).
- Planning ran sequentially (concurrency 1); plan checkers ran in parallel (read-only, saves hours).
- Planner/checker prompts reference shared PLANNER-BRIEF.md / CHECKER-BRIEF.md instead of inlining the catalog.
- isolation=none (workflow.use_worktrees=false): executors run sequentially on main; merge step skipped.

Decisions needing the user's review:
- dtc: checker WARNING (scope) — plan changes the stored played total from floor to round (46 golden totals move via one delta). Todo asked to "decide whether"; force-proceeded, isolated in its own commit (Task 2) so it can be reverted alone.
- dth: depends_on gained dte, dtg (checker WARNING; mechanical edit by orchestrator).

## Stopped: usage limit (2026-11-28)
- complete + verified: dt7 (238abf36c), dt8 (da1fdffa5) — `quick-batch complete` recorded both.
- dt9: executor was still running at the stop; check `git log` and whether <dt9 dir>/261128-dt9-SUMMARY.md exists.
- dta..dth: planned + checked, not executed. Run 2 (batch-2-independent) not started.
- Plan/SUMMARY/VERIFICATION docs and these briefs are uncommitted.
- Resume: `/gsd-quick-batch --resume 261128-dt6` (sequential; a dt9 SUMMARY on disk routes it to verification, not re-execution).
- dte: verifier WARNING — TS test double src/backend/testUtils/fakeLaunchFlightTransport.ts still keys flights by runner:appName (test-only, not production). Follow-up candidate.
- dtg: verifier judged the two-Plays-during-restart double-launch race not a new production risk (Rust wakes both joiners in one burst, flights.rs:219-229). Unverified assumption: Steam ignores a second steam:// URL for a starting game.
