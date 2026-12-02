---
created: 2026-12-02T06:10:00.000Z
title: "`getLatestVersion` answers the cached `overlay_version.json` for an overlay that is not installed, and asks legendary for status only when the file is missing"
area: legendary
files:
  - src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts:66-85 (getLatestVersion)
  - src-tauri/crates/gamelib-legendary/src/eos.rs (latest_version)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--getLatestVersion--macos-version-file-present-not-installed.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--getLatestVersion--macos-installed-file-still-missing-logs-an-error.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-10 eos golden (D-20 candidate 8), copied by 91-17 (D-15). The installed test only guards the refresh: a stale `overlay_version.json` left behind by an uninstalled overlay is still answered, so the renderer can offer an update for an overlay that is gone. A file still missing after the refresh logs `EOS Overlay information not found after manual update. User is probably not logged in anymore` and answers an empty text, which the renderer cannot tell from an overlay with no version.

## Solution

Not part of the port. Answer an empty version for an overlay that is not installed whatever the file holds, and answer a distinct `not-signed-in` state for the missing file. Update the two goldens and the replay.
