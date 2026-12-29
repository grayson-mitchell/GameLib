---
phase: quick-261229-c3i
verified: 2026-12-28T21:52:30Z
status: human_needed
score: 8/8 must-haves verified
behavior_unverified: 0
overrides_applied: 0
covered_files:
  - ".planning/quick/261229-c3i-shortcuts-and-logs-fix-two-todos-in-planning-todos-pending-r/261229-c3i-PLAN.md"
  - ".planning/quick/261229-c3i-shortcuts-and-logs-fix-two-todos-in-planning-todos-pending-r/261229-c3i-SUMMARY.md"
  - "src-tauri/crates/gamelib-launch/src/runner/call_runner.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/mod.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/redact.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/runner_log.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/stream.rs"
  - "src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json"
  - "src-tauri/crates/gamelib-launch/tests/golden_redaction.rs"
  - "src-tauri/crates/gamelib-launch/tests/runner_log.rs"
  - "src-tauri/crates/gamelib-legendary/src/runner.rs"
  - "src-tauri/crates/gamelib-legendary/tests/common/mod.rs"
  - "src-tauri/crates/gamelib-legendary/tests/runner_stub.rs"
  - "src-tauri/crates/gamelib-nile/src/runner.rs"
  - "src-tauri/crates/gamelib-nile/tests/runner_stub.rs"
  - "src-tauri/crates/gamelib-shortcuts/src/add.rs"
  - "src-tauri/crates/gamelib-shortcuts/src/icons.rs"
  - "src-tauri/crates/gamelib-shortcuts/src/windows/icon.rs"
  - "src-tauri/crates/gamelib-shortcuts/tests/golden_add.rs"
  - "src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs"
  - "src-tauri/src/legendary_dispatch.rs"
  - "src-tauri/src/nile_dispatch.rs"
covered_digest: "v4:sha256:2dbbbe467239e15dfc2f782fee13455629021cf0aa883a64595d16427b6a8871"
human_verification:
  - test: "Windows: remove Balrum's desktop and Start menu shortcuts, add them again from its game page. Check Bloody Hell's too."
    expected: "Balrum's own icon; Properties name goggame-1769415595.ico. Bloody Hell keeps its icon."
    why_human: "Real .lnk writing and Explorer's icon drawing cannot run on this Mac."
  - test: "Windows: start GameLib signed in to Epic and Amazon, then open %LOCALAPPDATA%\\GameLib\\logs\\runners\\legendary.log and nile.log."
    expected: "Both dated today, holding command lines and how each run ended; the previous files are .old."
    why_human: "Needs the running app and the real CLIs."
  - test: "Windows: Verify and Repair a small Epic game, then sync one Epic game's saves by hand."
    expected: "legendary.log names games/<app>_legendary/repair.log; the sync line shows --save-path <redacted> in legendary.log and gamelib.log."
    why_human: "Needs a real account and game, and the PowerShell spawn form."
  - test: "Windows: sign out of Amazon and in again. Search nile.log for the Amazon first name, Atna and Atnr; search legendary.log for the Epic name and the Windows account name."
    expected: "Nothing found."
    why_human: "Only the real tools print the real values."
  - test: "macOS: start GameLib signed in, read ~/Library/Logs/GameLib/runners/, then launch one Epic game."
    expected: "Today's legendary.log and nile.log, previous ones .old; the launch line has args=<redacted N> and no game output."
    why_human: "Needs the running app."
  - test: "Linux: start GameLib signed in, read the runners folder beside gamelib.log."
    expected: "Today's legendary.log and nile.log with command lines and ends; previous ones .old."
    why_human: "Needs a Linux machine."
---

# Quick 261229-c3i Verification Report

**Goal:** a GOG game's Windows shortcut uses `goggame-<id>.ico`; `legendary.log` and `nile.log` are written again with
nothing private in them.
**Verified:** at `7fe4aacd21`, item diff `38e4a5747d..7fe4aacd21`.
**Status:** human_needed. No gaps. What is left needs the live app.
**Re-verification:** No.

## Observable truths

| # | Truth | Status | Evidence |
|---|---|---|---|
| 1 | A GOG shortcut takes `goggame-<id>.ico` when the folder has one | VERIFIED | `windows/icon.rs:366-381` is the first link; `add.rs:339` passes the app name for `gog` only; unit and whole-add tests pass |
| 2 | No `.ico`, or another store: same icon as before | VERIFIED | The chain below the new link is unchanged; tests and recorded goldens pass |
| 3 | A game id that is not a plain file name never enters an icon path | VERIFIED | `icons.rs` `is_plain_file_name` rejects separators, `:`, `.`, `..`, control characters; the test passes |
| 4 | Every legendary and nile run writes command line and end to its log | VERIFIED | Both `CallRunnerSeam::run` wrap the sink; `call_runner` is the only run path of the two crates; tests pass. Limits in Notes 1 and 2 |
| 5 | No CLI output reaches a runner log | VERIFIED | `RunnerLogSink::chunk` only forwards. Lines come from `report`/`log_line` only, see below; planted-output tests pass |
| 6 | `--save-path` value is in neither a runner log nor `gamelib.log` | VERIFIED | `redact.rs` `SENSITIVE_FLAGS`; plain, equals and PowerShell tests and the real-seam test pass; the sync result is not logged by the funnel |
| 7 | Home folder and its name are in no command line | VERIFIED | `reduce_part_in_home`; separator and case tests pass. Limit in Note 3 |
| 8 | Rotation once per boot; disabled logs write and move nothing | VERIFIED | `start_boot` claims before spawning, each boot guarded by a `OnceLock`; `over` and `claim_rotation` return early when disabled; shell tests over a real log writer pass |

Score: 8/8 plan truths verified.

## Privacy trace

- **Messages passed to `report`/`log_line`:** the `Running command` line, `Abort command`, `Error running command`,
  the batch-file refusal and the clean-end line. None takes a chunk or a result's text. The error message is a fixed
  string, an exit code or signal name, or `spawn <program>: <os error>` with the program reduced to its file name.
  The helper run uses `max_buffer = 0`, so a failed spawn's `stderr` cannot hold child output.
- **Prefixes:** verb plus app id or game title only.
- **Flags:** legendary `--code` and `--save-path`, and nile `--code`, `--code-verifier`, `--serial`, `--client-id`,
  are redacted. Path values (`--base-path`, `--path`, `--prefix`, `--egl-wine-prefix`) are reduced to the last segment
  or `~`. The rest are switches, numbers, platform and tags. Launches are game class, so only the argument count is
  written. Env variables appear by name only.
- **Comet:** not wrapped; only the legendary and nile seams are.

## Merge with 261229-c3e

`ec4fcf02b5` (c3e) is in the first parent. No file was changed on both sides since the merge base `7c202d4db9`, and the
c3e files are identical between `ec4fcf02b5` and `7fe4aacd21`. The nile crate tests of both items pass together.

## GOG icon path

The file name is `goggame-<id>.ico` with no separator possible, so it is always a direct child of the install folder.
`is_file` follows symlinks, so a link of that name in a game's folder is used as its target. That is the same trust as
the game's own exe, which the plan accepts.

## Test runs

| Run | Result |
|---|---|
| `cargo test` for gamelib-shortcuts, gamelib-launch, gamelib-legendary, gamelib-nile | 1664 passed, 0 failed |
| `gamelib-shell`, filters legendary_dispatch, nile_dispatch, gog_dispatch, shortcuts_native, nile_native, legendary_native | 148 passed, 0 failed |
| `cargo fmt --all -- --check`; prettier on `deltas.json` | clean |

No debt marker in the added lines.

## Notes (not gaps)

1. The system-information version probes (`gamelib-info/src/sysinfo/versions.rs`, `runner_versions`) start
   `legendary` and `nile` directly, so those two `--version` runs are not in the runner logs.
2. A game run that is still going when GameLib quits has a command line and no end line.
3. The home folder compared is `HOME` before `USERPROFILE` (`src-tauri/src/engine_dispatch.rs:74-79`). On Windows with
   `HOME` set to another folder, an argument that is the profile folder itself (`--base-path C:\Users\<name>`) would
   still show the account name. Narrow; `gamelib.log` showed it before this item in every case.
4. Outside this item: `gamelib-legendary/src/auth/login.rs` writes legendary's stderr to `gamelib.log` when a sign-in
   exits 0 and prints `ERROR: Logging in ` (only the code is masked). Not changed here.
5. Both source todos are still in `.planning/todos/pending/`.
6. UAT 99 items 46 and 48 read the runner log. It now shows commands and ends; tool output is in the per-game logs.

_Verifier: Claude (gsd-verifier)_
