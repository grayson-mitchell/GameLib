---
phase: quick-261220-gsl
plan: 01
status: complete
subsystem: gog-setup
tags: [rust, gog, wine, setup]
requires: []
provides:
  - 'gamelib_gog::setup::wine_step_answer, the reading of a setup Wine command result'
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/src/setup.rs
    - src-tauri/crates/gamelib-gog/src/launch/steps.rs
    - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
key-decisions:
  - 'A setup Wine step that did not run or has no exit code fails the GOG setup; a non-zero exit is one warning naming the code (the plan''s Decision for user, conservative branch)'
commits: 2
plan_head_before: fae27421a3e9b4b342b5e1dbab57efd645db2e1e
plan_head_after: 2f50c8bb74629fbbae6ef99e4dfd88c0a32c361e
actuals:
  tokens: 2900
  tasks: 2
  commits: 2
completed: 2026-12-20
---

# Quick 261220-gsl: A failing Wine setup step no longer counts as a finished GOG setup

On macOS and Linux, a GOG setup Wine step that was refused or did not finish now makes `setup` answer
`SetupError::Step`, with no `Setup: Finished` line and no later step.

## Commits

- `6fdab6aade` fix: `wine_step_answer` wired into `GamelibSetupSteps::run_wine_command`, with tests through `setup()`
- `2f50c8bb74` docs: the delta key in `golden/install/deltas.json`, its key test, and the `prefix_updated_hook` doc sentence

## Behaviour

| Result | Log line | Setup |
| --- | --- | --- |
| not run | `Setup: a Wine step did not run` | fails (`step`) |
| cancelled, timed out, or no exit code | `Setup: a Wine step did not finish` | fails (`step`) |
| exit 0 | none | goes on |
| any other exit code | `Setup: a Wine step exited with code <n>` | goes on |

## Verification

- RED: `golden_setup` failed to compile (`E0432`, `wine_step_answer` missing) before the change.
- `cargo test -p gamelib-gog`: exit 0, no failures; `golden_setup` 30 passed. `SETUP_FLOOR` (18) unchanged and no golden
  case fixture edited.
- `cargo fmt -p gamelib-gog -- --check` and clippy (`--all-targets --all-features -D warnings`): clean.
- Grep gates: "dropped the result" 1 to 0, `wine_step_answer` in the production impl 2, "drops the command's result"
  1 to 0, `deltas.json` 24 to 25 members.
- Prettier: omitted, every written path is outside prettier.

While the full crate test ran, a `cargo test --workspace` from `.claude/worktrees/phase-98` was building into the same
`GameLib-gate-target`. The `golden_setup` count of 30 includes this task's new test, so that binary was built from this
tree. Which tree built each of the other test binaries was not checked.

## Deviations from Plan

One process difference, no code difference: two commits (one per task, as the batch brief asks) where Task 2's done
criterion names one commit for the four files.

## Left undone

- Live check (out of band): a real Mac `gog_setup` run with a refused Wine step should log
  `Setup: a Wine step did not run` and `GOG setup failed: step`.
- The todo `2026-12-13-gog-setup-wine-step-failure-counts-as-finished.md` is not moved (left to the orchestrator).
- Decision for user still open: whether a non-zero exit should also fail the step.

## Self-Check: PASSED

The four modified files exist, and `6fdab6aade` and `2f50c8bb74` are ancestors of HEAD.
