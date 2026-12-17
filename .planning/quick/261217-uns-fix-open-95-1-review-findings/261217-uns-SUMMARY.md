---
phase: quick-261217-uns
plan: 01
subsystem: steam-bridge
status: complete
completed: 2026-12-17
tags: [rust, bottle-removal, shared-redists, code-review]
requires:
  - 95.1-REVIEW.md
provides:
  - every 95.1 review finding has a non-open disposition
key-files:
  modified:
    - src-tauri/crates/gamelib-engine/src/bottles/remove_core.rs
    - src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs
    - src-tauri/crates/gamelib-engine/src/bottles/remove_per_game.rs
    - src-tauri/crates/gamelib-engine/src/bottles/paths.rs
    - src-tauri/crates/gamelib-engine/tests/bridge_bottle_removal.rs
    - src-tauri/crates/gamelib-engine/tests/bottle_removal.rs
    - src-tauri/crates/gamelib-engine/tests/golden_bridge_bottle_remove.rs
    - src-tauri/crates/gamelib-steambridge/src/redist/run.rs
    - src-tauri/crates/gamelib-steambridge/src/redist/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/redist/ledger.rs
    - src-tauri/crates/gamelib-steambridge/tests/redist_ledger.rs
    - src-tauri/crates/gamelib-steambridge/tests/redist_rig/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/redist_user_cancel.rs
    - src-tauri/crates/gamelib-steambridge/tests/shutdown.rs
decisions:
  - "WR-02 runs the guarded delete on spawn_blocking over an Arc<dyn RemovalGuard>; the registrant moves into the task and back"
  - "IN-04 binds a non-empty winePrefix on a non-CrossOver wine; an absent or empty prefix is accepted"
  - "IN-05 drops the TypeScript mkdir parity: a ledger write never creates a bottle folder"
actuals:
  tokens: 7288
  tasks: 3
  commits: 7
commits: 7
plan_head_before: 81a5fb338055cca699628539e0cd15719e00e118
plan_head_after: d62e5b73ffa653d314d80c89d92167b70c0272ac
---

# Quick task 261217-uns: fix the open 95.1 review findings Summary

Seven code commits close WR-02, WR-03, WR-04, IN-02, IN-04, IN-05 and IN-07. IN-01 and IN-03 were already gone from the code, and IN-06 is skipped by user decision.

## Commits

| Finding | Commit | Change | Regression test |
| --- | --- | --- | --- |
| WR-02 | 75014bb945 | Removal registrant held from the guard's allow through the delete; delete on the blocking pool | `the_guarded_delete_holds_the_removal_registrant_and_runs_off_the_async_thread` (seen RED on both assertions) |
| WR-04 | b48011751c | Unreachable default-name comparison dropped, docs reworded | existing tests, no assertion changed |
| WR-03 | 1435dc9e8b | Empty `HasRunKey` is no key; an owed mark for it is dropped | `an_empty_has_run_key_is_never_queried_or_marked_and_the_pass_settles`, `an_owed_mark_for_an_empty_has_run_key_is_dropped_and_the_pass_settles` (both seen RED) |
| IN-04 | 833e1bd817 | `prefix_is_own_bottle` checked after the per-game rule | `a_wine_engine_prefix_that_is_not_the_games_bottle_is_refused_before_anything_runs` (seen RED), plus three allow cases |
| IN-05 | 2b5ccdb148 | `LedgerWriteError::BottleGone`; the pass stops and skips the display restore | `a_write_into_a_bottle_that_is_gone_is_refused_and_recreates_nothing`, `a_bottle_removed_during_an_installer_stops_the_pass_and_is_not_recreated` (both seen RED) |
| IN-02 | 619816f4e1 | `PassOutcome` doc says ledger keys | doc only |
| IN-07 | d62e5b73ff | Per-process sleep marker, end-anchored `pgrep` pattern | the two real-child cancel tests |

## Verification

- `CARGO_TARGET_DIR=../GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-engine -p gamelib-steambridge --no-fail-fast` (at d62e5b73ff): 107 targets ok with 2174 tests passed; one target failed, `golden_drm_launch` at 10 passed, 1 failed (pre-existing, see below).
- `npx jest src/backend/__tests__/safetyWireParity.test.ts`: 8 passed, 8 total.
- `cargo fmt -- --check` clean for both crates.
- `cargo clippy -p gamelib-engine -p gamelib-steambridge --all-targets`: no diagnostic names a touched file.

## Notes

- IN-01 was obsolete (channel and doc retired in 96.4-06, 52d8c559f6). IN-03 was obsolete (filtered in 96.1, 4d6e92b454; adapter deleted in 96.2-17, 0b25f0911c).
- WR-02 uses `spawn_blocking`, not `block_in_place` (which panics on a current_thread runtime).
- IN-04 residual: a non-CrossOver payload with an absent or empty `winePrefix` is still accepted, because recorded payloads carry none.
- IN-05 deliberately drops the TypeScript `mkdir` parity.
- `gamelib-steambridge/src/bottle/guard.rs:104` carries the same unreachable default-name comparison as WR-04. Out of scope, not changed.

## Deviations from Plan

- **[Rule 3] Stale shared cargo target.** The first `gamelib-steambridge` build failed to compile an untouched crate (`no method named t_count`): `../GameLib-gate-target` held another worktree's older `gamelib-i18n` artifact. Fixed by touching this checkout's crate sources to force a rebuild. No content change.
- IN-05: besides `restore_window`, `run_entry` returns right after `open_null_display` when the pass has stopped. Without it a marker write that found the bottle gone would still be followed by the Mono repair and the entry's installer.
- IN-05: `an_install_writes_its_ledger_inside_the_flight_...` also got a `create_dir_all` in its setup, with `seed_ledger` and `seed_marker`. No assertion changed.
- WR-02: the registrant is moved into the blocking task and returned with the answer, so a caller that stops polling does not release it mid-delete.

## Deferred Issues

- `golden_drm_launch::nothing_live_names_the_drm_seam_or_the_head` fails on main independently of this task. It asserts the shell and `gamelib-steamlaunch` never name `ProdDrmSeam`, `HeadCtx` or `head::run`, but `src-tauri/src/steambridge_dispatch.rs` (8 lines) and `gamelib-steamlaunch/src/play.rs` (1 line) already name them at the base commit 81a5fb3380, and neither file is touched here. It looks like a pre-cutover gate that was not retired at the 97.3 cutover. Not fixed.

## Left for the orchestrator

- `95.1-REVIEW-DISPOSITION.md` is edited and uncommitted (10 fixed, 1 skipped, `open: 0`).
- This SUMMARY is uncommitted. STATE.md and ROADMAP.md were not touched. Nothing was pushed.

## Self-Check: PASSED

All seven commit hashes are ancestors of HEAD, and every modified file listed above exists.
