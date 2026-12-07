---
created: 2026-12-03T09:51:00.000Z
title: "Steam readAcfInstalledDepots reads a malformed ACF as an install with no depots instead of null"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (read_acf_installed_depots)
  - src/backend/storeManagers/steam/acfInstalledDepots.ts (readAcfInstalledDepots)
severity: medium
platform: any
ready: code
---

## Problem

An ACF that exists but does not parse answers `{ installedDepots: [] }` with no buildid, not `null`. The doc comment
says null for an unreadable manifest. To update detection this looks like an installed app with zero depots: an update
plan built on it sees nothing installed and can download every depot again, and a retire decision has no old gids to
compare.

Recorded by the 90.1-01 oracle (`install_location--acf-installed-depots-malformed`) and copied as recorded by 90.1-09
(D-18): the Rust returns `Some(AcfInstalledDepots { buildid: None, installed_depots: [] })` when
`steamfiles` reports `exists: true, parsed: false`.

## Fix

Answer `None` when the read did not parse (`record` is absent), matching the doc comment, and re-record the case.
Check the update-detection callers (90.1-14) treat `None` as "cannot tell" rather than "not installed".

## Resolution 2026-12-06: fixed in 90.3-01

`read_acf_installed_depots` now answers `None` for an ACF that exists but does not parse, as it already did for a
missing one, so a caller reads "cannot tell" instead of an install with no depots. The `-malformed` golden answers
`null` (recorded in `deltas.json`). The estimate caller already maps `None` to "The install manifest could not be
read"; the job and opt-in callers treat it like an empty list. Fix commit `bb0869e8c`. The TypeScript reader
`acfInstalledDepots.ts` is the retired oracle and was not changed.
