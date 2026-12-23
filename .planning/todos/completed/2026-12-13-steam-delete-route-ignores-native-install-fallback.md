---
created: 2026-12-13T00:00:00.000Z
title: "getSteamDeleteRoute: unset enableSteamNativeDelete no longer follows enableSteamNativeInstall (shell test fails)"
area: steam
files:
  - src-tauri/src/steamlaunch_dispatch.rs
severity: medium
platform: any
ready: code
---

## Problem

Found by the 96.4 gap pass's post-merge test gate (2026-12-13). Failing test:
`steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
(`cargo test -p gamelib-shell --bin gamelib-shell steamlaunch_dispatch_delete_route`). It fails 3 of 3
runs on its own, and 1 of 1370 in the full shell-binary run.

The assertion at `src-tauri/src/steamlaunch_dispatch.rs:2733` ("Unset follows
enableSteamNativeInstall"): with settings `{ "enableSteamNativeInstall": true }` and
`enableSteamNativeDelete` unset, the reply is `{"gamelibDelete": false, "delegated": false}`. The
expected reply is `{"gamelibDelete": true, "delegated": false}`. The explicit
`enableSteamNativeDelete: true` case just before it passes.

The 96.4 gap commits (1c3412320b..HEAD) touch none of the delete-route code, so this was already
broken before them. Suspects: the 96.3 route/uninstall refactors on 2026-12-12 (96.3-11, 96.3-13)
moved the bottle arms and the install wire. One of them may have dropped the settings fallback, or
the test fixture may no longer match the new reply shape. `delegated: false` together with
`gamelibDelete: false` is neither of the two shapes the test allows, which points at the code.

## Done when

The fallback is restored, or the test is updated with the reason, after checking which one the
design intends. The full `cargo test -p gamelib-shell --bin gamelib-shell` run is green.

## Resolution (2026-12-23)

One of four todos for the same failing test. The test was wrong, not the route: it planted a Linux system library path. `b8a6dca2f5`
gives it its own Steam library in a temporary home. In `Rust test` run 51280648831 (`7856dbca72`) it passes on macOS, Ubuntu and
Windows, including the case where an unset `enableSteamNativeDelete` follows `enableSteamNativeInstall`.
