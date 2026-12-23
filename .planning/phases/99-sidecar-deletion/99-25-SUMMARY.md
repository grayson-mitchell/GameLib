---
phase: 99-sidecar-deletion
plan: 25
subsystem: infra
tags: [tauri-plugin-updater, auto-update, macos, live-check]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-06's update check at launch and its exit work
provides:
  - A real self-update on macOS from the real feed, 0.7.9 to 0.8.0, with refuse, cancel and install each tried once
  - 99-UPDATE-REHEARSAL.md, Result pass, which 99-21 needs before it publishes
affects: [99-21, 99-22]

key-files:
  created:
    - .planning/phases/99-sidecar-deletion/99-UPDATE-REHEARSAL.md
  modified: []
  deleted: []

requirements-completed: []
completed: 2026-12-23
---

# Phase 99 Plan 25: Update rehearsal Summary

**A debug build that called itself 0.7.9 was offered 0.8.0 by the real feed, and updated and restarted itself once, notarized and whole**

## Tasks

1. Check the real feed, prepare the 0.7.9 copy: `41b94899fe`
2. The three steps with the operator: `18d7c858ec`

## Results

- Not now: still 0.7.9. Install and Cmd+Q during the download: still 0.7.9, signature valid. Install: 0.8.0, `codesign --strict` and
  `spctl` accept it, the exit work ran once, one box only.
- The operator's real folders: 0 differing lines before and after.
- No source file changed, so the rehearsed commit `7b41e0fe09` still stands for the update code. A later change to
  `app_update_native.rs`, `quit_native.rs` or `app_update.rs` makes this evidence old.

## Deviations

- Task 2 was finished by the orchestrator in this plan's worktree, not by a new agent.
- The baseline of the real folders was taken again before step 1, because a GameLib development build had been open.

## Not covered

The Windows installer, the AppImage, an update between two published versions, and the running-download question with a real download.

## Self-Check: PASSED

The plan's Task 2 verify command exits 0.
