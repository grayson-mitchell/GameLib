---
phase: quick-261223-hy4
plan: 01
status: complete
commits: 4
plan_head_before: 6d8435404062e6b46dffd350951c651c5802bea2
plan_head_after: 1bbdb42e8cb0811984af0bd6107d648283c32abf
actuals:
  tokens: 14000
  tasks: 3
  commits: 4
---

# Quick 261223-hy4: 92.2 review leftovers (WR-32, IN-32, IN-33, IN-16) and the ledger

The real-child nile install test now fails when the sink chain loses, adds or changes a progress update, an empty sideload `app_name` is refused before the store is touched, and the 92.2 ledger reads 23 open.

## Commits

| Hash | Subject |
|------|---------|
| `315a630375` | test: compare the real child's progress updates with a replay of its own pieces (WR-32, IN-32, IN-33) |
| `ee67150843` | test: an empty app_name must be refused before anything is stored (IN-16) |
| `adf0a8b3bb` | fix: add_new_app refuses an empty app_name before the store is touched (IN-16) |
| `1bbdb42e8c` | docs: correct the 92.2 review ledger (23 open) and close the install-stub todo |

## What changed

- `install_stub.rs`: new `parsed_updates` helper (one `ProgressParser::new()`, shared by both tests). The real-child test requires `sent == parsed_updates(delivered pieces)`, with a message giving both lengths and the first differing index. Renamed to `the_real_install_transcript_reaches_the_sink_whole_and_streams_progress`; module and test docs updated. The merge test binds the whole-transcript updates and asserts `assert_ne!` that its last update differs from the recording's last; its doc names both comparisons. The IN-32 assertion held as the review claimed, so no doc cut-down was needed.
- `library.rs`: `add_new_app` returns `BAD_ARGS` first when `app_name` is empty; docs on `BAD_ARGS` and `add_new_app` updated. No fixture or `deltas.json` change.
- `golden_library.rs`: `an_empty_app_name_is_refused_before_anything_is_stored` over `add-new-app-existing--linux` (seeded, non-empty library) and `add-new-app-mac-bundle-missing--darwin` (answer is `BAD_ARGS`, not ENOENT). It failed before the fix (`left: Ok(())`, `right: Err("sideload_add_new_app:bad-args")`).
- Ledger: WR-30, WR-31, WR-32, IN-32, IN-33, IN-16 set to `fixed`; IN-09, IN-10, IN-11, IN-12, IN-13, IN-14, IN-22 set to `skipped` (their TypeScript files were deleted); `open: 36` corrected to 23. 67 rows: 23 open, 36 fixed, 8 skipped, 0 deferred; frontmatter and table agree. IN-23 left open. Todo `2026-12-20-nile-install-stub-misses-lost-progress-updates` moved to `completed/` with `git mv`.

## Mutation proof (WR-32)

Temporarily added `if update.percent > 50.0 { return; }` at the top of `ProgressSink::send`. Result: 4 passed, 1 failed, the real-child test, at the new assertion (`install_stub.rs:361`):

```
the progress updates the renderer got are not the parser's output over the delivered pieces: 81 sent, 166 expected, first difference at index 81
```

All earlier checks (drain, argv, sent == observed, `assert_cut_independent`) passed on that run. The mutation was reverted (`git checkout -- progress_sink.rs`); the `gamelib-nile/src` tree equals `bd3481c2e2`.

## Test counts

- `gamelib-nile --test install_stub`: 5 passed, 0 failed (after the mutation was undone).
- `gamelib-sideload` (all binaries): 4, 9, 19, 6, 6, 5, 12 passed, 0 failed; `golden_library` runs 6 tests (5 before).
- `rustfmt --check` clean on all three Rust files. `cargo clippy -p gamelib-nile -p gamelib-sideload --all-targets` names no line in the three files.
- Todo gate: `OK: 97 pending todo(s)` (98 before).

## Deviations from Plan

- Task 3's first commit attempt aborted on a pathspec error (I also passed the already-staged old `pending/` path to `git add`); nothing was committed, and the commit was redone with the rename already staged. No effect on history.
- The commit-message subjects for Task 3 cite `315a630375` and `adf0a8b3bb`; the ledger rows cite the same hashes.

## Could not verify

- The real-child test ran on this host (darwin) only; CI covers the other platforms.
- Clippy baseline was not measured; no hit on any line this plan wrote.
- Running `cargo test` in the fresh worktree triggered a `pnpm install` and helper-binary download through a build step; `git status` was clean afterwards.

## Self-Check: PASSED

All four commit hashes are ancestors of HEAD; the three Rust files and the ledger exist; the todo is in `completed/` and absent from `pending/`.
