---
phase: quick-261203-nwz
plan: 01
subsystem: gamelib-launch (prepare step, per-game launch log)
status: complete
tags: [launch-log, anticheat, golden, rust]
requires: []
provides:
  - "prepare_launch writes no Anticheats text for an empty (or empty-text) anti-cheat list"
  - "golden/prepare_launch delta anticheat-empty-list-no-line, used by exactly the 68 empty-list cases"
affects: [golden/prepare_launch replay]
tech-stack:
  added: []
  patterns: ["golden delta as a pure, uncfg'd swap helper shared by the unix replay and a cross-platform recordings test (galaxy-delta pattern)"]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/deltas.json
  moved:
    - .planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md -> .planning/todos/completed/
decisions:
  - "An empty anti-cheat list writes no Anticheats text: the line is written only when the list is truthy AND its String() text is non-empty; otherwise the same empty info entry ({level: info, parts: [['']]}) a game with no list writes, so entry count and positions are unchanged"
  - "The game page's 'Anticheat removed' wording is not adopted in the log: the log reports only what the data names"
metrics:
  duration: ~25m
  completed: 2026-12-03
actuals:
  tokens: 4800
  tasks: 2
  commits: 2
plan_head_before: ec3e8dca9baa28ee0d8b8a82a6eb2a146809e61c
plan_head_after: c6f888923f508bfd4c1d574b465eb811a4dbceb2
---

# Quick 261203-nwz Plan 01: Empty anti-cheat list writes no Anticheats line Summary

`prepare_launch` now writes the `Anticheats:` log text only when the list's JavaScript `String()` text is non-empty, so a game listed with a status and `anticheats: []` gets the same empty entry as a game with no list; the golden records this as the documented delta `anticheat-empty-list-no-line`, pinned to exactly the 68 empty-list recordings.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (tracer, tdd) | Empty list writes no Anticheats text, end to end with the documented delta | b3dbf8fb2 | launch.rs, golden_launch.rs, prepare_launch/deltas.json |
| 2 | Move the todo to completed with a Resolution | c6f888923 | the todo (pending -> completed) |

## What changed

- `launch.rs` `prepare_launch`: `anticheat.get("anticheats").filter(js_truthy).map(js_to_string).filter(non-empty)`, then
  `Anticheats: {text}\n\n` or `String::new()` in the unchanged `info(vec![json!([...])])` shape. Comment cites quick
  261203-nwz and the delta id. The `js_to_string` test's "recorded quirk" comment now explains the rule.
- `launch.rs` tests: `prepare_on` now delegates to a new `prepare_with(platform, settings, anticheat)`; new
  `last_two_entries` helper; new `an_empty_anticheat_list_writes_the_same_empty_entry_as_no_list` (`[]`, `[""]`,
  `[null]`, no info; status entry asserted for the three lists) and `a_named_anticheat_list_still_writes_its_line`.
- `golden_launch.rs`: consts `EMPTY_ANTICHEAT_DELTA`, `RECORDED_EMPTY_ANTICHEATS`, `EMPTY_ANTICHEAT_CASES = 68`;
  `swap_empty_anticheat_entries`; `replay_case` swaps `want_log` and marks the delta used; `DELTAS` is `[&str; 6]`;
  module docs list the new delta; new cross-platform test
  `the_prepare_launch_deltas_file_records_the_empty_anticheat_list` with a recursive `holds_empty_anticheats_text`.
- `deltas.json`: new key `anticheat-empty-list-no-line` before `discord-rpc-dropped`, reason opening `quick 261203-nwz:`.
  No `expected/` file was edited.

## Evidence

- Baseline before editing (Windows): `cargo test -p gamelib-launch -p gamelib-launch-cli --no-fail-fast` 424 passed,
  0 failed. No pre-existing failures.
- RED at HEAD: `prepare::launch::tests` 8 passed, 1 failed; the empty-list test failed with the last entry
  `{"level":"info","parts":[["Anticheats: \n\n"]]}` for `[]`.
- GREEN: `prepare::launch::tests` 9 passed. `golden_launch` 5 passed (the new recordings test passes; both unix replays
  print their skip). Full run 427 passed, 0 failed (+2 lib, +1 golden_launch vs baseline).
- 68 re-measured from the recordings before pinning (anti-cheat info over 582 inputs: null 372, status-only 73,
  `[]` 68, named list 69; 68 recorded `[["Anticheats: \n\n"]]` info entries). Matches the plan.
- `cargo fmt -p gamelib-launch -- --check` clean; `cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings`
  clean; the plan's node check of `deltas.json` keys passed; `pnpm planning-gates` 12/12 passed.
- `graphify update .` ran (graphify-out is gitignored).

## Owed to CI

- **Unix-only golden replay:** `every_golden_prepare_launch_case_replays` is `#[cfg(unix)]` and is skipped on this
  Windows machine. The 582-case replay with the new delta (and the `DELTAS` used-assertion) runs only on CI's
  `rust-test` ubuntu-latest and macos-latest legs. Local proof it will pass: the unit test shows Rust writes
  `{"level":"info","parts":[[""]]}` for `[]`, and the recordings test shows the swap turns exactly the 68 recorded
  entries into that same value.

## Deviations from Plan

None - plan executed exactly as written.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/prepare/launch.rs, tests/golden_launch.rs, prepare_launch/deltas.json
- FOUND: .planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md (pending copy absent)
- FOUND: commits b3dbf8fb2, c6f888923
