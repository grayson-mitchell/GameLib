---
created: 2026-12-11T08:20:00.000Z
title: "The EOS overlay panel offers Update right after a fresh install, so Check for updates is not reachable"
area: settings
files:
  - src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx:148-169 (installEosOverlay never re-reads the installed version), :379 and :400 (the version comparison that picks the button)
  - src-tauri/crates/gamelib-legendary/src/eos.rs:104 (status, the installed version), :316 (latest_version)
severity: minor
platform: any
ready: code
---

## Problem

Seen in the 91.2-26 live gate (item 4, signed v0.15.5, 2026-12-11). After `Installing EOS Overlay` finished and its own
update check ran (`Updating EOS Overlay information` 21:08:31), the panel showed Update instead of Check for updates. The
operator's "check for an update" step therefore ran Update (a confirm dialog, then `Getting EOS Overlay install size` at
21:08:40 with nothing to download). `installEosOverlay` sets the installed flag and the latest version but leaves
`eosOverlayVersion` at the empty string the not-installed status gave it, so `eosOverlayVersion !== eosOverlayLatestVersion`
right after every fresh install.

## Fix

Re-read the status (version) after the install before the update check, and add a renderer test for the button shown after a
fresh install.
