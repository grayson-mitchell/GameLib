---
created: 2026-12-04T14:00:00.000Z
title: "Steam cancel-delete with a failed conflict scan keeps the partial tree but drops its manifest and breadcrumb, and says deleted"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/cancel_delete.rs (delete_cancelled_install)
severity: medium
platform: any
ready: code
---

## Problem

When the `steampoll_acf_find_other_manifests` scan cannot run, cancel-delete treats it as a conflict (T-75-55) and keeps
the partial `common/<installdir>` tree, which is right. It then still removes `appmanifest_<appId>.acf` and its `.tmp`,
clears the resume breadcrumb and answers `{ status: 'deleted' }`. The partial bytes stay on disk with no ACF and no
breadcrumb, so nothing in GameLib can find them again. That is the untracked residue case C of
`.planning/todos/completed/2026-08-16-aborted-depot-residue-has-no-acf.md` describes, and the user was told the files
are gone.

The TypeScript did the same (`resume_cancel--cancel-delete-conflict-check-failed-keeps-tree`, recorded by the 90.1-05
oracle). 90.1-16 copied it (D-18).

## Fix

Split the two conflict kinds. A real shared installdir (another manifest names it) keeps today's manifest-only removal.
An unknown conflict (the scan failed) should refuse the whole delete with a reason such as `conflict check failed`,
keeping the manifest and the breadcrumb so the partial stays resumable and visible. Re-record the golden case and pin
the refusal in `golden_resume_cancel.rs`.

## Resolution 2026-12-06: fixed in 90.3-05 (D-04)

The scan's failure arm in `cancel_delete.rs` now refuses the whole delete with `conflict check failed` before anything
is removed, so the manifest, its `.tmp`, the breadcrumb and the partial tree all stay and the partial install remains
resumable and visible. The unknown-conflict sentinel is gone. The `conflict-check-failed-keeps-tree` golden is re-recorded
(its `deltas.json` line says why) and `a_failed_conflict_scan_refuses_the_whole_delete_and_keeps_the_breadcrumb` pins
the refusal. The refusal also shows the D-04 toast (the downloaded files could not be deleted and some may still be
on disk). Commits 94a2e43aa (fix) and dcd0d717b (the toast).
