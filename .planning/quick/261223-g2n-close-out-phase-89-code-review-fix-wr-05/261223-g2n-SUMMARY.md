---
phase: quick-261223-g2n
plan: 01
status: complete
subsystem: steam-library
tags: [rust, gamelib-steamlib, gamelib-steaminstall, code-review]
requires:
  - phase: 89-steam-library-state
    provides: 89-REVIEW.md and its disposition ledger
provides:
  - Resume Clear and MarkIncomplete written before the op returns
  - Enrichment cannot re-key a library entry
  - "pics=owner-failed outcome for an owner refusal in the update check"
  - Phase 89 review ledger at open 0 (3 fixed, 6 skipped, 5 deferred)
key-files:
  modified:
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/persist.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/src/refresh.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_resume.rs
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
    - src-tauri/crates/gamelib-steaminstall/src/update.rs
    - src-tauri/crates/gamelib-steaminstall/tests/merged_quick_ports.rs
    - .planning/phases/89-steam-library-state/89-REVIEW-DISPOSITION.md
key-decisions:
  - "The persist class belongs to the resume op, so the poll's InstallIncomplete and the boot reconcile's Clear are Immediate too"
  - "IDENTITY_KEYS stay in OWNER_META_KEYS; only the enrichment merge skips them"
requirements-completed: [89-REVIEW-WR-05, 89-REVIEW-WR-07, 89-REVIEW-IN-05]
actuals:
  tokens: 9171
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 40a8878440dcddb0fd81165bf899142e64b6ef06
plan_head_after: 2db9bcbf7d9a3581a14c394cc51af85338d4106e
duration: 17min
completed: 2026-12-23
---

# Quick 261223-g2n: Close out the Phase 89 code review Summary

**Fixed the three Phase 89 review findings that still apply to the Rust code (WR-05, WR-07, IN-05), each with a test, and recorded a disposition for all 14.**

## Commits

| Finding | Commit | What changed |
|---------|--------|--------------|
| WR-05 | `1d796e0f90` | `ResumeOp::Clear` and `MarkIncomplete` are `PersistClass::Immediate`; golden replay covers all three immediate ops; two kill tests and one control test |
| WR-07 | `04906c59b1` | `steamlib_apply_enrichment` answers `bad-args` on a mismatched `app_name`; `Owner::apply_enrichment` skips `IDENTITY_KEYS` |
| IN-05 | `f7dbf441e1` | Both owner-refusal exits of `run_pass` log a warning and answer `owner-failed`; three tests |
| ledger | `2db9bcbf7d` | `89-REVIEW-DISPOSITION.md`: 3 fixed, 6 skipped, 5 deferred, 0 open |

## Test results

- Each new test was run before its fix and failed for the stated reason. The control tests (`surface_and_clear_pending_still_join_the_coalescing_window`, `a_failed_pics_read_is_still_reported_as_failed`) passed before and after, as intended.
- `gamelib-steamlib` and `gamelib-steaminstall`: 404 passed, 0 failed.
- clippy `--all-targets --no-deps -D warnings` and `cargo fmt --check`: clean for both crates.
- Also run, beyond the plan: `gamelib-steambridge`, `gamelib-steamlaunch`, `gamelib-steamsvc`: 2232 passed, 1 ignored. The `gamelib-steamlaunch` doctest stage (0 tests) failed once with `E0463 can't find crate` and passed on rerun after a recompile. The likely cause is another build writing to the shared target.
- The shell crate (`src-tauri` root package) also depends on `gamelib-steamlib` and was not built or tested.
- No golden fixture changed; `sink.rs` and `reconcile.rs` are untouched.
- Ledger check: failed on the old file, prints `ledger ok` now.

## Deviations from Plan

- `graphify update .` was not run. The worktree has no `graphify-out/`, so it would have built a graph that is discarded with the worktree. Run it in the main checkout after the merge.
- `git diff --stat f509746d2e -- src-tauri` lists 12 files, not 10. The extra two (`cancel_delete.rs`, `single_flight.rs`) come from earlier Phase 82 commits (`f03b536307`, `a412b20a80`). Against the worktree base `40a8878440` it lists exactly the ten.
- The pre-commit hook skipped its prettier check (no `node_modules` in the worktree). No committed file is one prettier would check.

## Known Stubs

None.

## Self-Check: PASSED

The four commits are ancestors of HEAD, no commit deletes a file, and the ledger check passes.
