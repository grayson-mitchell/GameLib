---
phase: quick-261128-t0m
plan: 01
subsystem: shortcuts
tags: [rust, macos, shortcuts, gamelib-shortcuts, ownership-proof]
requires: []
provides:
  - "write_mac_app refuses an existing ~/Applications bundle GameLib cannot prove it wrote (MacAppRefused::Unproven)"
  - "write_mac_app removes and rewrites GameLib's own bundle, so no stale file survives a re-add"
affects: [gamelib-shortcuts]
tech-stack:
  added: []
  patterns: ["named refusal enum mirroring DesktopRefused", "reuse is_gamelib_bundle + clear_proven"]
key-files:
  created:
    - .planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md
    - .planning/todos/pending/2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write.md
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/mac.rs
    - src-tauri/crates/gamelib-shortcuts/src/add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
    - .planning/todos/completed/2026-11-24-mac-shortcut-add-writes-into-existing-same-named-app.md
key-decisions:
  - "Delta against the TS recorded in prose in three module docs, not deltas.json (no recorded case to key it to; oracle deleted in 94-24)"
  - "No TS or renderer change: no error-to-message mapping exists to extend"
status: complete
estimate:
  tokens: 65000
actuals:
  tokens: 21000
  tasks: 3
  commits: 5
plan_head_before: 5fe4496ce7774ddf5647c5816ba34bc636d8858e
plan_head_after: 5219b815c71c48ae788851076fc90a56c23660e8
completed: 2026-11-28
---

# Quick 261128-t0m: Refuse or replace an existing same-named macOS .app on shortcut add

**A macOS shortcut add no longer writes into a `~/Applications/<title>.app` it did not create: an unproven bundle is refused with a named error and left byte for byte, and GameLib's own bundle is removed and rewritten so no stale file survives.**

## What changed

- `mac.rs`: new `MacAppRefused { Unproven(PathBuf), Io(String) }` (Display, Error). `write_mac_app` now returns `Result<MacAppWritten, MacAppRefused>` and, before any write, judges what stands at the bundle path with `symlink_metadata` + the existing `is_gamelib_bundle`. Unproven (foreign or missing `run.sh`, foreign `Info.plist`, a regular file, a symlink) is `Unproven`; a proven bundle is cleared with the existing `clear_proven(&bundle, false)` and rewritten fresh; NotFound carries on; any other stat error is `Io` (so a regular file at `~/Applications` stays an I/O failure naming both paths).
- `add.rs`: `add_mac` pushes an `Unproven` bundle into `refused` and `failed`, and notes the fixed-words log line `shortcuts add: an existing Applications bundle GameLib did not write was left in place` (no path, no title).
- Delta against the TS recorded in the module docs of `mac.rs`, `add.rs` and `golden_add.rs`. No `deltas.json`, fixture, `TWINS` row, `TS_TEST_COUNT` (still 25) or dependency changed.

## RED failures

- Task 1 test `darwin_an_existing_applications_bundle_gamelib_cannot_prove_it_wrote_is_refused_and_left_untouched` (loops three seeds, aborting at the first failure): at HEAD, seed "foreign run.sh" failed the "untouched" snapshot assertion (GameLib's `Info.plist` and `run.sh` had overwritten the foreign bytes; the foreign `their.icns` was kept). Seeds "no run.sh" (Info.plist overwritten, `refused` empty) and "a regular file" (I/O error, `refused` empty) were not reached at RED because the loop stops on the first failure; they are asserted green at GREEN.
- Task 2 RED: golden test `darwin_an_existing_applications_bundle_gamelib_wrote_is_replaced_with_no_stale_file_left` failed with `shortcut.icns` and `stale-from-an-earlier-add.txt` "written but not in the golden"; `mac::tests::a_gamelib_bundle_is_removed_and_rewritten` failed ("the extra file is gone"). The four other mac.rs unit tests passed at RED (refusal already true from Task 1).

## Final counts

`cargo test -p gamelib-shortcuts`: 209 passed, 0 failed, 1 ignored (baseline 202). By target: lib 103, golden_add 37, golden_get_icon 5, golden_paths 4, golden_steam 17, golden_text 9, golden_windows 7, icns 13 (+1 ignored), remove 11, run_sh_quoting 3. `cargo fmt --check` and `cargo +1.99.1 clippy --all-targets -D warnings` exit 0. `pnpm planning-gates` 12/12. Prettier `--file-info` reports every touched path ignored or parserless, so no `npx prettier --check`.

## Renderer trace

For `notify: true` the whole `AddOutcome` is answered and Rust raises `notice::ADD_FAILED` because `failed` is non-empty. For `notify: false` (store managers) `dispatch` rejects with `Could not write shortcuts: <bundle>: not written: <bundle> is not a GameLib shortcut and was left in place`. `src/backend/sidecar/shortcutsResolvers.ts` collapses the outcome to `existsAfter`, and `src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts` reads only that boolean, so no error-to-message mapping exists to extend and no TS changed. Presence quirk: `exists::shortcut_path_present` answers presence, not ownership, so after a refused add `existsAfter` is `true` (the foreign bundle is there) and the toggle shows no inline failure. Filed, not fixed.

## Follow-up todos filed

- `.planning/todos/pending/2026-11-28-shortcut-exists-reads-a-foreign-same-named-item-as-a-gamelib-shortcut.md` (minor)
- `.planning/todos/pending/2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write.md` (medium)

The source todo is closed in `.planning/todos/completed/` with a `## Resolution`.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | `14928d118` | test: a foreign same-named Applications bundle is refused and left untouched |
| 1 GREEN | `d002688b4` | fix: refuse a macOS shortcut add into a same-named .app GameLib did not write |
| 2 RED | `6e469b79e` | test: re-adding over GameLib's own bundle leaves no stale file |
| 2 GREEN | `0c35b55bf` | fix: replace GameLib's own same-named .app on re-add; record the delta against the TS |
| 3 | `5219b815c` | docs: close the same-named .app todo; file the follow-ups |

## Deviations from Plan

None to the plan's work. One environment incident: the git index is shared with a concurrent session (quick 261128-spr), and `d002688b4` swept in that session's staged zero-line rename of `.planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md` (its content landed in that session's own `f41ec7174`). The file is correct in the tree; history was not rewritten. `git rev-list --count 5fe4496ce..HEAD` reads 9 because four spr commits interleaved; the five this plan made are counted by `--grep`.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

All five commits are ancestors of HEAD; the three source files, the closed todo and both new todos exist.
