---
phase: 94-humble-bundle-and-shortcuts
plan: 34
subsystem: shortcuts
tags: [rust, shortcuts, run-sh, desktop-entry, quoting, gap-closure, wr-04, wr-05]

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: "the Rust shortcut writers (mac.rs run_sh, linux.rs desktop_entry, icons.rs get_icon) and the recorded TypeScript goldens"
provides:
  - "mac::sh_single_quote and the run.sh command line `'<exe>' --no-gui '<url>'` (WR-05)"
  - "tests/common exe_quote_delta, assert_exe_quote_fill_is_literal, EXE_QUOTE_DELTA_REASON: the one recorded delta every darwin run.sh replays against"
  - "is_plain_file_name rejects control characters; desktop_entry omits Icon= for a control-character path (WR-04)"
affects: [94-36 signed build and 94-HUMAN-UAT deliberate behaviour changes]

actuals:
  tokens: 12000
  tasks: 2
  commits: 2

plan_head_before: 3eb14ac75a1a4770ce16b250f3a9060bf5dde0d5
plan_head_after: 367c492c7b1502a157cfd8b77db851877d96ed66

tech-stack:
  added: []
  patterns:
    - "POSIX single-quote with the quote-backslash-quote-quote escape for any path spliced into a script the shell parses"
    - "a deliberate divergence from recorded TypeScript bytes is a harness delta in tests/common, never an edited fixture"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-shortcuts/src/mac.rs
    - src-tauri/crates/gamelib-shortcuts/src/icons.rs
    - src-tauri/crates/gamelib-shortcuts/src/linux.rs
    - src-tauri/crates/gamelib-shortcuts/tests/run_sh_quoting.rs
    - src-tauri/crates/gamelib-shortcuts/tests/common/mod.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_text.rs
    - src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs
    - src-tauri/crates/gamelib-shortcuts/tests/desktop_exec_quoting.rs

key-decisions:
  - "The exe-quote delta is applied outside with_text_delta, so the apostrophe-case delta set (deltas.json) and its set test are unchanged"
  - "The delta panics unless the recorded double-quoted `<SHELL_EXE>` form is found exactly once, and the replays assert the profile's executable path holds no quote"
  - "desktop_entry drops the Icon= line for a control-character path rather than escaping it: an escaped path names a file that does not exist"
  - "The get_icon-level unit test for a control-character app name was not added: get_icon needs a ShortcutsCtx that only the integration tests build, so the is_plain_file_name predicate test (which get_icon's first guard calls) is the evidence"

requirements-completed: [SVC-05]

review-findings-fixed: [WR-04, WR-05]
---

# Phase 94 Plan 34: run.sh executable quoting and control-character icon guard Summary

`run.sh` now single-quotes the GameLib executable path with the `'\''` escape, and a control character can no longer name an icon or reach a `.desktop` `Icon=` line.

## Review findings fixed (for the review workflow to reconcile)

- **WR-05** — macOS `run.sh` double-quoted the executable path, so `$`, backtick and `\` in an install path were expanded at launch.
- **WR-04** — a control character in an app name passed `is_plain_file_name` and reached the `.desktop` `Icon=` line.

94-REVIEW-DISPOSITION.md was not edited.

## What changed

### Task 1 (tracer): WR-05 — commit 9ff98b7af
- `mac.rs`: `sh_single_quote`, used by `run_sh` for the executable. The URL half is untouched (single-quoted, `%27`), and `proof.rs` is untouched, so bundles an older GameLib wrote with the double-quoted path still prove removable (the 6 `darwin-created-*` remove cases pass unchanged).
- `run_sh_quoting.rs`: the quote-count test is now four quotes (exe pair, URL pair), first span equal to the written path. New `a_shell_exe_path_holding_shell_metacharacters_is_run_literally` runs a written bundle from a folder named with a space, `$HOME`, a backtick pair, `\`, `"`, `'` and `$(touch pwned)`: the stub receives exactly `--no-gui` and one URL, stderr is empty, no `pwned` file. Observed RED on the unchanged writer (both new/changed tests failed), GREEN after.
- `tests/common/mod.rs`: `exe_quote_delta` (panics unless the recorded form is found exactly once), `assert_exe_quote_fill_is_literal`, `EXE_QUOTE_DELTA_REASON`.
- `golden_text.rs`: `expected_case` applies the delta (text, then exe-quote, then stem); the `addclear-*` test applies it to `Applications/**/run.sh` entries of `after` only (the seeded `Desktop/` bytes keep the TS form); the stem-delta set test compares against the text-and-exe-quote form; new `the_exe_quote_delta_applies_to_every_darwin_run_sh_once` (65 cases).
- `golden_add.rs`: `replay_text` and the menu-only replace test apply the delta; the Steam-URL assertion is the single-quoted exe.
- No file under `tests/fixtures` was edited.

### Task 2: WR-04 — commit 367c492c7
- `icons.rs`: `is_plain_file_name` rejects any `char::is_control` name; unit list extended with `\n`, `\r`, `\t`, DEL, U+0085 and `x\nExec=evil`.
- `linux.rs`: `desktop_entry` writes `Icon=` only when the lossy icon path holds no control character; `name_value`'s doc updated. Every other byte unchanged; every linux golden still replays.
- `desktop_exec_quoting.rs`: `an_icon_path_with_a_control_character_adds_no_key_and_no_icon` asserts exactly `Name`, `Exec`, `Terminal`, `Type`, `Categories`, one `Exec=`, no `Icon=`, and that an ordinary path still gets `Icon=`. Observed RED with the guards reverted.

## Verification

- `cargo test -p gamelib-shortcuts --no-fail-fast`: every `test result` line ok (140 lib, 43 golden_add, 11 golden_text, 21 remove, 4 run_sh_quoting, plus the rest), 0 failed.
- `rustfmt --edition 2021 --check` over every written `.rs` path: clean (`.rs` is not prettier-managed).
- `git diff --quiet` over `tests/fixtures` and `src/proof.rs`: clean.
- Clippy (`cargo +1.99.1 clippy -p gamelib-shortcuts --all-targets`): 0 warnings. The workspace ratchet was not run whole (scoped to the one crate for time), so its per-lint "below ceiling" lines in that run are an artifact of the scope, not a result.
- `graphify update .` run after the code commits.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The menu-only replace test in golden_add.rs also compared the double-quoted golden**
- **Found during:** Task 1 verify
- **Issue:** `darwin_an_existing_applications_bundle_gamelib_wrote_is_replaced_with_no_stale_file_left` diffed the Applications tree against the raw golden, which the plan's file list did not call out.
- **Fix:** applied the same `with_exe_quote` delta to its expected case.
- **Files modified:** `tests/golden_add.rs`
- **Commit:** 9ff98b7af

**2. [Process] Task 1 was committed as one commit, not RED then GREEN**
- The new tests were run and seen failing against the unchanged writer, then the writer and harness were changed; the commit carries both. Task 2's guards were written before its test and were reverted to observe RED, then restored.

**`commits:` measured:** `git rev-list --count` from the ledger base reports 5 on the shared `main` tree because three unrelated `docs(90.2)` commits from another session landed between mine; the frontmatter `commits: 2` is this plan's own two commits.

## Known Stubs

None.

## Threat Flags

None. T-94-81 and T-94-82 are mitigated as planned; T-94-83 holds (`proof.rs` unchanged, the darwin-created remove cases pass).

## Self-Check: PASSED

- FOUND: 9ff98b7af, 367c492c7 (both ancestors of HEAD)
- FOUND: the 8 modified files, `sh_single_quote`, `exe_quote_delta`, `is_control` in icons.rs and linux.rs
