---
created: 2026-12-09T09:00:00.000Z
title: "`getLatestEosOverlayVersion` answers an empty text for a missing `overlay_version.json` after the refresh, which the renderer cannot tell from an overlay with no version"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/eos.rs (latest_version)
  - src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx (the latest-version read)
  - src/common/types/ipc/native.ts (getLatestEosOverlayVersion)
severity: minor
platform: any
ready: code
---

## Problem

The second half of the 91-10 eos golden's D-20 candidate 8, split off from `legendary-eos-latest-version-reads-the-version-file-whether-or-not-the-overlay-is-installed` when 91.1-22 fixed the first half (an overlay that is not installed answers an empty version whatever the file holds). An installed overlay whose `overlay_version.json` is still missing after the one `legendary status` refresh logs `EOS Overlay information not found after manual update. User is probably not logged in anymore` and answers an empty text, the same answer a not-installed overlay gives, so the renderer cannot offer "sign in again" for the one case where that is the fix.

## Solution

Answer a distinct state for the missing file (a `null` version, or a small `{ status: 'not-signed-in' }` shape) and teach `EosOverlay.tsx` to show the sign-in hint for it. It changes the channel's return type in `native.ts` and `nativeChannels.json`, so it is a renderer-contract change, not a port fix. Update the golden case `eos--getLatestVersion--macos-installed-file-still-missing-logs-an-error` and its replay delta with it.

## Resolution

2026-12-10, 91.2 plan 04, commit `565711480` (delta `legendary-eos-latest-version-missing-file-is-not-signed-in`). An installed
overlay whose `overlay_version.json` is still missing after the one refresh now answers the error text
`legendary_eos_latest_version:not-signed-in` (a new `EosError::NotSignedIn`), and still logs the existing "not found after
manual update" line. The renderer contract did not change (D-14): `getLatestEosOverlayVersion` keeps its type in `native.ts`
and `nativeChannels.json`, and `EosOverlay.tsx` already reaches the call through `callOrDeclare`, whose rejection branch sets
the panel's unavailable state. A dedicated "sign in again" hint in the panel is a renderer follow-up, not done here. The live
Windows and Linux checks stay with Phase 99.
