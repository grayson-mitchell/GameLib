---
phase: quick-261231-dsi
plan: 01
subsystem: launch scripts
tags: [settings, launch-scripts, dialogs]
requires: []
provides:
  - "tell_after_script_failed: the dialog for an after-exit script that is missing or could not start"
affects: [every path box in the app, after-exit scripts of every store]
requirements: [QUICK-261231-dsi]
completed: 2026-12-31
status: complete
---

# Quick 261231-dsi: Script paths are trimmed, a failed after script is told Summary

Worked inline from the todo, without a separate PLAN. Code: a4a43b7795.

## What changed

- `PathSelectionBox` drops the whitespace around a typed or pasted path when it is committed, so this holds for every path box and
  not only the two script fields. A path from the file picker and a value already saved are left as they are.
- An after-exit script that is missing or cannot start shows one dialog with the game, the path and where to fix it. It covers the
  launch funnel, Steam games GameLib starts itself, and a script owed from an earlier run (re-adoption). Nothing waits for it.
- A script stopped because GameLib is closing shows nothing.

## Left as it was

- An owed script is still claimed before it runs, so a run that fails to start is lost; the user is now told.
- A before script that exists but cannot start still shows no dialog (90.3-03, D-02).
- A path already saved with a space in front stays until it is entered again.
- The new texts are English only, recorded in the presence baseline.

## Tests

gamelib-launch passes with clippy and fmt clean; PathSelectionBox and the i18n meta tests, tsc, eslint and prettier pass. Not
checked in the running app.
