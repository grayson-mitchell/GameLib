---
phase: 94
review: 94-REVIEW.md
titles: json
findings:
  - id: CR-01
    severity: critical
    disposition: open
    title: "A redirect or session-expired result from the action webview never flips signed-in state, so sync fails silently while the probe reports healthy"
  - id: WR-01
    severity: warning
    disposition: open
    title: "A reveal that fails before the POST is treated as ambiguous and keeps the write-ahead REVEALED stamp"
  - id: WR-02
    severity: warning
    disposition: open
    title: "The health check has no epoch fence"
  - id: WR-03
    severity: warning
    disposition: open
    title: "Sign-in commit ignores a secret-store write failure"
  - id: WR-04
    severity: warning
    disposition: open
    title: "`Icon=` line injection through control characters in an icon name (Linux .desktop)"
  - id: WR-05
    severity: warning
    disposition: open
    title: "macOS `run.sh` embeds the executable path in a double-quoted shell string"
  - id: WR-06
    severity: warning
    disposition: open
    title: "Dev vault creation is a check-then-create with no symlink protection"
  - id: IN-01
    severity: info
    disposition: open
    title: "macOS bundle rewrite is clear-then-write, not atomic"
  - id: IN-02
    severity: info
    disposition: open
    title: "Icon download uses a fixed `.part` file name"
  - id: IN-03
    severity: info
    disposition: open
    title: "A dropped open leaves an orphan action window"
  - id: IN-04
    severity: info
    disposition: open
    title: "The reveal registrant comment is misleading"
  - id: IN-05
    severity: info
    disposition: open
    title: "`shortcutsResolvers.ts` casts renderer arguments without validation"
  - id: IN-06
    severity: info
    disposition: open
    title: "The settle logic relies on the post-time origin guard alone"
  - id: IN-07
    severity: info
    disposition: open
    title: "Redirect log line gives no landed host"
open: 14
total: 14
recorded: 2026-12-07T06:38:48.448Z
---

# Phase 94: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | open | - |
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| WR-06 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |
| IN-05 | info | open | - |
| IN-06 | info | open | - |
| IN-07 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
