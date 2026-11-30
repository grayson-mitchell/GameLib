---
phase: quick-261129-cn3
plan: 01
subsystem: known-fix readers (Rust gamelib-knownfix, TS twin)
tags: [known-fix, sideload, golden-delta]
status: complete
commits: 3
plan_head_before: 53c04001a2067342d1ab830e7753b4a2a18bcbf7
plan_head_after: 31239c2cc
key-files:
  modified:
    - src-tauri/crates/gamelib-knownfix/src/reader.rs
    - src-tauri/crates/gamelib-knownfix/tests/golden_reader.rs
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/reader/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
    - src/backend/launchrust/knownFixTwins.ts
    - src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts
    - src/backend/__tests__/oracle/knownFixReader.cases.ts
  moved:
    - .planning/todos/pending/2026-11-25-known-fix-readers-read-undefined-store-file-for-sideload.md -> completed/
---

# Phase quick-261129-cn3 Plan 01: Known-fix readers have no fix file for sideload

For runner `sideload`, all four Rust known-fix readers and the TS twin readers now answer None/null, open nothing and log nothing. One guard sits in `read_within`, the single file opener, and the same guard sits in the twin's `readFixesFileWithin`.

## Commits

- `b1c571a28` fix(quick-261129-cn3): the known-fix readers have no fix file for a runner with no store word (Rust, both deltas)
- `67868188c` fix(quick-261129-cn3): the TS known-fix twin has no fix file for a runner with no store word
- `31239c2cc` docs(todo): close the sideload undefined-store-file known-fix todo

## What changed

- `reader.rs`: `read_within` starts with `store_suffix(runner)?` and builds the name from the bound word. `file_store_word` and the separate early return in `read_gamelib_fix_status` are removed. Module and fn docs rewritten. `store_suffix` is untouched and still public (used by `remote.rs`). The old unit test `the_sideload_runner_reads_the_undefined_store_file_as_the_ts_does` is replaced by `a_runner_with_no_store_word_has_no_fix_file_and_every_reader_answers_none` (malformed local `-undefined.json` plus valid bundled/remote/profile copies; all four readers None; traversal name None and silent; empty log; gog control read).
- Golden: delta `sideload-has-no-fix-file` in `golden/reader/deltas.json`; `golden_reader.rs` derives the want side on the test side with no production call, asserts the delta is documented, and `the_sideload_delta_changes_the_recorded_results` pins 10 sideload read steps and exactly the 9 ids as a set. No recorded golden JSON edited.
- Builders: `replace` delta for `known-fix-env-runner-sideload` answering `{}`.
- Twin: `readFixesFileWithin` guard; header D-20 sentence amended. `knownFixReader.cases.ts`: comments only. Vectors test: `sideloadHasNoFixFile` derivation applied in both `it.each` blocks and the profile self-test, plus Windows-runnable cases (delta documented, tier-1 pin 9, profile pin 4, status case unchanged, guard case in a temp tree with a never-called `logWarning` spy, gog control).
- Todo moved to `completed/` with `## Resolution (2026-11-29)`.

## RED and mutation evidence

- RED, Rust: `every_reader_golden_replays` "9 of 125 cases differ"; the new unit test failed (reader.rs:620); `every_builders_golden_replays` "1 differences over 124 cases: known-fix-env-runner-sideload: result.json". The pin test passed in RED (it reads recorded JSON only).
- RED, TS: the guard case and the control case failed (twin returned the stray `-undefined.json` fix); the count pins and delta check passed on win32.
- Guard mutation (`store_suffix(runner).unwrap_or("undefined")` in place of `?`): unit test FAILED, `golden_reader` "9 of 125 cases differ". Restored from a scratchpad copy, green again.

## Checks run here (Windows)

- `cargo test -p gamelib-knownfix`: lib 58, golden_reader 7, all targets ok (HEAD baseline lib 58, golden_reader 6).
- `cargo test -p gamelib-knownfix-cli -p gamelib-launch -p gamelib-launch-cli --no-fail-fast`: all ok; `golden_builders` 5 passed with the replace delta used.
- `cargo test --bin gamelib-shell`: 1025 passed, 0 failed, 4 ignored.
- `cargo fmt -p gamelib-knownfix -p gamelib-launch --check`: exit 0. `cargo +1.99.1 clippy -p gamelib-knownfix --all-targets`: 0 warnings.
- Greps: `unwrap_or("undefined")` (non-comment) 0; `${storeMap[runner]}` (non-comment) 0; recorded golden paths unmodified.
- jest, vectors file: 6 passed, 267 skipped (the `describeSkipOnWindows` replays), 0 failed. The count pin DID run on win32; nothing moved inside the skip block.
- jest related suites (`--findRelatedTests` on the twin and cases file), before vs after: before `Test Suites: 17 failed, 2 skipped, 85 passed, 102 of 104`, `Tests: 109 failed, 385 skipped, 2521 passed`; after `17 failed, 1 skipped, 86 passed, 103 of 104`, `Tests: 109 failed, 385 skipped, 2527 passed`. Failing-suite sets identical (17 pre-existing Windows-local reds, 0 new).
- `pnpm codecheck`, eslint (3 files), `npx prettier --check` (3 files; `--file-info` confirmed the vectors test is `ignored:false`, typescript): clean. `pnpm -s planning-gates`: 12/12.
- `graphify update .` ran (gitignored output).

## Owed to CI

- The ubuntu jest replays inside `describeSkipOnWindows` in `knownFixTwins.vectors.test.ts` (twin vs derived golden, 125 tier-1 and profile cases).
- The POSIX legs of `golden_reader` and the macOS/ubuntu legs of `rust-test.yml`.

## Deviations from Plan

None - plan executed as written. Two notes: `read_known_fixes_with_layer` was exercised in the new unit test (it shares `read_within`); the plan's "golden_reader 7" expectation held. No live-app run was made.

## Known Stubs

None.

## Self-Check: PASSED

Commits `b1c571a28`, `67868188c`, `31239c2cc` exist on main; the completed todo exists and the pending one is gone; STATE.md, ROADMAP.md, PLAN.md and this SUMMARY.md were not committed by this item.
