---
created: 2026-12-03T12:00:00.000Z
title: "Steam native delete asks Steam to uninstall a running game because the running read answered 0"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs (decide_native_delete)
  - src-tauri/crates/gamelib-steampoll/src/running.rs
severity: minor
platform: macos
ready: live-gate
resolved: 2026-12-29
resolution: "Quick 261228-ue7. The recorded case was already fixed by 41f68fc03c; the gap with two games running is closed. Live checks: 2026-12-29-live-checks-of-the-steam-uninstall-fixes.md"
---

## Problem

In `uninstall--gamelib-refused-steam-error-16-running` the strict running read (`steampoll_read_running_app_id`)
answered 0 and the `ps` folder check found nothing, so the delete route asked Steam to UninstallApp; only Steam's own
EAppUpdateError 16 refused it. Live gate D (2026-11-07) saw the same with WazHack. The outcome is safe, but the two
GameLib-side checks did not see the running game.

Recorded by the 90.1-08 oracle and copied as recorded by 90.1-13 (D-18).

## Fix

Find which running signal Mac Steam's own error 16 sees that registry.vdf and the `ps` argv scan miss (an argv[0]
that is relative, which `lsof` resolves for Stop, is one candidate) and add it to the delete route's check.
