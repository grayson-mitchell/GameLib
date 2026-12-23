---
phase: quick-261224-fjb
plan: 01
status: complete
completed: 2026-12-24
requirements-completed:
  - TODO-2026-12-17-steambridge-quit-wineserver-test-intermittent
key-files:
  modified:
    - src-tauri/src/steambridge_dispatch.rs
commits: 1
plan_head_before: fea968958c7836ebbcfae5caca61e2054a23ba35
plan_head_after: eddbcea4e015b38eb7ef6f19b691ce25994f0b98
---

# Quick 261224-fjb: quit wineserver tests prove order, not time

**The two tests now pass or fail on the order of events. Neither reads a clock. Production code is unchanged.**

- Commit: `eddbcea4e0` `test(261224-fjb): prove the quit wineserver kills overlap by order, not by time`
- One file, all hunks inside `mod session_tests`.
- `runs_every_bottle_at_once`: two stand-ins each wait for the other's start marker; the test needs a count of 2 and both `.met` markers.
- `stays_inside_its_bound`: the same kill runs under the 20 s hang guard and under 400 ms; the short call must answer 0, the long one 1.

## Baseline (old tests, under load)

0 of 50 runs failed. The intermittent failure of 2026-12-17 was not reproduced, so the load results do not by themselves
show that a flake is gone. The case for the change is that neither test compares an elapsed time with a limit any more.

## Mutations in `ShellQuitWineserver::kill_all` (each undone, none committed)

| Edit | Result |
|---|---|
| A. kills one after the other | `runs_every_bottle_at_once` FAILED (count 1, expected 2), 19.88 s |
| B. fixed 5 s bound | `stays_inside_its_bound` FAILED (long call 0, expected 1), 4.87 s |
| C. fixed 60 s bound | `stays_inside_its_bound` FAILED (short call 1, expected 0), 34.76 s |

Under each edit the other rewritten test passed.

## Checks

| Check | Result |
|---|---|
| `steambridge_quit_wineserver*` | 5 passed, 0 failed |
| Load loop, new tests | 0 failed of 50 (60 process-starting loops; load average 36 before, 70 after) |
| Shell suite (`--bin gamelib-shell`) | 2173 passed, 0 failed, 2 ignored |
| Clippy `+1.99.1`, `-D warnings` | clean |
| `cargo fmt --check` | clean |
| `elapsed()` in the rewritten range | 0 |
| Stand-in left running (`pgrep`) | none |
| Tree against the commit | equal |

No prettier check: prettier has no parser for `.rs`. The pre-commit hook also skipped it (no `node_modules` at commit time).

## Deviations

- Clippy used its own target directory (`src-tauri/target/clippy-fjb`, removed afterwards) so that it could run beside the
  suite without two cargo builds sharing one target directory.
- Each `git restore` in the mutation check fired `.husky/post-checkout`, which runs `pnpm i` and
  `pnpm download-helper-binaries`. It left ignored files in this worktree only (`node_modules/`, `public/bin/`,
  `.husky/_/`); no tracked file changed.
- The commit trailer names Claude Sonnet 5.6, the model that wrote it, not the Opus 5.6 line the dispatch asked for.
- This summary was written here, as the dispatch asked, over the plan's line about not writing to `.planning/`.

## Self-Check: PASSED

`eddbcea4e0` is HEAD and `src-tauri/src/steambridge_dispatch.rs` matches it.
