---
phase: 95
review: 95-REVIEW.md
titles: json
findings:
  - id: CR-01
    severity: critical
    disposition: open
    title: "A partial shim copy makes the next placement overwrite the game's `.gamelib-orig` backup with the broken shim"
  - id: CR-02
    severity: critical
    disposition: open
    title: "Symlink and containment defence is leaf-only, so a directory symlink inside the bottle redirects writes outside it"
  - id: WR-01
    severity: warning
    disposition: open
    title: "`steambridge_*` ops skip the Rust shutdown contract and write files with no Registrant"
  - id: WR-02
    severity: warning
    disposition: open
    title: "The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease"
  - id: WR-03
    severity: warning
    disposition: open
    title: "`steambridge_resolve_launch_exe` can exceed the generic 60 s rustInvoke ceiling, and the channel is documented as a file read"
  - id: WR-04
    severity: warning
    disposition: open
    title: "`find_runtime_runner_gaps` reads whole executables into memory"
  - id: WR-05
    severity: warning
    disposition: open
    title: "`withhold` restores targets one by one and can leave a mixed state on failure"
  - id: IN-01
    severity: info
    disposition: open
    title: "DRM stamp scans use the unresolved exe path although the module doc says only the contained real path is opened"
  - id: IN-02
    severity: info
    disposition: open
    title: "CLI and census edges"
  - id: IN-03
    severity: info
    disposition: open
    title: "Error text returned to TS echoes the raw exe path and bottle name"
open: 10
total: 10
recorded: 2026-12-08T08:19:24.515Z
---

# Phase 95: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | open | - |
| CR-02 | critical | open | - |
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
