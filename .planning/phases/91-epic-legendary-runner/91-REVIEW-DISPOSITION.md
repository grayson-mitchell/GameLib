---
phase: 91
review: 91-REVIEW.md
titles: json
findings:
  - id: IN-01
    severity: info
    disposition: fixed
    title: "The two new todo references are worded differently, and one uses a `Todo:` marker token"
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "`join_path(true, ..)` lets `..` pop a drive root and answers a path on the current drive"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "The derived Windows move progress figures follow one file, not the tree"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "The regex-shorthand guard is described as crate-wide but scans one file"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "`golden_move`'s win32 check computes its expectation with the function under test"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "`gamelib-legendary/Cargo.toml` has a displaced comment and redundant dev-dependencies"
open: 0
total: 6
---

# Phase 91: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| IN-01 | info | fixed | 91-REVIEW.md (gap-closure scope, 91-21); fixed: the `Todo:` comment is gone from the code (checked 2026-12-23) |
| WR-01 | warning | fixed | 91-REVIEW.md (round 3, 91-23/91-24 scope, 2026-12-12); todo 2026-12-12-join-path-win32-lets-dotdot-pop-a-drive-root; fixed: quick 261223-mnh |
| WR-02 | warning | fixed | 91-REVIEW.md (round 3, 91-23/91-24 scope, 2026-12-12); todo 2026-12-12-windows-move-progress-bytes-and-eta-follow-one-file; fixed: quick 261223-mnh: bytes and ETA blank, user decision 2026-12-23 |
| IN-02 | info | fixed | 91-REVIEW.md (round 3, 91-23/91-24 scope, 2026-12-12); fixed: quick 261223-mnh |
| IN-03 | info | fixed | 91-REVIEW.md (round 3, 91-23/91-24 scope, 2026-12-12); fixed: quick 261223-mnh |
| IN-04 | info | fixed | 91-REVIEW.md (round 3, 91-23/91-24 scope, 2026-12-12); fixed: quick 261223-mnh |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
