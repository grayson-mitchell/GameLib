---
created: 2026-11-29T22:00:00.000Z
title: "Removing an app that is not in the third-party list removes the last entry"
area: legendary
files:
  - src/backend/storeManagers/legendary/thirdParty.ts:removeInstalledGame (findIndex -1 then splice(-1, 1))
  - src-tauri/crates/gamelib-legendary/src/disk/third_party.rs (remove_installed_game, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--thirdparty--remove-an-absent-app-drops-the-last-entry.json
severity: medium
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-18: `third_party::remove_installed_game` removes and writes only when it finds the app, so an unlisted app leaves the list byte-equal and a list that cannot be read is logged and not rewritten. Named delta: `third-party-remove-of-an-absent-app-drops-the-last-entry` in golden/flows/deltas.json and golden/library/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). `findIndex` answers -1 for an app that is not listed and
`splice(-1, 1)` then drops the final element, so a stale uninstall of one third-party game silently forgets another. A
removal from an absent or corrupt file writes `[]`, which also loses whatever a corrupt file still held.

## Solution

Not part of the port. Remove only when the index is found, and do not rewrite a file that could not be read.
