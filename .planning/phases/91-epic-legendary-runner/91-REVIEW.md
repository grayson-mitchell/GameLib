---
phase: 91-epic-legendary-runner
reviewed: 2026-12-12T00:00:00Z
depth: standard
files_reviewed: 10
files_reviewed_list:
  - src-tauri/crates/gamelib-launch/Cargo.toml
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-legendary/Cargo.toml
  - src-tauri/crates/gamelib-legendary/src/library.rs
  - src-tauri/crates/gamelib-legendary/src/parse/progress.rs
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
  - src-tauri/crates/gamelib-legendary/tests/golden_move.rs
  - src-tauri/crates/gamelib-proc/src/spec.rs
  - src-tauri/crates/gamelib-proc/tests/spec_runner.rs
findings:
  critical: 0
  warning: 2
  info: 3
  total: 5
  necessity: 0
status: issues_found
---

# Phase 91: Code Review Report

**Reviewed:** 2026-12-12T00:00:00Z
**Depth:** standard
**Files Reviewed:** 10
**Status:** issues_found

## Summary

Incremental re-review of the `769f3793fa..HEAD` changes in ten files. The focus was plans 91-23 (the Windows move's
`join_path` and `dirname` for the target platform, the `golden_move` win32 rewrite, the progress source scan) and 91-24
(`spawn_program` in `gamelib-proc`). Those files have since taken Phase 91.1 and 91.2 edits (the abort claim, the
sanitized log stream, the library mirror, the robocopy rework). I read the current non-test code of `move_install.rs`,
`spec.rs`, `progress.rs`, the changed `call_runner.rs` hunks and the changed `library.rs` hunks. I did not re-audit the
91.1 and 91.2 test bodies in `call_runner.rs` and `library.rs`.

`necessity-review.md` was read. No necessity finding was raised.

What held up:

- `spec.rs` `spawn_program`: no defect found. A bare name is untouched, so there is no cwd search and no planting
  surface. Rooted, drive-qualified and `\\?\` programs are untouched. A relative `cwd` joined with a relative program
  still resolves consistently against the parent. The spawn still goes through `gamelib-proc` with the registrant held,
  so nothing breaks the Rust spawn and shutdown contract. The new `spec_runner` test passes on unix without the fix; it
  can only fail on Windows, which the doc comment says.
- `library::dirname_win32` and `move_install::folder_name` / `strip_win32_root`: I traced the drive, drive-relative, UNC,
  trailing-separator and root cases against Node's `path.win32`. They agree. Every index is taken at an ASCII
  separator, so a non-ASCII path cannot panic on a char boundary.
- `progress.rs` parser: whole-line buffering, `begin_run` ordering against `set_current_download_size` in `eos.rs`
  (the sink is built first, then the size is set) and the lock order in `claim_in` against `registered_id_for`
  (aborts, then claims; no inversion) are all sound.
- `deltas.json` parses and its key list matches `deltas_names_the_replay_differences`.

Scratch check for WR-01: I compiled `join_path` (lines 229-284 of `call_runner.rs`) on its own and ran it. Output:
`join_path(true, "C:\\", "..")` gives `.`, and `join_path(true, "C:\\a", "..\\..\\x")` gives `x`. Node's
`path.win32.join` gives `C:\` and `C:\x`.

## Structural Findings (fallow)

None were provided.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: `join_path(true, ..)` lets `..` pop a drive root and answers a path on the current drive

**File:** `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:229-284`
**Issue:** Plan 91-23 made `join_path` keep a UNC root because collapsing it "would turn `\\server\share\..` into a path
on the current drive". A drive root is the same class and was not handled. For `C:\Games` the segments are `["C:",
"Games", ..]`. A `..` pops `"C:"` as if it were a folder, and `absolute` is false for a drive path (it only tests a
leading separator). When the stack empties, the next `..` is kept and the result is relative:

- `join_path(true, "C:\\", "..")` gives `.` (`path.win32.join` gives `C:\`)
- `join_path(true, "C:\\a", "..\\..\\x")` gives `x` (win32 gives `C:\x`)
- `join_path(true, "C:\\a\\..\\..", "x")` gives `x` (win32 gives `C:\x`)

A relative result is resolved against the process's working directory. `destination_of` joins the user's chosen folder to
the install's folder name, and the Windows move feeds that result to robocopy, to the library record and to
`legendary move --skip-move`. A chosen folder containing `..` is unlikely, but `join_path` also builds the runner binary
path from a configured directory. Wherever it happens, the result silently loses the drive. It does not error.
**Fix:** Treat a drive spec as a root, as the UNC branch does. Strip a leading `X:` (and a following separator) into a
`drive_root`, set `absolute` from it, let `..` stop at it, and prepend it at the end:

```rust
let mut drive_root: Option<String> = None;
if windows {
    let b = combined.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && unc_root.is_none() {
        drive_root = Some(combined[..2].to_string());
        segments.remove(0); // the "C:" segment
    }
}
// ...in the ".." arm: pop only `kept`, and when `drive_root.is_some()` or `absolute`, never push ".."
// ...at the end: format!("{drive}\\{joined}") when the root was followed by a separator, `{drive}{joined}` when not
```

Add the three cases above to the `join_path` tests.

### WR-02: The derived Windows move progress figures follow one file, not the tree

**File:** `src-tauri/crates/gamelib-launch/src/move_install.rs:315-340` (`robocopy_bytes_and_eta`), used at `:631`
**Issue:** The 91.2-20 change sends `bytes = tree_total * percent / 100` and an ETA from that. Robocopy's percent runs
from 0 to 100 for each file (the delta `move-windows-robocopy-progress-has-bytes-and-eta` says so). With `/NDL /NJS`,
every file prints its own percent. For a game folder of thousands of files, most progress chunks read 100%. The renderer
is then told "the whole tree is moved, ETA 0:00:00" for most of the move, and the ETA restarts for each large file. The
old behaviour (blank) was honest. The new one is a wrong figure shown to the user. The delta text acknowledges this and
defers the check to Phase 99, but the code ships it as a user-visible number now.
**Fix:** Either leave `bytes` and `eta` blank until the figure can be cumulative, or make it cumulative. For the second,
have the walk return a name-to-size map (`walk_size` already visits each file), keep a running `completed` total in the
observer, and add the size of the file that just finished each time `current_file` changes. Then
`bytes = completed + size(current) * percent / 100`. Keep the blank fallback when the map has no entry for a file name.

## Info

### IN-02: The regex-shorthand guard is described as crate-wide but scans one file

**File:** `src-tauri/crates/gamelib-legendary/Cargo.toml:39-43`, `src-tauri/crates/gamelib-legendary/src/parse/progress.rs:748-756`
**Issue:** The Cargo comment says "The patterns are guarded by the source scan in `src/parse/progress.rs`". The scan
reads only the code of `progress.rs`. The crate's other patterns (`eos.rs:164` and `:547`, `auth/mod.rs:47-57`,
`disk/metadata.rs:486`) are not scanned, and neither are the five patterns in `gamelib-launch/src/move_install.rs`. Its
Cargo comment now admits "nothing in the build rejects a shorthand". The scan's list (`d D s S w W`) also omits `\b` and
`\B`. JS defines those over ASCII word characters, while a unified `regex` build can make them Unicode-aware. No pattern
holds a shorthand today. This is only a gap in the guard and in the wording around it.
**Fix:** Narrow the Cargo comment to "the progress patterns", or move `class_shorthands_in` to a shared test helper and
run it over each pattern-bearing file (`include_str!` of `eos.rs`, `move_install.rs`, `auth/mod.rs`). Add `b` and `B`
to the matched set.

### IN-03: `golden_move`'s win32 check computes its expectation with the function under test

**File:** `src-tauri/crates/gamelib-legendary/tests/golden_move.rs:640-653`, `:1414-1455`
**Issue:** `win32_rewrite` builds `destination` and `parent` with `join_path(true, ..)`, and
`a_windows_case_records_the_win32_destination` compares the mover's argv, the recorded state and the legendary
`commandParts` against `join_path(true, &new_base, APP)` again. The same function produces the expected and the actual
value, so a wrong `join_path` (WR-01 is one) cannot fail these tests. The independent assertions are only
`!destination.contains('/')` and `starts_with('\\')`. The `move_install.rs` unit tests do pin literal win32 strings, so
the path form is covered there, but the golden replay's "win32 rewrite" is not an independent oracle.
**Fix:** Give the rewrite literal expected strings for the six `windows` cases (for example `\HOME\Moved\<name>` derived
from the fixture, not computed), or assert against `path.win32.join` values recorded by the oracle for these inputs.

### IN-04: `gamelib-legendary/Cargo.toml` has a displaced comment and redundant dev-dependencies

**File:** `src-tauri/crates/gamelib-legendary/Cargo.toml:36-47` and `:62-68`
**Issue:** The `tokio-util` entry and its comment were inserted between the `regex` comment block and the `regex`
line, so "The version the lockfile already holds." now reads as the end of the `tokio-util` note and `regex` has no
comment. `gamelib-knownfix` and `gamelib-wine` are now regular dependencies (lines 26-27) but are still listed in
`[dev-dependencies]` under "The scaffold tests build a `LaunchCtx`..." with no extra features, so the two dev entries do
nothing.
**Fix:** Put `tokio-util` and its comment above the `regex` comment block (or below the `regex` line). Delete the two
redundant `[dev-dependencies]` lines and their comment.

## Prior round findings (carried, not re-counted)

### IN-01: The two new todo references are worded differently, and one uses a `Todo:` marker token

**File:** `src-tauri/crates/gamelib-launch/src/move_install.rs:558`, `src-tauri/crates/gamelib-legendary/src/eos.rs:384`
**Issue:** The two reworded comments point at their todos in different ways:

- `move_install.rs` writes `Todo: 2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.`
- `eos.rs` writes `todo 2026-12-02-legendary-eos-declined-prefix-is-silent-and-a-game-without-a-wine-version-throws records it.`

The `Todo:` form is a colon-terminated marker token. The verifier's case-sensitive `TBD|FIXME|XXX` regex does not match
it, but a case-insensitive debt-marker scan would (for example `rg -i 'todo:'`, or an IDE TODO pane). That would bring
back exactly the kind of marker match gap 2 just removed. A single citation form would also make these references easy
to find with one grep later, for example when a todo moves from `pending/` to `done/`.
**Fix:** Use the `eos.rs` prose form in both places, with no colon marker:

```rust
// Carried from the TS for parity (D-15): robocopy does not report bytes moved or an ETA, so those stay
// blank. Recorded in todo 2026-12-03-move-install-robocopy-progress-has-no-bytes-or-eta.
```

---

_Reviewed: 2026-12-12T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
