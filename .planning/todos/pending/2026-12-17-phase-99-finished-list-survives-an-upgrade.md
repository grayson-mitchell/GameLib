---
created: 2026-12-18T00:00:00.000Z
title: "Phase 99 owes the finished download list an upgrade check, with its signed update-from-previous-release test"
area: downloads
files:
  - src-tauri/crates/gamelib-downloads/src/finished.rs
  - src-tauri/crates/gamelib-downloads/src/store.rs
  - src-tauri/crates/gamelib-downloads/src/actor.rs
severity: medium
platform: macos
ready: live-gate
---

## Why

Check 4 of the Phase 93 download-queue live checks ("the finished list survives an upgrade", D-13) needs two signed
builds: the previous release installed, then the new signed build installed over it. Phase 98's gate runs from
`pnpm tauri:dev`, which has no signed build and no previous release to upgrade from, so the check cannot run there.
Phase 98 D-12 moved it out of the 98 family's final gate (98.5) and into Phase 99, whose success criterion 2 is the signed
update-from-previous-release test ("Auto-update from the previous release to this build succeeds, and credentials and
settings carry over"). Run this check inside that test, on the same two builds.

Checks 1, 2, 3, 5 and 6 and the "Also check" items of `2026-12-17-phase-93-download-queue-live-checks.md` stay with the
98 family's final gate (98.5). Nothing here has been run.

If a step needs the network off, turn it off only for that action and turn it back on before reporting (the operator
needs the network to talk to Claude). Record the result as pass or issue, with the date.

## The check (carried verbatim from the 93 todo, check 4)

**The finished list survives an upgrade** (D-13).
- Do: on the previous signed build, have at least two finished entries and one queued item; note both lists. Install
  the new signed build over it and open it.
- Passes: the finished entries and the queue look the same as noted.
