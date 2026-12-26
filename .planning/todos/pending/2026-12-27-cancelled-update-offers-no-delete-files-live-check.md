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
