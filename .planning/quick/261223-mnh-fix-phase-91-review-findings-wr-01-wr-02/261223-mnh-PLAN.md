---
quick_id: 261223-mnh
description: Fix the Phase 91 review findings (WR-01, WR-02, IN-02, IN-03, IN-04) and settle the ledger
date: 2026-12-23
---

# Quick 261223-mnh: Phase 91 review findings

**Decision (user, 2026-12-23):** WR-02 is fixed by leaving robocopy's bytes and ETA blank. This reverses the D-48 D
choice to derive them. The percent stays as robocopy prints it, per file.

## Task 1: WR-01, `join_path` keeps a drive root

- files: `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs`
- action: treat a leading `X:` as a root that `..` never pops, as `path.win32.join` does, drive-relative input
  included. Literal unit tests first, seen failing.
- verify: `cargo test -p gamelib-launch --lib join_path`

## Task 2: WR-02 and IN-03, blank bytes and ETA, literal win32 expectations

- files: `gamelib-launch/src/move_install.rs`, `gamelib-launch/tests/move_install_real.rs`,
  `gamelib-legendary/tests/golden_move.rs`, `gamelib-legendary/tests/fixtures/golden/move/deltas.json`
- action: delete `robocopy_bytes_and_eta`, the `tree_size` seam and the delta (Rust matches the recording again). Keep
  `walk_size`, which the shell uses. `golden_move` derives its win32 form from the text, never from `join_path`.
- verify: `cargo test -p gamelib-launch`, `cargo test -p gamelib-legendary --test golden_move`

## Task 3: IN-02 and IN-04, then the records

- files: `gamelib-legendary/src/parse/progress.rs`, both `Cargo.toml` files, the todos, `91-REVIEW-DISPOSITION.md`
- action: scan every pattern-bearing file and add `b` and `B`; tidy the manifest; close the WR-01, WR-02 and flaky
  progress-test todos; settle the six ledger rows with `open: 0` and `total: 6`.
- verify: `cargo test -p gamelib-legendary`, `cargo fmt --check`, `cargo clippy` on both crates,
  `python3 .planning/todos/todo-frontmatter-gate.py`. `.planning` and Rust paths: check `npx prettier --file-info`
  first, `--check` only what is not ignored.
