---
phase: quick-261203-qap
plan: 01
status: complete
subsystem: steam-library
tags: [steam, uninstall, gamelib-steamlib, golden, deltas]
requires: []
provides:
  - "uninstall_absent announces a surviving copy with or without an entry, sends no toast for an entry-less full uninstall, and coerces a non-numeric survivor size to 0 B"
  - "write_sites/deltas.json with three documented differences from the recorded TypeScript"
affects:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
tech-stack:
  added: []
  patterns:
    - "golden delta derived from existing recordings, written RED before the fix, named in deltas.json (as reconcile/ and redeem/)"
key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
    - src/backend/storeManagers/steam/library/uninstallPolling.ts
    - .planning/todos/completed/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md
    - .planning/todos/completed/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
    - .planning/todos/completed/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md
decisions:
  - "An entry-less, survivor-less confirmed uninstall sends gameStatusUpdate done only; an entry-less survivor sends done and the copy-survives notice with an empty title and the with-entry labels"
  - "A non-numeric survivor SizeOnDisk re-points the entry with install_size 0 B (size_on_disk_bytes), matching the install poll's handler path"
metrics:
  duration: ~70 min
  completed: 2026-12-03
actuals:
  tokens: 11834
  tasks: 3
  commits: 6
plan_head_before: bf57279911a69d9b3a6bab07a3929221d6ad9609
plan_head_after: fc685f74fdbe7895e8ea40771d33f0ed46573936
---

# Quick 261203-qap: Steam uninstall announcements Summary

`Owner::uninstall_absent` no longer copies the three TS `pollUninstallOnce` quirks. A surviving copy gets the copy-survives notice whether or not the owner holds an entry. A confirmed uninstall of an app the library does not hold sends only `done`. A non-numeric survivor SizeOnDisk re-points the entry at `0 B` instead of doing nothing. Each change is pinned by a replay expectation derived from existing recordings and named in a new `write_sites/deltas.json`.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | `ec85bbf4d` | test(quick-261203-qap): an entry-less confirmed uninstall expects its status and no toast (RED) |
| 1 fix | `3cc01109a` | fix(quick-261203-qap): a confirmed Steam uninstall of an app with no library entry sends no toast |
| 2 RED | `a47b4f4be` | test(quick-261203-qap): a surviving copy is announced without an entry, and a non-numeric size re-points (RED) |
| 2 fix | `86a123c3c` | fix(quick-261203-qap): a Steam uninstall that leaves a copy says so with or without an entry, and reads a non-numeric size as 0 B |
| 3 docs | `d662aff28` | docs(quick-261203-qap): pollUninstallOnce says what the owner announces after an uninstall |
| 3 docs | `fc685f74f` | docs(quick-261203-qap): close the three Steam uninstall announcement todos |

## What changed

- `reconcile.rs` `uninstall_absent`:
  - The survivor arm is now `(Some(..), _)`. The not-a-number early return and its log line are gone, and so is the `js_number` import. `install_object` already coerces through `size_on_disk_bytes`.
  - A new `(None, None)` arm sends `status_effect(done)` alone through the same `edit_existing` call with `write_cleared`.
  - The `uninstall_observe_with` doc comment is rewritten.
- `golden_write_sites.rs`:
  - The `DELTAS` list.
  - The no-entry delta, which asserts that the recorded single untitled `notify.uninstalled` exists before removing it.
  - The size-not-numeric delta, derived from native-survivor plus the edge-03 `0 B`, with bytes from `library_text_after`.
  - A check that the size case holds the only recorded throw. It replaces the throw log-line assertion.
  - The derived test `a_surviving_copy_without_an_entry_sends_the_copy_survives_notice_and_writes_nothing`, which uses a test-local `Capturing` host.
  - The guard test `the_documented_deltas_are_exactly_those_this_replay_treats_differently`.
- `write_sites/deltas.json` holds three keys: `uninstall-survivor-without-an-entry`, `write_sites--poll-uninstall-native-no-entry` and `write_sites--poll-uninstall-size-not-numeric`.
- `uninstallPolling.ts` changed only in its doc comment.
- The three todos moved to `completed/`, each with a `## Resolution (2026-12-03)` section.

## Test evidence (Windows, `-j 2`)

- **Baseline (Step 0):**
  - the whole `gamelib-steamlib` crate: 156 passed, 0 failed;
  - `golden_write_sites`: 3 passed;
  - pinned clippy 1.99.1: 0 warnings in `gamelib-steamlib`.
- **Task 1 RED:**
  - the guard failed with `left: {}` against `right: {"write_sites--poll-uninstall-native-no-entry"}`;
  - the replay failed at `write_sites--poll-uninstall-native-no-entry: pushes, status and notification in order`;
  - 2 passed, 2 failed.
- **Task 1 GREEN:** `golden write_sites(uninstall): compared 11`, 4 passed, 0 failed.
- **Task 2 RED:**
  - the guard failed on the key set;
  - the derived test failed at `write_sites--poll-uninstall-bottle-survivor: status, then the copy-survives notice`, because the owner sent `notify.uninstalled`;
  - the replay failed at `write_sites--poll-uninstall-size-not-numeric: entry`, because the entry was left unchanged;
  - 2 passed, 3 failed.
- **Task 2 GREEN:**
  - `golden_write_sites`: compared 11, 5 passed, 0 failed;
  - the whole crate: 158 passed, 0 failed (Step 0 + 2);
  - clippy: 0 steamlib warnings;
  - `cargo fmt --check`: clean;
  - no `is_nan` left in code;
  - the `deltas.json` keys check passed;
  - `deltas.json` is the only path under `tests/fixtures/golden` in the plan's commits.
- **Task 3:**
  - prettier on `uninstallPolling.ts`: clean;
  - eslint: exit 0, with 2 `import-x/no-duplicates` warnings on lines 10 and 12. Those import lines are not touched by this plan;
  - `steamLibPortComplete` and `steamLibShimSchedule`: 104 passed, the same before and after;
  - the doc-only diff check passed;
  - the todo-closure check passed;
  - `pnpm planning-gates`: 12/12 passed.

## Deviations from Plan

1. **[Rule 1 - Bug] Two clippy `cmp_owned` warnings in the Task 2 RED tests.** The first clippy run after the GREEN change showed 2 warnings in `golden_write_sites.rs`. Both came from comparing to `Value::from(..)`. They now compare against `&str` directly. The fix went into fix commit `86a123c3c` together with `reconcile.rs` and `deltas.json`, so that commit touches three files, not the planned two. Clippy is back to 0.
2. **Baseline clippy re-measured.** The first clippy baseline ran while the RED edit was already in the tree, and a stray escape made it fail to compile. It was re-run with the HEAD blob restored (`git show HEAD:... >`), which gave 0 warnings, and then the edit was put back. No committed content was affected.
3. **Todo-closure commit amended once.** The first `git add` named the old `pending/` paths, which no longer existed after `git mv`. That failed, so the commit held the renames but not the Resolution text. The same commit was amended right away (`--amend --no-edit`, hooks run) to add the Resolution content. The final hash is `fc685f74f`.

## Known Stubs

None.

## Self-Check: PASSED

- `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json` exists.
- Commits `ec85bbf4d`, `3cc01109a`, `a47b4f4be`, `86a123c3c`, `d662aff28` and `fc685f74f` are all in `git log` (6 measured from the ledger).
