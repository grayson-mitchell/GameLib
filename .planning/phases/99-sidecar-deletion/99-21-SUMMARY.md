---
phase: 99-sidecar-deletion
plan: 21
subsystem: release
tags: [release, updater, triage]

requires:
  - phase: 99-sidecar-deletion
    provides: the answered sittings (99-20) and the update rehearsal (99-25)
provides:
  - "v0.16.0 published as a pre-release; the updater feed serves it"
  - "Triage of the 24 draft results that are not a pass"
affects: [99-22, 99-23]

key-files:
  created: []
  modified:
    - .planning/phases/99-sidecar-deletion/99-RELEASE.md
    - .planning/phases/99-sidecar-deletion/99-UAT.md
    - README.md

key-decisions:
  - "Operator, 2026-12-25: make and test the 0.16.1 fixes on main before publishing 0.16.0"
  - "Operator, 2026-12-26: 0.16.0 published; item 6 was put in the same question with the recommendation to accept"

requirements-completed: []
completed: 2026-12-26
---

# Phase 99 Plan 21: Triage and 0.16.0 published Summary

**0.16.0 is public, the feed serves the same bytes as the release, and the installed Mac copy logs `updater: up to date`**

## Results

- 24 results that are not a pass have one row each in `99-RELEASE.md`, with a class and an outcome.
- Promotion run 51845262453 succeeded; no second release build began. Digests and link results are in `99-RELEASE.md`.
- The links were checked with a request for the first 100 bytes, so they answer 206 and not the 200 the plan names. The Mac update package was
  fetched whole and matches GitHub's digest.
- README no longer says that no signed macOS release has been published.

## Deviations

- Publishing waited for three fixes on `main` (quick `261225-wfx`), by the operator's decision. The 0.16.0 draft and tag were not changed for them.
- Humble sync on Windows is still open, cause unknown. It does not hold up 0.16.1.

## Next

99-22: 0.16.1 and the live update on three systems.
