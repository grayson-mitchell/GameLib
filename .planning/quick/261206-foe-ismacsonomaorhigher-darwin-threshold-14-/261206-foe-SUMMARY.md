---
phase: quick-261206-foe
plan: 01
subsystem: wine / launch (Rust)
tags: [macos, sonoma, game-porting-toolkit, golden, darwin]
requires: []
provides:
  - "is_mac_sonoma_or_higher compares the Darwin major to 23 (Sonoma)"
affects: [gamelib-wine, gamelib-launch]
key-files:
  modified:
    - src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs
    - src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json
    - src-tauri/crates/gamelib-wine/tests/golden_wine_core.rs
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
    - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
    - src-tauri/crates/gamelib-launch/src/builders/env.rs
    - src-tauri/src/wine_dispatch.rs
    - src/backend/process/README.md
  renamed:
    - "check_wine/expected/download-mac-darwin-14-toolkit -> download-mac-darwin-14-crossover"
    - "check_wine/expected/download-mac-darwin-22-toolkit -> download-mac-darwin-22-crossover"
decisions:
  - "D-01: Sonoma is Darwin 23; the Game Porting Toolkit requires Sonoma, so the threshold is 23"
metrics:
  tasks: 3
status: complete
actuals:
  tasks: 3
  commits: 4
plan_head_before: 0405ed07170e8a56c2950a28ed4123212f3c0a6d
plan_head_after: 43752d521853b6a18d468c661fa8d1dcb3888bb3
completed: 2026-12-06
---

# Quick 261206-foe: isMacSonomaOrHigher Darwin threshold 14 -> 23 Summary

On macOS `is_mac_sonoma_or_higher` is now true only for Darwin major 23 or more, so Ventura (Darwin 22) and older Macs get Wine-Crossover as the default wine and a present Game Porting Toolkit is reported invalid there.

## What changed

- **Task 1** (`16d0d995b`): constant 14 -> 23 in `gamelib-wine` `valid.rs`, with rewritten docs, a renamed toolkit test and a new direct boundary test `sonoma_is_darwin_23`. `valid_wine.json` gains `toolkit-present-darwin-22` (false) and `-23` (true) and flips `-14` to false (21 vectors). The check_wine cases `download-mac-darwin-14-toolkit` and `-22-toolkit` are renamed `-crossover`; their `requests.json` and `events.json` are byte copies of `download-mac-darwin-13-crossover`, the other five files unchanged. New check_wine delta `sonoma-is-darwin-23`, and four builders `replace` deltas. `utils_pieces.rs` replays the new delta and asserts it names exactly the two cases it changes.
- **Task 2** (`26fa37198`): docs in `check_wine.rs`, `env.rs`, `wine_dispatch.rs` and `src/backend/process/README.md` now say 23 (Sonoma).
- **Task 3** (`43752d521`): the pending todo is moved to `completed/` with `resolved: 2026-12-06` and a Resolution section.

No TypeScript code changed: the TS `isMacSonomaOrHigher`, `downloadDefaultWine` and `validWine` were already deleted by the ports.

## Verification

`gamelib-wine` lib `wine_cmd::valid` 4 passed; `golden_wine_core` 18 passed; `gamelib-launch` `utils_pieces check_wine` 3 passed; `golden_builders` 5 passed; rustfmt clean on both crates and `wine_dispatch.rs`; `cargo check -p gamelib-launch` clean; prettier clean on the README; `pnpm planning-gates` 12/12. Byte-identity gates (renamed-case files, builders recordings, both MANIFESTs) hold.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The plan's guard assertion could not hold**
- **Found during:** Task 1, first run of `the_check_wine_sonoma_delta_names_exactly_the_cases_it_changes`
- **Issue:** the plan asked the test to assert `requests.json` does not contain `Game-Porting-Toolkit/2.0.tar.xz`, but the recorded release list in `requests.json` (seq 1 reply) holds both release types, so the string is always present.
- **Fix:** the test now parses `requests.json`, requires exactly one `wine_manager_install` request, and asserts its argument's `type` is `Wine-Crossover`. This is stricter than the plan's check on the same question.
- **Files modified:** `src-tauri/crates/gamelib-launch/tests/utils_pieces.rs`
- **Commit:** `16d0d995b`

### Process notes

- The first Task 1 commit (`5efc262f4`) went through with only the staged renames, because my `git add` failed on the already-renamed old directory path. I amended it before anything else landed (amended hash `16d0d995b`); no other commit was affected.
- `commits: 4` is the measured `plan_head_before..HEAD` count. One of the four, `161612abc` (`feat(90.2-32)`), is another agent's commit made concurrently on the same branch; this plan made three commits.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

All three task commits (`16d0d995b`, `26fa37198`, `43752d521`) are ancestors of HEAD; the renamed `-crossover` case directories exist and the `-toolkit` ones do not; the todo is in `completed/` and absent from `pending/`.
