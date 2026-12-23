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
    disposition: fixed
    title: "`read_interfaces` counts down interfaces as routable, unlike the `os.networkInterfaces` it replaces"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "A fresh-offline finding permanently flips the engine's global online flag, with no re-probe"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "`run` clears the running flag after the in-flight slot is released, so a back-to-back Play can have its flag clobbered"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "`bridge_direct_launch_verdict` swallows a probe panic into a cached-looking \"applies\" answer"
  - id: IN-01
    severity: info
    disposition: fixed
    title: "`HeadNoticeHost` grows without bound while 15 s expiry is unowned"
  - id: IN-02
    severity: info
    disposition: fixed
    title: "`is_steam_app_id` is re-implemented five times"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "`format_direct_launch_started_line` is dead and carries a path"
  - id: WR-06
    severity: warning
    disposition: fixed
    title: "`ProdHeadOps::launch` swallows every refusal with no log, so a refused Play is invisible"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "The op and the head each hand-roll \"decode, then `within_paths`\", so the two confinements can drift again"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "`ProdHeadOps` takes its confinement home and app folder from the session context with nothing checking they were filled"
open: 0
total: 12
recorded: 2026-12-13T22:00:00.000Z
---

# Phase 97: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | fixed | 97-12 (6b10cb0dc2) |
| WR-01 | warning | fixed | 97-12 (d5d5166729) |
| WR-02 | warning | fixed | 97.3-04 |
| WR-03 | warning | fixed | 97.3-04 |
| WR-04 | warning | fixed | quick 261223-pjb |
| WR-05 | warning | fixed | quick 261223-pjb: the `unknown` answer stays; the log line now names the probe and its message |
| IN-01 | info | fixed | 97.3: `start_ack_timer` expires each tracked ack after 15 s |
| IN-02 | info | fixed | quick 261223-pjb |
| IN-03 | info | fixed | quick 261223-pjb |
| WR-06 | warning | fixed | quick 261223-pjb |
| IN-04 | info | fixed | 97.3-17 retired the launch op; `build_confined_launch_input` is the only production check |
| IN-05 | info | fixed | 97.3: the shell's `session_ctx` fills both, and a refusal is now logged (WR-06) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
