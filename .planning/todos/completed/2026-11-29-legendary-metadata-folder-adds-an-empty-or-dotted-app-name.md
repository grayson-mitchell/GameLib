---
created: 2026-11-29T22:00:00.000Z
title: "A file named .json in legendary's metadata folder adds the empty app name to the account"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:133-145 (loadGamesInAccount)
  - src-tauri/crates/gamelib-legendary/src/library.rs (app_names_of, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadgamesinaccount--filenames.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). The app name is the file name minus its last dotted
segment, so `.json` adds the empty name and `dotted.app.name.json` adds `dotted.app.name`. legendary never writes such
files, so this only matters for a hand-edited folder, where the empty name then fails every load.

## Solution

Not part of the port. Ignore an empty name.

## Resolution 2026-12-11

Fixed in 39dc875199 (91.2-21, D-48 C): `library::app_names_of` leaves out an empty name (a file called `.json`) and a name that starts with `.`; a name with a dot inside is still an app. Delta key legendary-library-ignores-empty-and-dotted-names; reading the same folder twice gives the same account.
