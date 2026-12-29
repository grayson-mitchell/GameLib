---
created: 2026-12-29T03:00:00.000Z
title: "Nothing calls the Steam boot reconcile, so an interrupted install outside the download queue is never announced at start"
area: steam
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs (`ReconcileMode::Boot`, `resume_surface`, `RESUME_NOTIFY_KEY`)
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (`ReconcileKind` has no boot kind)
  - src-tauri/src/steam_reconcile.rs (the window-focus pass; "nothing at boot")
severity: minor
platform: any
ready: code
---

## Problem

`Owner::reconcile` in `ReconcileMode::Boot` runs `resume_surface`: it marks an install interrupted before the last exit as resumable, shows
"An interrupted install for {{game}} is ready to resume", clears a breadcrumb whose install finished on disk, and clears a
resume marker that nothing on disk backs.

No production code passes `Boot`. `ReconcileKind` offers only `AfterRefresh`, `RestoreLocal` and `Focus`, and a search of `src-tauri`
finds `Boot` only in the steamlib crate itself and its tests. The TypeScript caller was `init()`, which 98.2-17 already recorded as having
no production caller.

Found on 2026-12-29 (Pop!_OS 24.04) while looking for a notification to test: a Steam install was stopped by quitting GameLib and
nothing was announced at the next start. That run does not show the bug by itself: the game was still in the download queue, which the
pass skips by design (`in_flight`), and Downloads offered it as resumable. The missing caller was found by reading the code.

## Solution

Decide first whether the pass is still wanted, now that the download queue offers a persisted Steam install for resuming:

- If yes, run it once after boot, off the boot path and bounded, with the queue's appIds in `in_flight`. It must only announce and never
  resume (`.planning/debug/resolved/steam-startup-resume-crash.md`).
- If no, remove `Boot`, `resume_surface` and the `steam.resumeAvailable.notify` string, and check first what else clears a stale
  breadcrumb or resume marker.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `eeb70700d5` with the "yes" option: a failed or cancelled install leaves the queue but keeps its files and marker, and only this pass clears a marker with nothing on disk. The notice comes at every start until the install is resumed or removed. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
