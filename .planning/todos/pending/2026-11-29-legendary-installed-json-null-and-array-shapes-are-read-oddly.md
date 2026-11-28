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
