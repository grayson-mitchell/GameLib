---
phase: quick-261128-dt8
plan: 01
status: complete
commits: 2
---

# Quick 261128-dt8 Summary

A before-launch script that cannot be started now ends the launch like a failed engine step. The engine release stays first, then `end_before_launch` (dt7's helper) releases the display-sleep blocker, sends `done` and closes the per-game log. The Play still answers the byte-identical `launch:script:before-failed`.

## Commits
- `50e14ff9e` fix: `run.rs` arm + comment + module doc; `tests/funnel.rs` replay reshape, doc bullet and new test `a_rejected_before_script_ends_like_a_failed_engine_step`; `golden/funnel/deltas.json` gains `before-script-failure-ends-the-launch`.
- `da1fdffa5` docs: todo moved pending to completed (`git mv`) with `## Resolution (quick 261128-dt8, 2026-11-28)`.

## Tests
- PRE: `--test funnel` 8, `--lib funnel::` 22, `--test single_flight` 13.
- RED (tests, reshape and delta added, `run.rs` untouched): the new test and `golden_funnel_compared_at_its_floor` failed; the other 7 passed.
- GREEN: `--test funnel` 9 passed, `--lib funnel::` 22, `single_flight` 13. clippy (`+1.99.1`, `-D warnings`) clean, `cargo fmt --check` clean.
- No recorded fixture edited: only `deltas.json` changed under `tests/fixtures`.

## Deviations
- `deltas.json` now has 9 keys, not the plan's 8, because dt7's delta (which the plan did not anticipate) sits alongside it. The replay's applied-equals-documented check passes with both.
- The reshape does not rename the tail's game: both goldens are `alpha`, so it is noted in a comment instead of copying dt7's substitution loop.

## Pre-existing / notes
- No prettier check written: `.rs` has no parser and `deltas.json` and `.planning/` are prettier-ignored (per the plan).
