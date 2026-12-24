---
phase: 99-sidecar-deletion
plan: 19
subsystem: infra
tags: [release, version, updater, draft]

requires:
  - phase: 99-sidecar-deletion
    provides: release candidate and clean dry run (99-18)
provides:
  - "Draft release v0.16.0 on commit 29a32b57d6: eight assets, six manifest keys, not published"
  - "release-check.cjs, which tells a complete release from a broken one"
  - "Size table against v0.15.6"
affects: [99-20, 99-21, 99-22]

actuals:
  tasks: 3
  commits: 6

tech-stack:
  added: []
  patterns:
    - "A test recorder behind a process-wide logger takes only lines of its own thread"

key-files:
  created:
    - .planning/phases/99-sidecar-deletion/release-check.cjs
    - .planning/phases/99-sidecar-deletion/99-RELEASE.md
  modified:
    - package.json
    - public/changelog.json
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/tauri.conf.json
    - src-tauri/crates/gamelib-steambridge/tests/golden_session_reactions.rs
    - .planning/phases/99-sidecar-deletion/99-CI-LOG.md

key-decisions:
  - "Operator, 2026-12-24: Claude pushes the commit and the tag; publishing is asked separately"
  - "Operator, 2026-12-24: the tag may go up once the macOS steps pass on their Mac, before GitHub's macOS job ends"
  - "Operator, 2026-12-24: the changelog does not name 0.15.6, which was never public"

requirements-completed: []
---

# Phase 99 Plan 19: The 0.16.0 draft

**There is one draft, v0.16.0, built from a tested commit, with no Node runtime in any package. It is not published, and the update feed still says 0.8.0.**

## Task results

1. **Version and checker:** five files say 0.16.0. `release-check.cjs` accepts v0.15.6 as 0.15.6 and refuses it as 0.16.0 and with a key missing.
2. **Push and tag:** `v0.16.0` is on `29a32b57d6`; all five workflows are green on that commit.
3. **Draft:** run 51545225054 green on all three systems at the first attempt; inspection clean; macOS app signed and notarized; sizes in
   `99-RELEASE.md`. The macOS dmg is 37 % smaller, the AppImage 25 %, the Windows installer 20 %; the installed Mac app is 46 % smaller.

## Deviations

- The first push (`43efad819e`) had a red macOS test. The cause was the test: parallel tests shared one log recorder. The operator allowed the
  push of the fix, a test-only change with a test that fails without it.
- The tag was pushed before GitHub's macOS test had ended, with the operator's leave. The plan wanted all five green first; the job passed later.
- The version check of the tagged commit failed on a shell quoting mistake just before the tag push and was repeated right after it: 0.16.0, on `main`.

## Not proved

- Nobody has installed the draft yet. That is 99-20.
- The Windows package is unsigned, as before.
- About 28 other test files install a process-wide logger without a thread check. They were counted, not audited.
