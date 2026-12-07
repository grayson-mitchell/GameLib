---
phase: quick-261129-cn1
plan: 01
subsystem: shortcuts
tags: [rust, gamelib-shortcuts, goldens, shortcut-paths]
requires: []
provides:
  - "shortcut_stem / five-argument shortcut_files with the app-name fallback"
  - "paths, exists, text, windows and remove stem deltas, each gated against the goldens' own inputs"
affects: [gamelib-shortcuts]
key-files:
  created:
    - src-tauri/crates/gamelib-shortcuts/tests/common/mod.rs
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/paths/deltas.json
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/deltas.json
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/text/stem-deltas.json
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/windows/stem-deltas.json
    - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/remove/stem-deltas.json
    - .planning/todos/pending/2026-11-29-stem-less-shortcut-files-written-before-261129-cn1-are-never-removed.md
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/paths.rs
    - src-tauri/crates/gamelib-shortcuts/src/exists.rs
    - src-tauri/crates/gamelib-shortcuts/src/add.rs
    - src-tauri/crates/gamelib-shortcuts/src/remove.rs
    - src-tauri/crates/gamelib-shortcuts/src/mac.rs
    - src-tauri/crates/gamelib-shortcuts/src/lib.rs
    - src-tauri/crates/gamelib-shortcuts/src/game.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_paths.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_text.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs
    - src-tauri/crates/gamelib-shortcuts/tests/remove.rs
    - .planning/todos/completed/2026-11-24-shortcut-title-that-sanitizes-to-empty-gives-a-stem-less-file-name.md
decisions:
  - "The fallback stem is the sanitized app name, applied inside shortcut_files so writers, exists and remove cannot disagree"
  - "Downstream stem deltas live in separate stem-deltas.json files, because the existing deltas.json of text, windows and remove carry other families with their own gates"
metrics:
  tasks: 3
  commits: 2
  completed: 2026-11-29
status: complete
commits: 2
plan_head_before: a7e154d0acb4cf0120048e6eb08d6802000cdaad
plan_head_after: 034cd2f27e5e9bad8466f037ed01f8ef911783da
actuals:
  tokens: 60000
  tasks: 3
  commits: 2
---

# Phase quick-261129-cn1 Plan 01: shortcut title that sanitizes to nothing Summary

A title that `sanitize_filename` reduces to nothing (`CON`, `NUL.txt`, `...`) now names its shortcut files by the sanitized app name, so two such games no longer share one stem-less `.desktop`/`.lnk`/`.app` that Remove deleted for both.

## What changed

- `paths.rs`: `shortcut_stem(title, app_name)` is the sanitized title, else the sanitized app name, else `None`. `shortcut_files` takes the app name and answers `(None, None)` when both are empty. Add, the macOS writer, `shortcuts_exist(_at)` and `remove::plan` all go through it with the game's app name, so they agree. The 260905-mv5 empty-title guard is unchanged.
- The new answer is recorded first as `golden/paths/deltas.json` (16 cases) and `golden/exists/deltas.json` (6), then replayed downstream through `golden/{text,windows,remove}/stem-deltas.json` (16, 4, 3). Each set is gated equal to the cases whose title sanitizes to nothing, computed from the goldens' own inputs. No recorded case file, MANIFEST or existing `deltas.json` was edited (checked against HEAD `a7e154d0a`).
- `tests/common/mod.rs` holds the shared stem-delta reader, rename rule and set gate for the text, windows and remove replays.
- End-to-end test `two_games_whose_titles_sanitize_to_nothing_keep_separate_shortcuts` (golden_add.rs): RED before the fix (both games shared `.desktop`), green after.
- The todo is in `completed/` with a Resolution, and the follow-up for legacy stem-less files is filed with triage frontmatter.

## Verification

- `cargo test -p gamelib-shortcuts` all targets: 232 passed, 0 failed, 1 ignored (baseline on the untouched tree: 221 passed, 1 ignored, all green).
- `cargo test --bin gamelib-shell shortcuts`: 24 passed.
- `cargo clippy -p gamelib-shortcuts --all-targets -- -D warnings` and `cargo fmt -p gamelib-shortcuts --check`: clean.
- `pnpm planning-gates`: 12/12. Jest `shortcutsFixtureRedaction` and `shortcutsChannelParity`: 12 tests pass.
- Local symlink skips: none. This Windows account can make symlinks, so the text replays printed `0 without the Desktop symlink`, remove `0 skipped`, and the add text replay `0 skipped`.
- Owed to CI (ubuntu): the same suite with Unix separators and modes, and the darwin renamed Desktop link against real Unix symlinks.

## Deviations from Plan

- **Tasks 1 and 2 landed in one commit (`9f57ffb71`).** The plan has Task 2 edit the same test files Task 1 compiles (`golden_add.rs`, `golden_text.rs`, `remove.rs`), so a Task 1 only commit would have left those targets red or uncompilable. The plan itself says not to push between the two. Task 3 is the second commit (`034cd2f27`).
- **Tracer gate:** the whole `cargo test -p gamelib-shortcuts` was re-run end to end before the commit instead of stopping at the paths and exists replays, since the text, windows and remove replays were already in place.
- The shared `OnceLock` is used for the text and windows stem deltas in `golden_text.rs` and `golden_add.rs` (once per test binary, not per case).
- `graphify update .` was started in the background at the end of Task 3 (it ran past 3 minutes); the graph is not committed.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or schema; the app-name fallback is sanitized like the title (T-94-20, unit test `a/b` becomes `ab`).

## Self-Check: PASSED

- FOUND: `src-tauri/crates/gamelib-shortcuts/tests/common/mod.rs`, the five delta files, the completed todo and the follow-up todo.
- FOUND: commits `9f57ffb71` and `034cd2f27`.
