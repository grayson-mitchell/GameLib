---
created: 2026-11-25T15:00:00.000Z
title: "prepareLaunch writes an empty \"Anticheats:\" log line when the anti-cheat info has an empty anticheats list"
area: launch
files:
  - src/backend/launcher.ts:793 (the second anti-cheat log call tests `info?.anticheats` for truthiness)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/expected/named-anticheat-empty-list/log.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-02 `prepare_launch` golden (D-20: kept as recorded, not fixed there).
`prepareLaunch` logs `Anticheats: ${info.anticheats}` when `info?.anticheats` is truthy. An empty array is
truthy, so an info entry with `anticheats: []` (a game the AreWeAntiCheatYet data lists with a status and
no named anti-cheat) writes a game-log line that reads `Anticheats: ` with nothing after it, followed by the
blank lines. The status line and the missing-entry case are fine; only the empty list is noisy.

## Solution

Not part of the port. After the Rust prepare step replays the golden, decide whether an empty list should
write the line, in one deliberate change recorded in `deltas.json`.

## Resolution (2026-12-03)

Closed by quick 261203-nwz (commit b3dbf8fb2).

- **Where it lived.** `src/backend/launcher.ts` was deleted by the Rust port. The line was in `gamelib-launch`
  `src/prepare/launch.rs`, `prepare_launch`, which kept the TS truthiness test (`js_truthy` on the list, and an empty
  array is truthy) and then formatted `Anticheats: {js_to_string(list)}\n\n`, which is `Anticheats: \n\n` for `[]`.
- **The decision.** An empty list writes no `Anticheats:` text. The rule is on the text: the line is written only when
  the list is truthy AND its `String()` text is non-empty, so `[""]` and `[null]` are treated like `[]`. Otherwise the
  entry is the same empty info entry (`{level: info, parts: [[""]]}`) that a game with no list writes, so the number
  and position of log entries do not change. The `Anticheat Status: <status>` line is unchanged and still records that
  the game is listed. The game page's Anticheat panel shows `Anticheat removed` for an empty list; the log does not
  adopt that wording, because it reports only what the data names and an empty list names nothing.
- **The delta.** `anticheat-empty-list-no-line` in `golden/prepare_launch/deltas.json`, swapped by
  `swap_empty_anticheat_entries` in `replay_case` (`tests/golden_launch.rs`), and listed in `DELTAS` so the replay
  fails if no case uses it. It is used by exactly the 68 recorded empty-list cases. No `expected/` file was edited.
- **The evidence.**
  - RED at HEAD: `an_empty_anticheat_list_writes_the_same_empty_entry_as_no_list` failed (8 passed, 1 failed) with
    the last entry `{"level":"info","parts":[["Anticheats: \n\n"]]}` for `[]`.
  - After: `prepare::launch::tests` 9 passed, including that test (`[]`, `[""]`, `[null]` and no info) and
    `a_named_anticheat_list_still_writes_its_line` (`Anticheats: Easy Anti-Cheat,BattlEye\n\n`, unchanged).
  - `the_prepare_launch_deltas_file_records_the_empty_anticheat_list` (runs on every OS) applies the replay's swap to
    the 582 recordings: 68 swaps, one in each case whose input list is `[]` and none elsewhere, and no `Anticheats: `
    entry with an empty value left afterwards.
  - Full `gamelib-launch` + `gamelib-launch-cli` on Windows: 427 passed, 0 failed (baseline before the edit 424
    passed, 0 failed). `cargo fmt --check` and `cargo +1.99.1 clippy --all-targets -D warnings` clean.
  - Owed to CI: `every_golden_prepare_launch_case_replays` is `#[cfg(unix)]`, so the 582-case replay runs only on the
    `rust-test` ubuntu-latest and macos-latest legs.
