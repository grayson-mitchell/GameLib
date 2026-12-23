---
phase: quick-261223-n3w
plan: 01
subsystem: gamelib-steambridge
tags: [rust, crossover-clone, shutdown-contract, drm, review-fix]
status: complete
requirements-completed: [97.1-REVIEW-WR-05, 97.1-REVIEW-WR-02, 97.1-REVIEW-WR-03, 97.1-REVIEW-WR-07]
key-files:
  modified:
    - src-tauri/crates/gamelib-steambridge/src/clone/detect.rs
    - src-tauri/crates/gamelib-steambridge/src/clone/build.rs
    - src-tauri/crates/gamelib-steambridge/src/clone/flights.rs
    - src-tauri/crates/gamelib-steambridge/src/bottle/stop.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/drm/steps.rs
    - src-tauri/crates/gamelib-steambridge/src/overlay/steps.rs
    - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
    - src-tauri/crates/gamelib-steambridge/src/head/prod.rs
    - src-tauri/crates/gamelib-steambridge/tests/shutdown_clone.rs
actuals:
  tokens: 20500
  tasks: 3
  commits: 4
commits: 4
plan_head_before: f1e4b1f2b373286ac6fea8a7711d85cbef5e81c5
plan_head_after: 67146ddd997dbc6d6cc71eb53a11be538bc73b6d
completed: 2026-12-23
---

# Quick 261223-n3w: the 97.1 review warnings WR-05, WR-02, WR-03 and WR-07

A linked CrossOver root is refused, the clone core's removals run on the blocking pool and stop at a quit, the
blocking threads hold their own shutdown registrants, and the GameMaker exe scan runs off the async worker.

## Commits

| Finding | Hash | Subject |
| --- | --- | --- |
| WR-05 | `a7879a74e1` | refuse a symlinked CrossOver root before anything is written through it |
| WR-02 | `22be2b5659` | run the clone core's removals off the async worker and stop them at a quit |
| WR-03 | `ac8af376ed` | hold the shutdown registrant for as long as the blocking work runs |
| WR-07 | `67146ddd99` | scan the GameMaker exe off the async worker and stop at a quit |

## Red runs

Where the API under test did not exist yet, it was first added with the old behaviour (a stub `Removals`, the
extracted `select_on_blocking`, `file_contains_probe` with an unread token) and the test run against that.

**WR-05** (`detect.rs`, `shutdown_clone.rs`)

- `a_linked_crossover_root_is_refused_before_any_tool_runs`: detect.rs:349 `cannot read CrossOver ntdll for 26.3.0.39832; supported 26.3.0.39832`
- `a_drm_clone_...` and `an_overlay_clone_never_writes_through_a_linked_crossover_root`: `the tree behind the link changed`
- `a_drm_clone_...` and `an_overlay_clone_never_copies_into_a_link_its_first_copy_left`: `the victim changed`
- Green before and after by design, since they hold existing behaviour: `a_linked_parent_folder_is_still_allowed`, `a_missing_root_is_still_allowed_for_the_overlay`.

**WR-02**

- Prune, both policies: `left: ["crossover-25.0.0.1", "crossover-25.0.0.2", "crossover-25.0.0.3"] right: []`
- Refused cached runner, both: `left: Ready(..) right: Cancelled`
- Failed build, both: `left: Failed { step: "clone" / "runner-clone", cause: "clone bin symlink missing or changed" } right: Cancelled`
- Between the two copies, both: `left: Ready(..) right: Cancelled`
- `flights.rs`, against the stub: `left: Done(true) right: Cancelled`; `the removal answered Done(false)`; `left: Done(false) right: Cancelled`
- `build.rs` `a_new_flight_waits_for_a_removal_still_running_before_it_looks_at_its_runner`, with every call site wired but `front` not waiting: `left: 1 right: 0` (a tool ran).
- The refused-runner test stops at its first assert when red, so its second and third calls were not seen red there; the `build.rs` test covers the wait.

**WR-03**

- Dropped stage end, dropped setup ends and dropped select: `left: [] right: ["steambridge-drm"]`
- Stage end and setup ends asked after the quit: panicked at ports.rs:738 and steps.rs:595 (engine ops ran).
- Select cancelled before its work starts: `left: Null right: {"files": [], "status": "cancelled"}`
- The dropped select's job-cancel assert was not reached in that run. Checked afterwards by removing the `CancelOnDrop` line: `the dropped call cancelled its job`. Restored, green.
- `a_wineserver_end_awaited_on_the_heads_runtime_kills_and_reaps` and `tests/shutdown_overlay.rs` pass unchanged.

**WR-07**

- Quit mid-scan: `left: GameMakerSignals { matched: true, data_win: true, d3d11_import: true, msaa_probe: true }`, expected `data_win` only.
- Token already cancelled: `left: Found right: Stopped`

## Closing checks

- Full crate suite, second run: `suites=90 passed=1784 failed=0 ignored=1`, exit 0.
- First run: `suites=90 passed=1783 failed=1 ignored=1`. The failure was `golden_launch_flow`
  `a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`
  (`registrants left held: ["steambridge-deadline"]`, no emits). It passed 4 of 5 isolated re-runs at load average 18.
  It is already logged in `.planning/todos/pending/2026-12-20-rust-ci-test-failures-outside-phase-92-2.md` and the
  2026-12-17 Windows todo as timing-dependent. It was not run on the base commit here, and it was not changed.
- Clippy (`--all-targets --no-deps -- -D warnings`): exit 0.
- `cargo fmt --check`: exit 0.
- No golden recording changed.

## Deviations from Plan

- `prune_stale` has no separate token check before each candidate: `Removals::run` answers `Cancelled` without
  running once the token fired, which puts the name in `skipped`.
- The dropped-select, stage and setup tests were written against the old behaviour in one run, as described above.

## Notes for the orchestrator

- `git checkout -- drm/ports.rs` (used to undo the one-line mutation check) fired `.husky/post-checkout`, which ran
  `pnpm i` and `pnpm download-helper-binaries` in this worktree. Everything it wrote is gitignored
  (`node_modules/`, `public/bin/*`, `.husky/_/`); the tracked tree is clean. It also downloaded release binaries
  from GitHub.
- The pre-commit hook skipped prettier at commit time (no `node_modules` then); the commits touch only `.rs` files.
- `graphify update .`, the 97.1 ledger, STATE.md and ROADMAP.md were left alone.

## Self-Check: PASSED

The four commits are ancestors of HEAD and all ten listed files are in their diff.
