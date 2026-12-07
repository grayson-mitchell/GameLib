---
created: 2026-12-03T09:54:00.000Z
title: "Steam unsafe-installdir rejection says \"PICS installdir\" when the candidate came from the on-disk ACF"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (sanitize_installdir, resolve_steam_install_target)
  - src/backend/storeManagers/steam/installLocation.ts (sanitizeInstalldir)
severity: minor
platform: any
ready: code
---

## Problem

`resolveSteamInstallTarget` reads the installdir from the target library's ACF first and funnels it through the same
`sanitizeInstalldir`. When that ACF candidate is rejected, the message still reads `rejected unsafe PICS installdir`,
so a log reader looks at the wrong source when investigating a planted or corrupt ACF.

Recorded by the 90.1-01 oracle (`install_location--target-unsafe-from-acf`) and copied as recorded by 90.1-09 (D-18):
the Rust message is the same text.

## Fix

Pass the source (`acf` or `pics`) into the sanitizer and name it in the message, keeping the word "traversal" that the
error classifier keys on. Re-record the two `target-unsafe-*` cases.

## Resolution 2026-12-07

The message half landed in 90.3-01: the sanitizer takes an `InstalldirSource` and an ACF-sourced rejection says ACF (PICS text unchanged, "traversal" kept for the classifier). The install log line is here (90.3-06): `location_error_result` logs "rejected an unsafe installdir for appId N" with no source word, since the location message names it. Commit d4de4e409.
