---
created: 2026-11-24T00:00:00.000Z
title: 'A game title that sanitizes to nothing (CON, NUL.txt, "...") makes shortcut paths with no file stem: .desktop, .lnk and .app'
area: shortcuts
severity: minor
platform: any
ready: code
found_by: 'Phase 94 plan 94-11, porting sanitize-filename and shortcutFiles to Rust (paths goldens darwin-reserved-con, linux-reserved-con, win32-registry-reserved-con; first seen as finding 4 of 94-07).'
files:
  - src-tauri/crates/gamelib-shortcuts/src/sanitize.rs
  - src-tauri/crates/gamelib-shortcuts/src/paths.rs
  - src-tauri/crates/gamelib-shortcuts/src/exists.rs
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/paths/linux-reserved-con.json
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/paths/deltas.json
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/exists/deltas.json
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/text/stem-deltas.json
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/windows/stem-deltas.json
  - src-tauri/crates/gamelib-shortcuts/tests/fixtures/golden/remove/stem-deltas.json
---

## Problem

`sanitize-filename` returns an empty string for a Windows reserved name (`con`, `prn`, `aux`, `nul`, `com1`..`com9`,
`lpt1`..`lpt9`, with or without an extension), for a name made only of dots, and for one made only of control or
illegal characters. `shortcutFiles` does not check for that: it joins the empty name into `<Desktop>/.desktop`,
`<home>/.local/share/applications/.desktop`, `<Desktop>\.lnk` or `<home>/Applications/.app`. Two games whose titles
both sanitize to nothing then share one shortcut file, and "Remove shortcuts" for either deletes the other's.

The Rust port copies it on purpose (the goldens pin the TypeScript, and `shortcuts_exist` must agree with what the TS
writers did). The exists check for such a title looks at the stem-less path, as the TS does.

A game titled `CON` is rare; the realistic hit is a title made only of characters the filter removes (a title that is
all punctuation from the illegal set).

## Direction

Decide the fallback name (the app name is the stable one) when the sanitized title is empty, in `shortcut_files`, and
apply it in the writers and in `shortcuts_exist` together so they keep agreeing. Record the new answer in
`golden/paths` and `golden/exists` as a delta first.

## Resolution (2026-11-29)

Fixed 2026-11-29 (commit `9f57ffb71`). The defect was live in the Rust port, not only in a golden: the TS file the todo
names (`src/backend/shortcuts/shortcuts/shortcuts.ts`) was deleted by the Phase 94 port, and its Rust replacement
`shortcut_files` joined the sanitized title with no empty check, with the `golden/paths` replay pinning the stem-less
answer. The rule, in `src-tauri/crates/gamelib-shortcuts/src/paths.rs`:

- `shortcut_stem(title, app_name)` is the sanitized title, else the sanitized app name, else `None`. The fallback goes
  through `sanitize_filename` too, so a hostile app name stays one file name (T-94-20).
- `shortcut_files(platform, paths, title, app_name, windows_desktop)` takes the app name and answers `(None, None)` when
  both names sanitize to nothing, so no path with an empty file stem is produced on any platform.
- `shortcuts_add`, `write_mac_app`, `shortcuts_exist_at`/`shortcuts_exist` and `remove::plan` all name files through that one
  function with the game's app name (already validated non-empty at the dispatch), so what add writes, exists sees and
  remove removes agree. No IPC, shell or TS change was needed. The 260905-mv5 guard is unchanged: a missing or empty
  title is still never looked up by exists or remove, and add still refuses an empty title at the dispatch.

The new answer is recorded before the replays, in delta files that sit beside the recorded cases. `golden/paths/deltas.json`
(16 cases, every one whose recorded `sanitized` is empty) and `golden/exists/deltas.json` (6, the reserved-con cases,
with a second disk-free arm showing the TS's stem-less files no longer count) hold the new answer. The downstream replays
in `golden/{text,windows,remove}/stem-deltas.json` (16, 4 and 3 cases) replay the TS's tree with its stem-less names written
`<appName>.<ext>` (`tests/common/mod.rs`). They are separate files because the existing `deltas.json` of those slices carry
other delta families with their own gates. Each delta set is gated equal to the cases whose title sanitizes to nothing,
computed from the goldens' own inputs. No recorded case file, `MANIFEST.json` or existing `deltas.json` was edited.

A new end-to-end test, `two_games_whose_titles_sanitize_to_nothing_keep_separate_shortcuts`, adds a game titled `CON` and one
titled `...` through the dispatch, and showed the defect before the fix (both games shared one `.desktop`). Afterwards each
game has its own two files, exists answers true for both, and removing one leaves the other's files and its `exists` answer.

Counts: `gamelib-shortcuts` 221 passing (1 ignored) before, 232 after: lib 118 (was 113), `golden_add` 37 (was 35),
`golden_paths` 6 (was 4), `golden_text` 10 (was 9), `remove` 14 (was 13). The shell's `shortcuts` tests (24) pass, and rustfmt
and clippy `--all-targets -D warnings` are clean.

Ran on this Windows host: every target of `cargo test -p gamelib-shortcuts`, with the symlink arms running too (this
account can make symlinks, so the text and remove replays printed `0 without the Desktop symlink` and `0 skipped`). Owed to
CI (ubuntu): the same suite there, where the Unix path separators and file modes apply, and the darwin renamed Desktop link
run against real Unix symlinks.

Accepted residue: a title that literally equals another game's app name shares that game's file name, which is negligible
because app names are store ids. A stem-less file the old code left on disk is no longer looked up or removed, which is
filed as `2026-11-29-stem-less-shortcut-files-written-before-261129-cn1-are-never-removed.md`.
