---
phase: quick-261203-7fz
plan: 01
subsystem: shortcuts
tags: [rust, gamelib-shortcuts, desktop-file, lnk, proof]
status: complete
requires: []
provides:
  - "judge_write_target / WriteTarget / WriteRefused in gamelib-shortcuts proof.rs"
  - "Linux and Windows shortcut add refuse an unproven same-named item"
  - "is_gamelib_lnk proves the Electron-era .lnk form"
affects: [gamelib-shortcuts add, remove]
key-files:
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/proof.rs
    - src-tauri/crates/gamelib-shortcuts/src/linux.rs
    - src-tauri/crates/gamelib-shortcuts/src/windows/lnk.rs
    - src-tauri/crates/gamelib-shortcuts/src/add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs
    - .planning/todos/completed/2026-11-28-linux-and-windows-shortcut-add-overwrites-a-same-named-file-gamelib-did-not-write.md
decisions:
  - "A shortcut holding a heroic:// URL is refused, not rewritten (user decision, 2026-12-03)"
commits: 5
plan_head_before: 3ff64c1f1
plan_head_after: f7dab2eb3e0d6b341936641ba81b0a930b971379
actuals:
  tasks: 3
  commits: 5
completed: 2026-12-03
---

# Phase quick-261203-7fz Plan 01: Linux and Windows shortcut add refuses an unproven same-named item

On Linux and Windows an add now leaves an existing `.desktop` file or `.lnk` that GameLib cannot prove it wrote
untouched and reports it in `AddOutcome.refused`, as macOS has done since quick 261128-t0m. GameLib's own older
shortcuts, in every form it wrote, are still rewritten.

## Commits

| Task | Hash | Subject |
| ---- | ---- | ------- |
| 1 RED | `ea9407234` | test(quick-261203-7fz): a Linux add refuses a same-named item GameLib did not write (RED) |
| 1 GREEN | `ed9bfb05e` | fix(quick-261203-7fz): refuse a Linux shortcut add over a same-named item GameLib did not write |
| 2 RED | `e701c01c7` | test(quick-261203-7fz): a Windows add refuses a same-named .lnk GameLib did not write (RED) |
| 2 GREEN | `79597434f` | fix(quick-261203-7fz): refuse a Windows shortcut add over a same-named .lnk GameLib did not write |
| 3 | `f7dab2eb3` | docs(quick-261203-7fz): close the Linux and Windows same-named shortcut todo |

## User decision

The open product decision was settled by the user on 2026-12-03: an existing shortcut that holds a `heroic://` URL is
**refused**. Heroic's bytes and the pre-rebrand `gamelib-v0.1` bytes are identical, so they cannot be told apart, and
`heroic://` no longer opens GameLib. Recorded in the todo's Resolution.

## What was built

- `proof.rs`: `judge_write_target(path, proven)` using `symlink_metadata` (absent, proven, unproven, or an I/O
  failure), `WriteTarget`, `WriteRefused` (Display text `not written: {path} is not a GameLib shortcut and was left in
  place`, the macOS words). `is_gamelib_lnk` also proves the Electron-era form `gamelib://launch/?appName=`.
- `linux.rs`: `write_desktop_file` judges first, opens an absent path with `create_new`, rewrites a proven one, removes a
  half-written file on a failed write. The `#[cfg(unix)]` mode lines are untouched.
- `windows/lnk.rs`: `write_windows_shortcut` judges before the `ProcSpec` is built, so no PowerShell starts for a
  refused path. Every existing error string is unchanged inside `WriteRefused::Failed`.
- `add.rs`: one `Attempts::write_refused` helper used by `add_linux` and both `add_windows` arms (refused list, one
  fixed-words log line, failure entry).
- Delta against the TypeScript recorded in the module docs of `linux.rs`, `windows/lnk.rs`, `add.rs` and
  `golden_add.rs`; no `deltas.json` entry (no recorded case seeds an existing file; oracle deleted in 94-24).

## Behaviour change outside the add path

`remove` shares `is_gamelib_lnk`, so it now deletes an Electron-era GameLib `.lnk` it used to refuse. Intended; stated
in the proof's doc and the todo Resolution. The `remove` goldens hold no such file and did not move (14 passed).

## Verification (all on this Windows host, cargo `-j 2`)

- Baseline on the untouched tree: `cargo test -p gamelib-shortcuts` 239 passed, 0 failed (123 lib, 3, 39, 5, 6, 17,
  10, 8, 13 plus 1 ignored, 14, 1).
- Final: 248 passed, 0 failed, 1 ignored (as before) (127 lib, 3, 43, 5, 6, 17, 10, 9, 13 plus 1 ignored, 14, 1).
  Nine new tests: 2 Linux op, 2 Windows op, 2 `linux.rs` unit, 2 `proof.rs` unit, 1 real PowerShell.
- `cargo fmt -p gamelib-shortcuts --check` OK; `cargo +1.99.1 clippy -p gamelib-shortcuts --all-targets -- -D warnings`
  clean.
- No file under `tests/fixtures/`, no `Cargo.toml` and no `Cargo.lock` changed since `3ff64c1f1`.
- Older entries: 65 recorded linux cases that hold an entry, seeded with the TypeScript's own bytes, all rewritten to the
  fresh-add bytes (printed by the test).
- No `SKIPPED` line: this account creates symlinks, so the live and dangling symlink tests ran.

### RED failures (before the guard)

Linux (`linux_an_existing_desktop_file_gamelib_cannot_prove_it_wrote_is_refused_and_left_untouched`), each seed run
alone: the foreign entry and the Heroic entry were overwritten (Desktop snapshot differed); the folder seed was left
in place by the failing open but `refused` was empty. The older-entries test passed at HEAD, as planned.
Windows, each seed alone: the foreign and Heroic `.lnk` were overwritten by the scripted writer (bytes became `L`); the
folder seed made the scripted runner panic writing over a directory (Access is denied). `a_lnk_an_electron_build_wrote_is_ours`
failed at HEAD.

### Electron form without the proof change

With the guard in `write_windows_shortcut` but before the proof learned the slash form, `win32_an_existing_lnk_an_older_gamelib_wrote_is_rewritten`
failed on its third form, `the Electron target` (the quoted and unquoted forms passed). After the proof change it
passes, and the real PowerShell test shows Windows itself stores that form.

## Deviations from Plan

- **Attribution trailer:** commits end with `Co-Authored-By: Claude Sonnet 5.5`, per the session's own attribution
  instruction (the brief named Opus 5.5; the dispatch said to use the session's).
- **Task 2 commit amended once:** the `golden_add.rs` module-doc paragraph for Windows was edited after the GREEN
  commit and folded in with `git commit --amend` (unpushed), so GREEN is `79597434f`.
- **Plan frontmatter note:** the todo is staged in the docs commit as an add plus a delete (the `git mv` rename), same
  as the plan's `files_deleted`.

## Issues Encountered

- `pnpm planning-gates` ends 11 of 12: `planning-envelope-tag-gate.py` fails on
  `.planning/quick/261203-7g0-fix-the-todo-at-planning-todos-pending-2026-11-28-steampoll/261203-7g0-PLAN.md` (a
  stray trailing `</output>`, a tracked file of another batch item, not touched here). The gate that checks this todo,
  `todo-frontmatter-gate.py`, passes. This plan's own PLAN.md (untracked, not committed by me) ends with the same
  duplicate `</output>` line and would trip the same gate once committed.

## Owed to CI

The `#[cfg(unix)]` arm cannot run here: the `options.mode(mode)` block of `write_desktop_file` (creation mode `0o777`
now applies to a `create_new` open) and real Unix symlinks. The `ubuntu-latest` and `macos-latest` legs of
`rust-test.yml` run this crate's tests and compare the recorded modes.

## Known Stubs

None.

## Threat Flags

None. The plan's register (T-261203-7fz-01 to 07) is covered by the tests above.

## Self-Check: PASSED

All six source and test files and the completed todo exist; the five commits are in `git log`; the pending todo is gone.
