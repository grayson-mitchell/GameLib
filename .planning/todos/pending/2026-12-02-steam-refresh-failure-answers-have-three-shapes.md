---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: a failed Refresh answers null, an exec with stderr, or a rejection depending on where it failed"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (Run::refused, Run::fail_owned, Run::sync_failed)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (failOwned, syncFailed: the TS originals)
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--owned-apps-failed.json
severity: minor
platform: any
ready: code
---

## Problem

The Rust Refresh copies the three failure shapes the TypeScript had (goldens `refresh--refused-*`,
`refresh--owned-apps-failed`, `refresh--transport-failure`, `refresh--apply-throws-sync-failed`):

- a refused logon, a deferral or an empty SteamID answers `exec: null`;
- an owned-apps failure or a transport failure answers `exec: {stdout: "", stderr: <detail>}`, where a transport
  failure's detail is `Error: <message>` (the TypeScript `String(err)`);
- an apply failure answers `Err`, which the shim rethrows.

A caller that reads only `exec` cannot tell a deferral from a refusal, and the `Error: ` prefix is a JavaScript
artefact the Rust now reproduces on purpose.

## Why it is parked

The renderer reads `steamSyncStatus`, which carries the reason in every case, not the `ExecResult`. Changing the
shapes changes the shim contract (90-18).

## If it ever matters

Answer one shape: `exec` always an object, with the reason word in `stderr`, and drop the `Error: ` prefix.
