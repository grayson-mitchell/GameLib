---
phase: quick-261129-cn2
plan: 01
subsystem: gamelib-knownfix
tags: [known-fixes, fetcher, containment, golden]
status: complete
commits: 2
plan_head_before: 034cd2f27e5e9bad8466f037ed01f8ef911783da
plan_head_after: 53c04001a2067342d1ab830e7753b4a2a18bcbf7
key-files:
  modified:
    - src-tauri/crates/gamelib-knownfix/src/remote.rs
    - src-tauri/crates/gamelib-knownfix/tests/golden_fetcher.rs
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher/cases.json
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher/MANIFEST.json
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher/deltas.json
  created:
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/fetcher/expected/rule-app-name-starting-with-two-dots-is-allowed/
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/recorded/fetcher/rule-app-name-starting-with-two-dots-is-allowed/
    - .planning/todos/pending/2026-11-29-known-fix-readers-refuse-a-file-name-that-merely-starts-with-two-dots.md
completed: 2026-11-29
---

# Quick 261129-cn2: known-fixes fetch compares path segments

`contained_dest` in `remote.rs` now accepts exactly one `Component::Normal` entry inside the fixes folder, so an app
name that merely begins with two dots (`..dots`, `..`) is fetched and written as `<name>-gog.json`. Traversal,
absolute, empty, `.` and separator-holding destinations are still refused.

## Commits

- `3ce3d0776` fix(quick-261129-cn2): the segment check, the moved golden steps, the authored case, the guard.
- `53c04001a` docs(todo): the todo moved to `completed/` with a Resolution, and the reader/launch follow-up filed.

## Baselines (re-measured on HEAD 034cd2f27, before editing)

`cargo test -p gamelib-knownfix -p gamelib-knownfix-cli`: 12 `test result: ok`, 0 failed. Lib 58, `remote::` 3,
`golden_fetcher` 4 (Windows).

## RED

Edited unit test `the_destination_must_be_one_plain_entry_inside_the_folder` at the old code:
`test result: FAILED. 2 passed; 1 failed`, `assertion left == right failed: ..dots-gog.json  left: None
right: Some("/data/fixes/..dots-gog.json")`. After the fix: `ok. 3 passed`.

## Guard mutation

Deleting the last entry of the new case's `tree.json` made `every_fetcher_golden_agrees_with_its_own_files` fail:
`rule-app-name-starting-with-two-dots-is-allowed: tree differs from the last step's treeAfter` (`4 passed; 1 failed`).
Restored from a scratchpad copy; back to `5 passed`. The guard also passed over the 38 HEAD cases before the golden
was edited (the only failure then was the floor of 39).

## Verify results

- `remote::` 3 passed; `golden_fetcher` 5 passed and the skip line reads `(39 cases)` (count 1).
- Whole knownfix + knownfix-cli: 0 FAILED/error, 12 ok lines.
- `cargo fmt -p gamelib-knownfix -- --check`: 0. `cargo +1.99.1 clippy -p gamelib-knownfix --all-targets`: 0 warnings.
- `starts_with("..")` in remote.rs: 0; `Component::Normal`: 2.
- Fixture JSON round-trip: 237 files, 0 off the `JSON.stringify(v, null, 2) + "\n"` form.
- Body files `cmp` identical to the dots-inside case; 39 case ids; `"..dots"` appears once in cases.json (moved).
- `pnpm -s planning-gates`: 12/12. Follow-up todo triage keys in order: `severity: minor`, `platform: any`, `ready: code`.

## Owed to CI

The 39-case unix replay `every_fetcher_golden_replays` (tree modes, sha256, events, Replay request matching) does not
run on this Windows host. It runs on the macos-latest and ubuntu-latest legs of `.github/workflows/rust-test.yml` and
was not observed here. The new guard covers the hand-built case's internal consistency on every leg, not the replay.

## Deviations from Plan

- The commit trailer is `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`, the attribution given in this
  run's instructions, not the `Claude Opus 5.5` named in the plan.
- `graphify update .` was run (it took over 3 minutes and went to the background); its output is gitignored.

Otherwise the plan was executed as written.

## Known Stubs

None.
