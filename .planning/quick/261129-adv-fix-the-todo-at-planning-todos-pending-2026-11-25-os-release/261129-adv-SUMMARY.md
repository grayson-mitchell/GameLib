---
phase: quick-261129-adv
plan: 01
subsystem: gamelib-info
tags: [os-release, system-information, golden, deltas]
status: complete
commits: 3
plan_head_before: 16cd5902b
plan_head_after: 37d5c3ee0b656cf7dba0e50811ae047bb8ff7b76
key-files:
  modified:
    - src-tauri/crates/gamelib-info/src/sysinfo/os_info.rs
    - src-tauri/crates/gamelib-info/tests/golden_sysinfo.rs
    - src-tauri/crates/gamelib-info/tests/fixtures/golden/sysinfo/deltas.json
metrics:
  completed: 2026-11-29
actuals:
  tasks: 3
  commits: 3
---

# Phase quick-261129-adv Plan 01: os-release quoting Summary

`parse_os_release` unquotes every field it reads (double or single quotes, one matching pair), and a field that is empty after unquoting counts as absent; the two affected golden cases pass through `os-release-unquoted` deltas.

## Commits

- `80e306c5e` Task 1 (tracer): `VERSION_ID` / `VERSION_CODENAME` unquoted; `os-release-unquoted` delta kind, `Deltas::expected` arm, `Deltas::expected_os_line`, first delta entry.
- `dafb81bfe` Task 2: `strip_quotes` handles `'` as well; second delta entry; suite-wide guard in `run_case` failing any successful read whose OS name or version starts or ends with a quote.
- `37d5c3ee0` Task 3: todo moved to `completed/` with a `## Resolution`.

## Results (re-measured on HEAD after adp)

- `sysinfo::os_info`: 4 -> 7 passed (two new in Task 1; one renamed and one new in Task 2).
- `gamelib-info --lib`: 196 -> 199.
- `golden_sysinfo`: 4 tests (adp raised it from 3), 94 cases, green. `golden_sysinfo` mutation check: `strip_quotes` limited to `"` makes the single-quote case fail on `result.json`, `text.json` and both guard lines.
- Whole `cargo test -p gamelib-info`: green. `cargo test -p gamelib-launch --lib`: green. `cargo test --bin gamelib-shell info_dispatch`: 54 passed.
- `cargo fmt --check` and `cargo clippy --all-targets -D warnings` for gamelib-info: clean. `pnpm planning-gates`: 12/12.
- `expected/`, `cases.json`, `MANIFEST.json`: untouched. adp's `spawn-failure-falls-back` kind, entries and `os_info_windows` unchanged.

## Deviations from Plan

None in behaviour. The suite-wide guard sits before the text comparison and runs for every successful read, not only reads that have a `text.json` string.

## Self-Check: PASSED
