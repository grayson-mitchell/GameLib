---
phase: quick-261204-5kv
plan: 01
subsystem: gamelib-knownfix (reader, launch overrides) and its TS twin
tags: [rust, knownfix, containment, golden-delta, d-20, twin]
status: complete
requires: []
provides:
  - segment containment in reader.rs `contained` and launch.rs `escapes`
  - golden delta `two-dot-name-is-inside-the-layer`, derived in golden_reader.rs and the twins' vectors test
affects:
  - src/backend/launchrust/knownFixTwins.ts
tech-stack:
  added: []
  patterns: [want-side golden derivation with an explicit host flag and a two-arm pin]
key-files:
  created:
    - .planning/todos/pending/2026-12-04-depot-engine-and-scan-containment-refuse-a-name-that-merely-starts-with-two-dots.md
  modified:
    - src-tauri/crates/gamelib-knownfix/src/reader.rs
    - src-tauri/crates/gamelib-knownfix/src/launch.rs
    - src-tauri/crates/gamelib-knownfix/tests/golden_reader.rs
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/reader/deltas.json
    - src/backend/launchrust/knownFixTwins.ts
    - src/backend/launchrust/__tests__/knownFixTwins.vectors.test.ts
    - src/backend/__tests__/oracle/knownFixReader.cases.ts
    - .planning/todos/completed/2026-11-29-known-fix-readers-refuse-a-file-name-that-merely-starts-with-two-dots.md (moved from pending/)
decisions:
  - "`contained` refuses an empty relative path or any non-Normal segment and keeps nested names (TS parity), unlike `contained_dest`'s exactly-one-segment rule"
  - "`escapes` refuses the folder, a first `/` segment exactly `..`, or an absolute path"
  - "traversal-backslash changes on POSIX legs only; recorded as delta `two-dot-name-is-inside-the-layer`, derived with a host flag, no recorded golden edited"
metrics:
  completed: 2026-12-04
actuals:
  tokens: 10900    # chars/4 over the realized diff (43701 chars)
  tasks: 3
  commits: 3
plan_head_before: 8d86ebc8c54c42131b743cefe47a0de36d0f506f
plan_head_after: 961ed66642f5f736c9fa34eeabfc273d9d43df67
---

# Quick 261204-5kv Plan 01: Known-fix readers and launch override compare path segments Summary

The known-fix reader `contained` and launch `escapes` now compare path segments, in Rust and in the TS twin, so
`..dots-gog.json` is read and an `exeOverride` of `..patched.exe` is used. The one golden effect (reader
traversal-backslash on POSIX legs) is the named, derived and pinned delta `two-dot-name-is-inside-the-layer`.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | 9ad95b821 | fix(quick-261204-5kv): the known-fix reader and the launch override compare path segments |
| 2 | c6f98a09f | fix(quick-261204-5kv): the known-fix twin compares path segments as its Rust owner does |
| 3 | 961ed6664 | docs(quick-261204-5kv): close the two-dot known-fix reader todo |

## RED evidence

Task 1, `cargo test -p gamelib-knownfix --lib` after Step 1: `test result: FAILED. 56 passed; 4 failed`.

- `reader::tests::normalize_resolves_dots_and_stays_at_the_root`: `left: None`, `right: Some("/d/..x.json")`.
- `reader::tests::a_file_name_that_merely_starts_with_two_dots_is_read_and_a_traversal_still_warns`: panicked at
  `reader.rs:614:66`, the `unwrap()` on `read_known_fixes(&ctx, "..x", Gog)` answering None.
- `launch::tests::an_override_named_with_two_leading_dots_inside_the_install_folder_is_used`: `left: None`, `right:
  Some("C:\\...\\games\\install\\..patched.exe")`.
- `launch::tests::relative_text_walks_up_and_down_like_node`: panicked at `launch.rs:364` (`!escapes("..patched.exe")`).

Task 2, vectors file against the HEAD twin: `Tests: 2 failed, 267 skipped, 10 passed, 279 total`, the failures being
`reads a file whose name only begins with two dots and warns nothing` and `uses an exeOverride named ..patched.exe
inside the install folder`.

Guard mutation (Task 1 Step 6): with `true` in place of `!cfg!(windows)` in `every_reader_golden_replays`, this
Windows host failed it with `1 of 125 cases differ:` / `traversal-backslash: events`. Restored from a scratchpad copy
and re-run green.

## Verification (this Windows host)

- `cargo test -p gamelib-knownfix`: 10 `test result: ok` lines, 0 failed (lib 60, golden_reader 8,
  golden_launch_overrides 3).
- `the_two_dot_delta_changes_traversal_backslash_on_posix_only`: `ok. 1 passed` (runs both arms).
- `cargo test -p gamelib-knownfix-cli`: 0 failed/error lines. `cargo test -p gamelib-launch --test golden_builders`:
  `ok. 5 passed`.
- `cargo fmt -p gamelib-knownfix -- --check` and `cargo +1.99.1 clippy -p gamelib-knownfix --all-targets`: CLEAN.
- Non-comment `starts_with("..")` in reader.rs / launch.rs: 0, 0. `Component::Normal` in reader.rs: 2.
- `deltas.json`: `true 4 two-dot-name-is-inside-the-layer` (byte form). No file under `golden/reader/expected`,
  `cases.json`, `MANIFEST.json` or `golden/launch_overrides/` changed.
- Vectors file: `Tests: 267 skipped, 12 passed, 279 total`. Related-suites diff: 0 new failing suites (19
  pre-existing Windows-local failures before and after, the same set).
- Non-comment `startsWith('..')` in knownFixTwins.ts: 0. `261204-5kv` in the twin: 2; the delta name in the vectors
  file: 3; `wantReader(`: 5.
- `pnpm codecheck` exit 0; eslint exit 0; `npx prettier --check` over the three TS files: all formatted.
- `pnpm -s planning-gates`: `12/12 planning gates passed.`

## Owed to CI (not observed here)

- The POSIX arm of `every_reader_golden_replays` on the macos-latest and ubuntu-latest legs of `rust-test.yml`.
- The `describeSkipOnWindows` twin replays (tier-1, profile and launch_overrides) on ubuntu jest.

## Deviations from Plan

- **Order within Task 2:** the twin edit (Step 2) was written before the new tests (Step 1). RED was still taken
  against the real HEAD twin: the HEAD `knownFixTwins.ts` was restored from `git show HEAD:...`, the vectors file
  run (2 failed, as planned), and the edited twin copied back from the scratchpad. Same evidence, different order.
- **Nesting:** the temp-tree `it`s 4-6 sit in a nested `describe('in a temp tree')` inside the new top-level
  describe, mirroring the sideload describe's shape (shared `beforeEach`/`afterEach` spy and cleanup). The six `it`s
  are those the plan names.
- **New todo wording:** the plan described the depot doc as citing T-73-14; the doc on `is_contained` names the TS
  `rel.startsWith('..')` quirk, and T-73-14 is cited by its caller (line 113). The todo says so.
- **Tooling note:** a bash heredoc in this environment dropped one level of backslashes in a Python/Node script
  (`'\\'` became `'\'`), caught at once and fixed; the deltas.json writer was run from a scratchpad script instead.

## Known Stubs

None.

## Self-Check: PASSED

All three commits (9ad95b821, c6f98a09f, 961ed6664) exist; the edited sources, the completed todo and the new pending todo exist on disk. `git rev-list --count 8d86ebc8c..HEAD` = 3. Only the pre-existing unrelated changes remain dirty.
