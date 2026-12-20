---
phase: quick-261220-kcm
plan: 01
status: complete
subsystem: steam
tags: [steam, direct-launch, golden, status-frames]
key-files:
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/dl--launch-spawn-error-failed-notice.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/deltas.json
key-decisions:
  - A Steam direct launch that never started sends no status frame, only the direct-launch-failed notice
requirements-completed: [todo-2026-12-05-steam-direct-launch-spawn-that-never-started-sends-done]
completed: 2026-12-20
commits: 2
plan_head_before: 1f0b13fe848ed46ef28c6b6ae4f4ebb17b7539a5
plan_head_after: 137fac7727221c276bdbebf7af7307abee7bbda1
---

# Quick 261220-kcm Summary: no done frame for a direct-launch spawn that never started

A Mac-native "launch without Steam" whose spawn fails now logs the error, sends no `gameStatusUpdate`
frame or bus event, and answers `false`, so only the `direct-launch-failed` notice is pushed. A launch
that started still goes `playing` then `done`.

## Commits

- `d2e4594e48` (RED): `test(quick-261220-kcm): record that a spawn that never started sends only the notice`
- `137fac7727` (GREEN): `fix(quick-261220-kcm): a Steam direct launch whose spawn never started sends no done frame`
- No style commit: `cargo fmt --check` was clean.

## Tests

- RED: `golden_direct_launch` 3 passed, 1 failed (emits and bus of the amended case only).
- GREEN: `golden_direct_launch` 4 passed, `compared 43 floor 43`.
- Full `gamelib-steamlaunch` suite: every target ok, 0 failed.
- `cargo fmt -p gamelib-steamlaunch --check` clean; `cargo clippy --all-targets -- -D warnings` finished
  with no warnings.

## TDD Gate Compliance

RED (`test`) precedes GREEN (`fix`). No refactor commit.

## Deviations from Plan

None in the code. Two execution notes:

- The pre-commit hook skipped its prettier check (no `node_modules` in the worktree). The plan had already
  established that none of the three files is prettier-checked.
- The crate gates ran in the foreground, not in the background.

## Left for the coordinator

- Run `graphify update .` on main after the merge.
- Move the todo `2026-12-05-steam-direct-launch-spawn-that-never-started-sends-done.md` and update
  STATE.md / BATCH.json.

## Self-Check: PASSED

The three modified files are in the diff from `1f0b13fe84` (and no others); `d2e4594e48` and `137fac7727`
are on the branch.
