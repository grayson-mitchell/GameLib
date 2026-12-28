---
created: 2026-12-22T00:00:00Z
title: A Steam game's install badge only reconciles on window focus and ignores the uninstalling state
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3h. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Phase 98.5 live gate, item 9, launch 3: WazHack was uninstalled in Steam at 06:39:43; the tile still read installed after clicking
back into GameLib and updated some time later. The focus listener was attached (terminal log). Reconcile runs only on window
focus, focus came 6 seconds before Steam finished uninstalling, and the diff ignores the uninstalling flag
(`reconcile.rs`, near line 243). Whether the focus pass missed it or the screen missed the push is not proven.

## Fix direction

Treat the uninstalling state (`STATE_UNINSTALLING`) as a reason to reconcile again shortly after, or watch the install manifest
for the removal, so the badge no longer depends on a second focus. Prove the cause first with a log line on the focus pass
(what it saw) before changing the diff.

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-GATE-FINDINGS.md` and the `test: 9` gap
entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
