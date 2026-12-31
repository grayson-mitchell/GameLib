---
created: 2026-12-27T00:00:00.000Z
title: 'Live check: cancelling an update offers no "Delete Files"'
area: downloads
severity: minor
platform: any
ready: live-gate
files:
  - src-tauri/src/downloads_runners.rs
---

## Problem

Left over from Phase 93 (`93-UAT.md` 6; code review CR-02 and CR-03). The install half passed live: "Delete Files" removes only the
cancelled install. Nobody has recorded what the cancel dialog offers for an update. If it offered "Delete Files", a user could delete
an installed game by cancelling its update. This is covered by unit tests only.

## Check

1. When a game has an update pending, start the update.
2. Press cancel while it runs and look at the choices, without choosing one that deletes.

Passes: there is no "Delete Files" choice, and the game is still installed after the cancel.

## Closed 2026-12-30: passed on macOS

No game had an update pending, so the updates were made with "Change version…" on a GOG game (Racine), which queues a normal update.
The user cancelled two of them from Downloads and saw no "Delete Files" either time.

- **1.0.7 to 1.0.3:** the cancel came after the download had reached 100%, so the update finished. It proves the dialog only.
- **1.0.3 to 1.0.7:** cancelled four seconds in. `gogdl` was aborted, the history records the update as `abort`, and the game still
  shows as installed. All 42 files kept their size and modification time, and the install record still says 1.0.3.

The second cancel came before the first file was written, so a cancel with files half replaced was not seen. Only GOG was run.
