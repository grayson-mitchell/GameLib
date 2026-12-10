---
created: 2026-11-29T22:00:00.000Z
title: "installed.json as null is logged as corrupted, as an array is keyed by index, and a third-party entry replaces an installed one"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:181-211 (refreshInstalled)
  - src-tauri/crates/gamelib-legendary/src/disk/installed.rs (object_entries and read_installed, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--refreshinstalled--null-json-logs-and-is-empty.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--refreshinstalled--array-json-is-keyed-by-index.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--refreshinstalled--third-party-appended-last-wins.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). `Object.entries(null)` throws, so a `null` file logs the
corrupted-file error. A JSON array is keyed "0", "1" and so on. A third-party entry with the name of an installed game
replaces it in place with only `app_name` and `platform`, which loses its install path and version. legendary writes
none of these shapes today.

## Solution

Not part of the port. Accept only an object, and let the installed record win over a third-party one.

## Resolution 2026-12-11

Fixed in 7bbf3ae2c0 (91.2-21, D-48 C): `disk::installed::read_installed_file` accepts only a JSON object. Anything else (`null`, an array, a number, text, a boolean) reads as no installs and logs the one warning `legendary installed.json is not an object; reading no installs`; the corrupted-file line stays for a file that cannot be read or is not JSON. The third-party list now adds an entry only for an app `installed.json` does not hold, so the installed record keeps its install path and version. Delta key legendary-library-installed-json-is-an-object.
