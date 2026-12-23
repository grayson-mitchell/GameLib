---
phase: 96
review: 96-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "A rejected or unreadable helper ensure poisons the bridge session and offers the bottled-Steam fallback"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "The readiness budgets use the wall clock, so a clock step can stretch \"bounded\" waits without limit or cut them short"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "An ensure that is already running is not cancelled by `on_sidecar_eof_stop_helpers` or a per-app stop, and keeps spawning full-AppID helpers"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "The per-spawn secret is placed in `ProcSpec.env`, and `ProcSpec` derives `Debug`"
  - id: IN-01
    severity: info
    disposition: skipped
    title: "Already-defended-elsewhere: `ensure_op` re-checks the shutdown token that `ops::dispatch` checked just before"
  - id: IN-02
    severity: info
    disposition: skipped
    title: "Two copies of `is_app_id_arg`, and a production `play_here` path that `play_here_op` does not use"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "The pinned dylib path is logged, contrary to the spawn module's stated delta, and a shutdown is logged as a timeout"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "`other_session_op` and `stop_op` accept a non-numeric appId, which then appears in log lines"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "`ShellNoticeSeq::next` holds its mutex across the `steampoll_next_notice_seq` dispatch"
  - id: IN-06
    severity: info
    disposition: fixed
    title: "`LineRelay` carries an unterminated line without bound"
  - id: IN-07
    severity: info
    disposition: fixed
    title: "A shutdown during the pin wait can make an ensure answer `unreachable` with a setup frame, instead of `shutting-down`"
  - id: IN-08
    severity: info
    disposition: fixed
    title: "A missing helper binary surfaces as `unreachable`, not `helper:helper-missing`"
open: 0
total: 12
recorded: 2026-12-10T07:05:17.627Z
---

# Phase 96: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | 96-REVIEW-FIX.md |
| WR-02 | warning | fixed | 96-REVIEW-FIX.md |
| WR-03 | warning | fixed | 96-REVIEW-FIX.md |
| WR-04 | warning | fixed | 96-REVIEW-FIX.md |
| IN-01 | info | skipped | accepted: redundant shutdown check, harmless second layer |
| IN-02 | info | skipped | accepted: duplicate validator and test-only entry points, no behaviour impact |
| IN-03 | info | fixed | quick 261223-ib9 (`4ad440476e`) |
| IN-04 | info | fixed | quick 261223-ib9 (`4849658def`) |
| IN-05 | info | fixed | quick 261223-ib9 (`4ad440476e`) |
| IN-06 | info | fixed | quick 261223-ib9 (`4849658def`) |
| IN-07 | info | fixed | quick 261223-ib9 (`4849658def`) |
| IN-08 | info | fixed | quick 261223-ib9 (`4849658def`) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
