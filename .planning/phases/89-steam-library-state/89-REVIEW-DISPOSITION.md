---
phase: 89
review: 89-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: skipped
    title: "A reconcile reply applies every changed entry at the final `rev`, so a concurrent op's frame can be dropped and leave the mirror stale"
  - id: WR-02
    severity: warning
    disposition: skipped
    title: "One schema-failing entry blanks the whole mirror, and the drop is silent for frames"
  - id: WR-03
    severity: warning
    disposition: skipped
    title: "The mirror protocol produces gapless revs for a consumer that never checks them, and the shell ignores a failed frame write"
  - id: WR-04
    severity: warning
    disposition: skipped
    title: "`await clearSteamResumeBreadcrumb` / `markSteamInstallIncomplete` can turn a finished depot download into a thrown error and lose the poll handoff"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "`MarkIncomplete`, `Clear` and the poll's `installed` apply are `Coalesced`, but the TS contract (and its own doc) says they persist immediately"
  - id: WR-06
    severity: warning
    disposition: skipped
    title: "Boot reconcile derives its target set and bridge-root grouping from the mirror, which the boot pull has not necessarily filled"
  - id: WR-07
    severity: warning
    disposition: fixed
    title: "`apply_enrichment` accepts an `app_name` that differs from the `appId` it targets"
  - id: WR-08
    severity: warning
    disposition: deferred
    title: "The art-URL migration runs synchronously in `run_setup` and is not bounded"
  - id: WR-09
    severity: warning
    disposition: skipped
    title: "The mirror writer has no panic guard, unlike the effect drain"
  - id: IN-01
    severity: info
    disposition: deferred
    title: "`clamp_logged` is reused as a generic \"logged once\" set, and its cap is a duplicated literal"
  - id: IN-02
    severity: info
    disposition: deferred
    title: "Trivial constant-equals-constant test"
  - id: IN-03
    severity: info
    disposition: deferred
    title: "Session registers and update cache grow without a bound"
  - id: IN-04
    severity: info
    disposition: deferred
    title: "A thread is spawned per notification and per `flush`"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "`detectSteamUpdates` reports a Rust failure as a PICS failure"
open: 0
total: 14
recorded: 2026-12-22T22:54:02.417Z
---

# Phase 89: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | skipped | code path removed by phases 98.x (the library mirror: 98.5-08 5a89d18f11, 98.5-09 2652921142) |
| WR-02 | warning | skipped | code path removed by phases 98.x (the library mirror: 98.5-08 5a89d18f11, 98.5-09 2652921142) |
| WR-03 | warning | skipped | code path removed by phases 98.x (the mirror protocol: 98.5-08 5a89d18f11, 98.5-09 2652921142) |
| WR-04 | warning | skipped | accepted: the Rust port does this on purpose (T-90.1-42) |
| WR-05 | warning | fixed | quick 261223-g2n, 1d796e0f90: Clear and MarkIncomplete write immediately; the poll's installed apply stays coalesced |
| WR-06 | warning | skipped | code path removed by phases 98.x (the TS boot reconcile: 98.5-09 2652921142) |
| WR-07 | warning | fixed | quick 261223-g2n, 04906c59b1 |
| WR-08 | warning | deferred | one-time cost per profile, and there are no users with old profiles to migrate yet |
| WR-09 | warning | skipped | code path removed by phases 98.x (the crate's mirror writer: 98.5-08 5a89d18f11) |
| IN-01 | info | deferred | affects only which log lines are deduplicated |
| IN-02 | info | deferred | test hygiene, no behaviour behind it |
| IN-03 | info | deferred | one small register per app id seen in a session, not a realistic leak |
| IN-04 | info | deferred | low volume, one short-lived thread per notification or flush |
| IN-05 | info | fixed | quick 261223-g2n, f7dbf441e1 |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
