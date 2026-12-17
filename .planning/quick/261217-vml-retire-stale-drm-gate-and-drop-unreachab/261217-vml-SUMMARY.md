---
phase: quick-261217-vml
plan: 01
subsystem: gamelib-steambridge
tags: [rust, steambridge, bottle-guard, source-gate]
status: complete
requires: []
provides:
  - golden_drm_launch green on main without the expired D-13 source gate
  - per_game_name without the unreachable default-name comparison
affects: [phase-97.3]
tech-stack:
  added: []
  patterns: []
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/golden_drm_launch.rs
    - src-tauri/crates/gamelib-steambridge/src/bottle/guard.rs
    - src-tauri/crates/gamelib-engine/src/bottles/paths.rs
key-decisions:
  - "Scope narrowed by the orchestrator: task 1 is the gate deletion only, with no comment sweep and no golden_launch_head.rs edit"
actuals:
  tokens: 1720
  tasks: 2
  commits: 2
commits: 2
plan_head_before: e0d8285b705b74f0648aa319ef61fb56eaf4542a
plan_head_after: f84e33a06d8c66bbb50b4f5539fbf746310b4ebc
metrics:
  duration: ~5 min
  completed: 2026-12-17
---

# Quick 261217-vml: Retire the stale DRM gate, drop the unreachable guard comparison Summary

Deleted the D-13 pre-cutover source gate that 97.3-07 turned red, and removed the bottle guard's comparison against `GameLibSteam`, which no per-game name can equal.

## Commits

| Task | Commit | Change |
| ---- | ------ | ------ |
| 1 | `ec0e3a375a` | Deleted `nothing_live_names_the_drm_seam_or_the_head` and its `rust_files` helper. The file is byte-identical to its copy at `61121790a4`. |
| 2 | `f84e33a06d` | Dropped the default-name clause from `per_game_name`, fixed the docs in `guard.rs` and `paths.rs`, renamed one guard test. No assertion changed. |

## Notes

- Hypothesis confirmed: D-13 was time-boxed to before the 97.3 cutover. The gate was red from 97.3-07 (`b8079bec91`), and `61121790a4` on the 97.3 branch had already retired it.
- Reachability proof for task 2: the only name source is `bridge_bottle_name_for`, which formats `GameLibSteamBridge-<digits>` or answers `None`; the only callers are `bottle/stop.rs:65` and `:124`, and both pass an app id.
- The two shell tests `61121790a4` also fixes (`steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload`, `steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops`) were not touched or run here.

## Verification

- `cargo test -p gamelib-steambridge --no-fail-fast`: exit 0, 83 targets, 1698 passed, 0 failed, 1 ignored.
- `--lib bottle::guard`: 11 passed. `--test golden_bottle_lifecycle`: 13 passed. `--test golden_drm_launch`: 10 passed.
- `cargo fmt --check` on gamelib-steambridge and gamelib-engine: clean.
- `cargo clippy -p gamelib-steambridge -p gamelib-engine --all-targets`: exit 0, no diagnostic naming a touched file.
- Trial merge of HEAD with `phase/97.3-bridge-cutover-gate`: no conflicted path under `src-tauri/`.

## Deviations from Plan

1. **Orchestrator scope override.** Task 1 was reduced to the gate deletion. Not done: the comment sweep over the "dark" / D-13 wording, the rename of the sibling gate in `golden_launch_head.rs`, and the plan's count gates for both.
2. **[Rule 3 - Blocking] Private cargo target dir.** The plan's `CARGO_TARGET_DIR=../GameLib-gate-target` failed to compile `golden_drm_launch` with `E0046: missing hold_page_probes`, a trait item that exists nowhere in this tree (a stale artifact from another worktree sharing that dir). All cargo runs used a session-private target dir in the scratchpad instead. The shared dir was not cleaned, so it may give the same false error to the next run from main.

## Deferred

Stale comments, left alone by the scope override (line numbers at `f84e33a06d`). Each still describes the pre-cutover state ("dark", or "nothing ... before/until 97.3"), but the head is live since 97.3-07/08:

- `gamelib-steambridge/src/lib.rs:29, 34, 41, 56`
- `src/drm/mod.rs:6, 44-45`; `src/drm/seam.rs:19-20`
- `src/head/mod.rs:4-6, 23`; `src/head/run.rs:4-5`; `src/head/ports.rs:5, 570`; `src/head/prod.rs:416, 905`; `src/head/settings.rs:10`; `src/head/known_fixes.rs:7`; `src/head/connectivity.rs:2`; `src/head/notices.rs:2`
- `src/clone/mod.rs:9`; `src/clone/runner_settings.rs:15`
- `src/overlay/mod.rs:1-2`; `src/overlay/seam.rs:29`; `src/overlay/steps.rs:22-23`; `src/overlay/prepare.rs:27`
- `src/session/mod.rs:113`; `src/session/reactions.rs:14-15, 108, 529-530`
- `tests/shutdown_head.rs:4`; `tests/shutdown_overlay.rs:5`; `tests/shutdown_reactions.rs:5`

Also deferred:

- `tests/golden_launch_head.rs:730-742`: the sibling gate's name and doc claim D-13 and "dark", while its body checks only the live D-14 half (no update gate in `head/run.rs`). The plan proposed renaming it to `the_head_holds_no_update_gate`.
- The separate TypeScript-coexistence class of "until 97.3" comments listed in the plan's objective, for the 97.3 close-out.

## Self-Check: PASSED

- Both commits are ancestors of HEAD on main.
- All three modified files exist and are in the two commits.
