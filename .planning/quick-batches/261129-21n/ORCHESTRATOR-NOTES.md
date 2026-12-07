# Orchestrator notes — batch 261129-21n

- **Isolation:** `workflow.use_worktrees=false`, so `ISOLATION=none`. All 8 executors ran inline on `main`, one at a time, so there was no merge step.
- **Execution order:** o, p, q, s, v, t, u, r.
  - 21t had no `depends_on`, but it shares `gamelib-launch/tests/utils_pieces.rs` with 21o, so it was put in wave 1 after 21o.
- **Dependency cycle broken:** the 21r planner declared `depends_on: [21p, 21u]`, and the 21u planner declared `depends_on: [21p, 21r]`. The coordinator chose the order p → u → r.
  - 21u's dependency on 21r was dropped in `BATCH.json` and in 21u's PLAN frontmatter and preconditions.
  - Reasons: 21u does not edit `call_runner.rs`, and 21r's plan already re-measured its counts after both siblings had landed.
- **Baselines:** every executor after 21o was told to re-measure on its own HEAD rather than use the plan's `34ea0ec81` numbers.
- **Follow-up todos filed by items:**
  - 21p filed `2026-11-29-powershell-literal-builders-do-not-double-smart-quotes` (medium) and `2026-11-29-powershell-runner-form-mangles-a-double-quote-and-doubles-backslashes` (minor).
  - 21q filed `2026-11-29-gog-declined-setup-retry-live-check` (live-gate).
- **Owed to CI or live checks, not observed here:**
  - The cfg(unix) golden replays (21o, 21u, 21r).
  - The windows-latest run of `windows_quoting.rs` (21p).
  - A real UAC decline (21q).
  - A live quit with the wine dialog open (21t).
  - A firewall that drops UDP/53 (21s).
