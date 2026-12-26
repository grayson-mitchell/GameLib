---
phase: 99
review: 99-REVIEW.md
titles: json
findings:
  - id: CR-01
    severity: critical
    disposition: open
    title: "Linux updater accepts an inherited APPIMAGE and can overwrite another application"
  - id: CR-02
    severity: critical
    disposition: open
    title: "macOS start by a gamelib:// link is not detected, so the update check runs anyway"
  - id: WR-01
    severity: warning
    disposition: open
    title: "An accepted update cuts off Wine/Proton downloads and game moves without asking"
  - id: WR-02
    severity: warning
    disposition: open
    title: "The install step holds no shutdown registrant"
  - id: WR-03
    severity: warning
    disposition: open
    title: "No feedback during the download, then an unannounced restart"
  - id: WR-04
    severity: warning
    disposition: open
    title: "macOS treats a read-only app location as updatable"
  - id: WR-05
    severity: warning
    disposition: open
    title: "The first update check on Linux changes the process-wide certificate environment"
  - id: WR-06
    severity: warning
    disposition: open
    title: "Release assets are uploaded before they are inspected or verified"
  - id: IN-01
    severity: info
    disposition: open
    title: "The update outcome is never logged"
  - id: IN-02
    severity: info
    disposition: open
    title: "A failed Windows installer launch closes the app silently"
  - id: IN-03
    severity: info
    disposition: open
    title: "The update box can appear long after start"
  - id: IN-04
    severity: info
    disposition: open
    title: "The update reuses the quit wording"
  - id: IN-05
    severity: info
    disposition: open
    title: "Comments still describe a running sidecar"
open: 13
total: 13
recorded: 2026-12-26T23:30:18.881Z
---

# Phase 99: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | open | - |
| CR-02 | critical | open | - |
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

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
