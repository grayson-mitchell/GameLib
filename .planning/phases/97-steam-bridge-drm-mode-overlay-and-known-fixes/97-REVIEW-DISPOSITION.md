---
phase: 97
review: 97-REVIEW.md
titles: json
findings:
  - id: CR-01
    severity: critical
    disposition: fixed
    title: "`within_paths` rejects the winePrefix every TypeScript-built launch carries"
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "The in-process head launch bypasses the D-11 path confinement the op enforces"
  - id: WR-02
    severity: warning
    disposition: deferred
    title: "`read_interfaces` counts down interfaces as routable, unlike the `os.networkInterfaces` it replaces"
  - id: WR-03
    severity: warning
    disposition: deferred
    title: "A fresh-offline finding permanently flips the engine's global online flag, with no re-probe"
  - id: WR-04
    severity: warning
    disposition: open
    title: "`run` clears the running flag after the in-flight slot is released, so a back-to-back Play can have its flag clobbered"
  - id: WR-05
    severity: warning
    disposition: open
    title: "`bridge_direct_launch_verdict` swallows a probe panic into a cached-looking \"applies\" answer"
  - id: IN-01
    severity: info
    disposition: open
    title: "`HeadNoticeHost` grows without bound while 15 s expiry is unowned"
  - id: IN-02
    severity: info
    disposition: open
    title: "`is_steam_app_id` is re-implemented five times"
  - id: IN-03
    severity: info
    disposition: open
    title: "`format_direct_launch_started_line` is dead and carries a path"
  - id: WR-06
    severity: warning
    disposition: open
    title: "`ProdHeadOps::launch` swallows every refusal with no log, so a refused Play is invisible"
  - id: IN-04
    severity: info
    disposition: open
    title: "The op and the head each hand-roll \"decode, then `within_paths`\", so the two confinements can drift again"
  - id: IN-05
    severity: info
    disposition: open
    title: "`ProdHeadOps` takes its confinement home and app folder from the session context with nothing checking they were filled"
open: 8
total: 12
recorded: 2026-12-13T22:00:00.000Z
---

# Phase 97: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | fixed | 97-12 (6b10cb0dc2) |
| WR-01 | warning | fixed | 97-12 (d5d5166729) |
| WR-02 | warning | deferred | carried to ROADMAP 97.3 by 97-12 |
| WR-03 | warning | deferred | carried to ROADMAP 97.3 by 97-12 |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| WR-06 | warning | open | round 2 |
| IN-04 | info | open | round 2 |
| IN-05 | info | open | round 2 |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
