---
quick_id: 261223-mnh
status: complete
date: 2026-12-23
commits: [5b5e5d016e, ed25939efd, f877669898]
---

# Quick 261223-mnh: Phase 91 review findings

- **WR-01:** `join_path` keeps a leading `X:` as a root. The literal tests failed first and match Node's `path.win32.join`.
- **WR-02:** the Windows move sends blank bytes and ETA (user decision, reverses D-48 D). The derivation, the `tree_size`
  seam and the golden delta are deleted. The percent is still robocopy's, per file.
- **IN-01:** already gone from the code.
- **IN-02:** the shorthand scan covers the five files with patterns and `\b`, `\B`.
- **IN-03:** `golden_move` writes its win32 paths from the text and no longer calls `join_path`.
- **IN-04:** manifest comment order fixed, two redundant dev-dependencies removed.

The flaky progress-test todo (2026-12-17) closed with WR-02: the assertion it named is gone.

**Checks (macOS):** full `gamelib-launch` and `gamelib-legendary` suites, `gamelib-gog --test golden_install`, clippy on
both crates, `cargo check --tests` on the shell, `cargo fmt --check`, the todo gate. No live Windows move was run.

**Ledger:** six rows `fixed`, `open: 0`, `total: 6`. The missing counts were why the GSD phase status extension would have
stayed yellow even with every row settled.

**Deviation:** planned and executed inline, without the planner and executor subagents.
