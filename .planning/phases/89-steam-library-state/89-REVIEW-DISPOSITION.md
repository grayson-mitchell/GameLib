---
phase: 89
review: 89-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: open
    title: "A reconcile reply applies every changed entry at the final `rev`, so a concurrent op's frame can be dropped and leave the mirror stale"
  - id: WR-02
    severity: warning
    disposition: open
    title: "One schema-failing entry blanks the whole mirror, and the drop is silent for frames"
  - id: WR-03
    severity: warning
    disposition: open
    title: "The mirror protocol produces gapless revs for a consumer that never checks them, and the shell ignores a failed frame write"
  - id: WR-04
    severity: warning
    disposition: open
    title: "`await clearSteamResumeBreadcrumb` / `markSteamInstallIncomplete` can turn a finished depot download into a thrown error and lose the poll handoff"
  - id: WR-05
    severity: warning
    disposition: open
    title: "`MarkIncomplete`, `Clear` and the poll's `installed` apply are `Coalesced`, but the TS contract (and its own doc) says they persist immediately"
  - id: WR-06
    severity: warning
    disposition: open
    title: "Boot reconcile derives its target set and bridge-root grouping from the mirror, which the boot pull has not necessarily filled"
  - id: WR-07
    severity: warning
    disposition: open
    title: "`apply_enrichment` accepts an `app_name` that differs from the `appId` it targets"
  - id: WR-08
    severity: warning
    disposition: open
    title: "The art-URL migration runs synchronously in `run_setup` and is not bounded"
  - id: WR-09
    severity: warning
    disposition: open
    title: "The mirror writer has no panic guard, unlike the effect drain"
  - id: IN-01
    severity: info
    disposition: open
    title: "`clamp_logged` is reused as a generic \"logged once\" set, and its cap is a duplicated literal"
  - id: IN-02
    severity: info
    disposition: open
    title: "Trivial constant-equals-constant test"
  - id: IN-03
    severity: info
    disposition: open
    title: "Session registers and update cache grow without a bound"
  - id: IN-04
    severity: info
    disposition: open
    title: "A thread is spawned per notification and per `flush`"
  - id: IN-05
    severity: info
    disposition: open
    title: "`detectSteamUpdates` reports a Rust failure as a PICS failure"
open: 14
total: 14
recorded: 2026-11-29T08:52:52.347Z
---

# Phase 89: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| WR-06 | warning | open | - |
| WR-07 | warning | open | - |
| WR-08 | warning | open | - |
| WR-09 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |
| IN-05 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
