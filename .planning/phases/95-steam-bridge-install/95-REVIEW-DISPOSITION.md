---
phase: 95
review: 95-REVIEW.md
titles: json
findings:
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "The bridge backfill's `spawn_blocking` worker outlives the cancelled Refresh and keeps using a released lease"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "`find_runtime_runner_gaps` reads whole executables into memory"
  - id: WR-06
    severity: warning
    disposition: fixed
    title: "The backup-keep rule refuses a legitimate smaller Steam update, so the stale original becomes the restore source and the new dll is lost"
  - id: WR-07
    severity: warning
    disposition: fixed
    title: "Two TS writers into the bottle still bypass the atomic write, the real-parent check and the placement lock"
  - id: WR-08
    severity: warning
    disposition: fixed
    title: "The shared-bottle gate cannot see most Rust production code"
  - id: IN-01
    severity: info
    disposition: skipped
    title: "DRM stamp scans use the unresolved exe path although the module doc says only the contained real path is opened"
  - id: IN-02
    severity: info
    disposition: skipped
    title: "CLI and census edges"
  - id: IN-03
    severity: info
    disposition: fixed
    title: "Error text returned to TS echoes the raw exe path and bottle name"
  - id: IN-04
    severity: info
    disposition: fixed
    title: "A quit between two runtime-loaded dlls leaves the batch half placed and reports an error"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "Wording and doc comments still describe a shared bridge bottle"
  - id: IN-06
    severity: info
    disposition: skipped
    title: "`PlacementLock::acquire` waits with no timeout and does not see a quit"
  - id: IN-07
    severity: info
    disposition: skipped
    title: "Generality without instantiation, the `steamlib_bridge_uninstalled` crate op kept for a caller that does not exist"
  - id: CR-01
    severity: critical
    disposition: fixed
    title: "A partial shim copy makes the next placement overwrite the game's `.gamelib-orig` backup with the broken shim"
  - id: CR-02
    severity: critical
    disposition: fixed
    title: "Symlink and containment defence is leaf-only, so a directory symlink inside the bottle redirects writes outside it"
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "`steambridge_*` ops skip the Rust shutdown contract and write files with no Registrant"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "`steambridge_resolve_launch_exe` can exceed the generic 60 s rustInvoke ceiling, and the channel is documented as a file read"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "`withhold` restores targets one by one and can leave a mixed state on failure"
open: 0
total: 17
recorded: 2026-12-08T10:53:16.737Z
---

# Phase 95: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-02 | warning | fixed | 95-REVIEW-FIX.md |
| WR-04 | warning | fixed | 95-REVIEW-FIX.md |
| WR-06 | warning | fixed | 95-REVIEW-FIX.md |
| WR-07 | warning | fixed | 95-REVIEW-FIX.md |
| WR-08 | warning | fixed | 95-REVIEW-FIX.md |
| IN-01 | info | skipped | accepted: drm scan uses unresolved path; result is only a boolean and an arch |
| IN-02 | info | skipped | accepted: test/census CLI edge cases only |
| IN-03 | info | fixed | quick 261223-ib9 (`52e31237b4`) |
| IN-04 | info | fixed | quick 261223-ib9 (`52e31237b4`) |
| IN-05 | info | fixed | quick 261223-ib9 (`b16d25b327`) |
| IN-06 | info | skipped | accepted: lock wait has no timeout but the holder's work is bounded |
| IN-07 | info | skipped | accepted: unused crate op kept, same precedent as other retired steamlib ops |
| CR-01 | critical | fixed | 95-16 (atomic writes, guarded backup, per-bottle lock; round-2 review confirmed) (not in the current review) |
| CR-02 | critical | fixed | 95-16 (real-parent containment; round-2 review confirmed) (not in the current review) |
| WR-01 | warning | fixed | 95-18 (Registrant per op, quitting checks; round-2 review confirmed) (not in the current review) |
| WR-03 | warning | fixed | 95-18 (both channels in LONG_RUST_CHANNELS; round-2 review confirmed) (not in the current review) |
| WR-05 | warning | fixed | 95-16 (two-pass withhold; round-2 review confirmed) (not in the current review) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
