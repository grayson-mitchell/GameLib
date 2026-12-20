---
phase: quick-261220-gsm
plan: 01
subsystem: gamelib-gog
tags: [gog, setup, wine, wr-30]
key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/game/mod.rs
    - src-tauri/crates/gamelib-gog/src/game/move_install.rs
    - src-tauri/crates/gamelib-gog/src/game/update.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
key-decisions:
  - "A curable setup failure (or a setup returning after shutdown began) takes the installed_games mark back after move and update; an incurable one keeps it. No user notice added."
actuals:
  tokens: 6300
  tasks: 2
  commits: 2
plan_head_before: 2f50c8bb74
plan_head_after: 2ad4f932ec2732a3391bf65425262f9b70ba5f68
completed: 2026-12-20
status: complete
---

# Quick 261220-gsm: GOG setup that fails after a move or update is run again

A GOG setup that fails curably after a move or an update now takes the game out of the bottle's `installed_games`, so the
next Play runs the setup again under the launch hook's one-retry bound (WR-30).

## Commits

- `75b9d0e1ed`: move path, new `game/setup_retry.rs` (`owes_rerun`, `mark_folders`, `settle_setup_mark`), unit and golden tests
- `2ad4f932ec`: update path, incurable-keeps-the-mark test, both delta entries amended

## Verification

- The move golden assertion failed at HEAD before the fix.
- `cargo test -p gamelib-gog` (whole suite, `CARGO_TARGET_DIR=GameLib-batch-target`): every target passes.
- `cargo fmt -p gamelib-gog --check`: exit 0.

## Deviations from Plan

None. The incurable-keep test reaches `language` as planned.

## Left open

- No live test on a real bottle.
- A CrossOver bottle outside the default Bottles folder is not covered (noted in `mark_folders`).
- The plan's "Decision for user" (notice on a permanent skip) is unanswered; no notice was added.

## Self-Check: PASSED

Both commits are on HEAD and `setup_retry.rs` is tracked.
