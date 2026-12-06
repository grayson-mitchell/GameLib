---
created: 2026-12-03T12:00:00.000Z
title: "Steam uninstall refusals for an unresolvable install path or an invalid appId never send done"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs (uninstall_native)
  - src/backend/utils/uninstaller.ts
severity: medium
platform: any
ready: code
---

## Problem

The `root === null` refusal (`install_path does not resolve inside any known root`) and the `Invalid appId` refusal
answer `refused: true` with no `gameStatusUpdate done`. `uninstaller.ts` suppresses its own tail `done` for Steam
(`installManagedExternally`), so after the click the tile can stay on "Uninstalling" until something else refreshes it.

Recorded by the 90.1-08 oracle (`uninstall--refused-root-null-no-install-path`, `uninstall--refused-root-null-outside-libraries`,
`uninstall--refused-invalid-app-id`) and copied as recorded by 90.1-13 (D-18).

## Fix

Send the terminal `done` on these refusals as the other uninstall refusals do (in the Rust op and the TS route shell
that runs the same check), and re-record the three cases.

## Resolution 2026-12-06

Closed with no code change (Phase 90.3 decision D-03): the premise no longer holds. `src/backend/utils/uninstaller.ts` sends `done` for any refused result before the Steam-suppressed tail, and `uninstaller.test.ts` ("a refused uninstall keeps settings, prefix and fix file, sends done, no notify") pins it, so the tile settles on these refusals.
