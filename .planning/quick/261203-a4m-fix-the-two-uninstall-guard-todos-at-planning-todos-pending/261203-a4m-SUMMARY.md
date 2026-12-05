---
phase: quick-261203-a4m
plan: 01
subsystem: steam
tags: [rust, steampoll, uninstall, path-guard]
requires: []
provides:
  - "find_other_manifests_with_installdir counts two spellings of one folder (name rule + disk rule) and an unlookable sibling folder"
  - "guard_install_root refuses steamapps/common itself"
affects: [steam uninstall, cancelDelete.ts, uninstallBottleGameDirectly]
key-files:
  modified:
    - src-tauri/crates/gamelib-steampoll/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
    - src-tauri/crates/gamelib-steampoll/tests/acf_copies_security.rs
    - src/backend/storeManagers/steam/library/acfState.ts
decisions:
  - "Both rules (NFC+case name rule via gamelib-safety fold_key, and on-disk folder identity); either is a conflict"
  - "NotFound is no conflict, any other lookup failure is"
  - "Guard accepts only strictly inside common, not equal to it"
status: complete
commits: 3
plan_head_before: 4898de8068dd79d1b7eff7e2d1486036039dc1e4
plan_head_after: 47123f79e9926d393df61fc7bfc7249a302096d5
actuals:
  tokens: 14000
  tasks: 3
  commits: 3
completed: 2026-12-03
---

# Phase quick-261203-a4m Plan 01: Uninstall guard todos Summary

An uninstall now keeps a game folder that another manifest names under a different spelling (Unicode form and case by
name, anything else by on-disk identity), treats a folder it cannot look up as shared, and `guard_install_root` refuses
`steamapps/common` itself.

## Commits

| Task | Commit | What |
|---|---|---|
| 1 | 7745d87f4 | `fix`: name rule (`fold_key`) and disk rule (`folder_id`, `may_be_one_folder`), 2 lock lines, 5 tests, `acfState.ts` doc corrected |
| 2 | 380d21cab | `fix`: `guard_install_root` requires the canonical root strictly inside `common`, 2 tests |
| 3 | 47123f79e | `docs`: both todos moved to `completed/` with a Resolution, two findings filed |

## Test results (Windows host, `cargo test --locked -j 2`)

- Baseline at 4898de806: `-p gamelib-steampoll -p gamelib-steampoll-cli` gave 24 `test result: ok` lines and 7 failures
  (`on_windows_a_changed_steam_pid_is_never_adopted`, `uninstall_and_running_ops`, `every_shipped_timeline_replays`,
  `replay_of_grace_expiry_is_non_empty_and_deterministic`, `replay_renders_notifications_through_the_catalog`,
  `replay_strips_temp_paths_and_seq`, `rust_replay_equals_frozen_ts_streams_except_ledgered_records`), identical to the plan.
- Task 1 RED: `acf_copies_security` 22 passed, 4 failed (Unicode, Greek disk pair, linked junction, 300-char sibling).
  GREEN: 26 passed, `acf_copies` 26 passed.
- Mutation 1 (`may_be_one_folder` always false): 3 failed (disk, linked, lookup), the Unicode test stays green (23 passed).
  Mutation 2 (`same_installdir` back on `to_lowercase`): only the Unicode test fails (25 passed). Both reverted.
- Task 2 RED: 26 passed, 2 failed. GREEN: `acf_copies_security` 28 passed, `acf_copies` 26.
- Whole crate and CLI after: the same 7 failures and 24 ok lines as the baseline.
- `cargo +1.99.1 clippy --locked -p gamelib-steampoll --all-targets -- -D warnings` and `cargo fmt -p gamelib-steampoll
  -- --check` clean. `cargoFeatures` and `steamPollsPortComplete` jest: 2 suites, 44 passed. Scoped prettier on
  `acfState.ts` passes and only comment lines changed. `Cargo.lock` gained exactly `gamelib-safety` and `gamelib-testutil`
  in the `gamelib-steampoll` block. `pnpm planning-gates` 12/12. `graphify update .` run (graphify-out is gitignored).
- Every test deletes only inside its own `TempDir`.

## Deviations from Plan

None - plan executed as written. `cargo fmt` rewrapped one tuple in the new Greek-pair test, so the test file differs
cosmetically from the plan's sketch.

## Owed (could not run on this host)

The only installed target is `x86_64-pc-windows-msvc`; there is no WSL. Owed to the macos-latest and ubuntu-latest legs
of `.github/workflows/rust-test.yml`:

- the `cfg(unix)` `folder_id` arm (`(dev, ino)` through `MetadataExt`) was neither compiled nor run; read twice by eye for
  imports (`MetadataExt` is imported inside the function, `Path`/`PathBuf` are used on both arms), cfg gates and unused
  warnings;
- macOS `keeps_shared_dir_when_names_differ_only_in_unicode_form` (the todo's test), Linux `unicode_form_is_distinct_on_linux`,
  and the every-OS tests (`two_names_are_one_folder_when_the_disk_says_so`, `linked_sibling_folder_is_a_conflict` with a
  symlink, `sibling_folder_that_cannot_be_looked_up_is_a_conflict`, `guard_refuses_the_common_folder_itself`) over the unix arm.

## Follow-up todos filed

- `.planning/todos/pending/2026-12-03-steam-running-scan-installdir-compare-misses-non-ascii-spellings.md`
- `.planning/todos/pending/2026-12-03-steam-conflict-scan-skips-a-sibling-manifest-with-no-appid.md`

## Known Stubs

None.

## Threat Flags

None. The new lookup reads metadata only, under `common/<top_level_segment>`.

## Self-Check: PASSED

Commits 7745d87f4, 380d21cab and 47123f79e exist; `.planning/STATE.md` left unstaged; both closed todos are in
`completed/` and absent from `pending/`.
