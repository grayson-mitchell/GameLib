---
phase: quick-261203-ci0
plan: 01
subsystem: steam
tags: [rust, gamelib-steampoll, uninstall, running-scan, unicode]
key-files:
  modified:
    - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
    - src-tauri/crates/gamelib-steampoll/src/running_scan.rs
    - src-tauri/crates/gamelib-steampoll/tests/acf_copies.rs
    - src-tauri/crates/gamelib-steampoll/tests/running_scan.rs
  moved:
    - .planning/todos/pending/ to .planning/todos/completed/ (2 todos)
decisions:
  - A sibling manifest without an appid is the unknown conflict, listed once
  - A second file with the app's own id, and a manifest with no installdir key, stay skipped on purpose
  - same_installdir takes the platform rule as an argument; the running scan always passes the folding rule
metrics:
  tasks: 3
  commits: 3
  files: 6
actuals:
  tasks: 3
  commits: 3
plan_head_before: 63b19f40e
plan_head_after: f25cdf9e68271a2f2f62f95ea7fc88eeeea1db75
status: complete
completed: 2026-12-03
---

# Quick 261203-ci0: the two installdir compare todos

A manifest with no appid that names the folder being uninstalled now keeps the folder, and the macOS running scan matches a
game folder and manifest `installdir` that are one name in two Unicode forms or another non-ASCII case.

## Commits

| Task | Commit | Message |
|---|---|---|
| 1 | 6e12c16f9 | fix: a Steam uninstall keeps a folder that a manifest with no appid names |
| 2 | 8da9b2aa6 | fix: the macOS running scan matches a folder name in another Unicode form or case |
| 3 | f25cdf9e6 | docs: close the two installdir compare todos |

## What changed

- `find_other_manifests_with_installdir`: a sibling whose `appid` is missing or empty is reported as `<unknown>`, once. The
  own-id test still skips a second file carrying the app's own id. Doc comment and the module "Known deltas from the TS" say so.
- `same_installdir(a, b, insensitive)` is `pub(crate)`; the conflict scan computes the host rule once and passes it; the
  running scan passes `true` with a comment saying why.
- Four new tests (three in `acf_copies.rs`, one looped test in `running_scan.rs`).

## RED output, quoted

Task 1, at HEAD (`acf_copies` 28 passed, 1 failed):

```
thread 'sibling_without_an_appid_in_the_same_folder_is_an_unknown_conflict' panicked at crates\gamelib-steampoll\tests\acf_copies.rs:237:9:
assertion `left == right` failed: appid line ""
  left: []
 right: ["<unknown>"]
test result: FAILED. 28 passed; 1 failed
```

Task 2, at HEAD (`running_scan` 13 passed, 1 failed):

```
thread 'installdir_matches_in_another_unicode_form_or_case' panicked at crates\gamelib-steampoll\tests\running_scan.rs:159:9:
assertion `left == right` failed: installdir "Café", folder "Cafe\u{301}"
  left: 0
 right: 107100
test result: FAILED. 13 passed; 1 failed
```

## Mutation checks (each reverted)

- Dropping the `appid != self_app_id` test: only `second_manifest_with_the_apps_own_id_is_not_a_conflict` failed (28 passed, 1 failed).
- Passing `false` (the Linux rule) in the running scan: `installdir_matches_in_another_unicode_form_or_case` and
  `installdir_matches_case_insensitively` both failed (12 passed, 2 failed). The literal fix in the todo would have turned the
  ubuntu leg red.

## Verification (this Windows host)

- After: `acf_copies` 29 passed, `acf_copies_security` 28, `running_scan` 14. Before: 26, 28, 13.
- Baseline taken at my own start, compared by test name: the crate plus its CLI fail the same 7 tests before and after
  (`every_shipped_timeline_replays`, `on_windows_a_changed_steam_pid_is_never_adopted`,
  `replay_of_grace_expiry_is_non_empty_and_deterministic`, `replay_renders_notifications_through_the_catalog`,
  `replay_strips_temp_paths_and_seq`, `rust_replay_equals_frozen_ts_streams_except_ledgered_records`,
  `uninstall_and_running_ops`), 24 `test result: ok` lines both times.
- `cargo +1.99.1 clippy --locked -p gamelib-steampoll --all-targets -- -D warnings` clean; `cargo fmt -p gamelib-steampoll -- --check` clean.
- `grep` count of `same_installdir(f, installdir, true)` in `running_scan.rs`, comments excluded: 1.
- `pnpm planning-gates`: 12/12. `graphify update .` run.
- No fixture, `Cargo.toml` or `Cargo.lock` touched.

## Deviations from Plan

None. One mechanical note: rustfmt joined the `folders.iter().any(...)` condition onto one line, which is the shape the plan's
grep check expects.

## Not observed

The macOS and Linux legs of `rust-test.yml` have not run this change. No real HFS+ or APFS volume was involved; the tests inject
paths. A name that only the filesystem folds (`ΟΔΟΣ` / `οδοσ`) still reads as not running, by design.

## Known Stubs

None.

## Self-Check: PASSED

Commits 6e12c16f9, 8da9b2aa6, f25cdf9e6 exist; both todos are in `completed/` with a Resolution and gone from `pending/`.
