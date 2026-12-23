---
created: 2026-12-19
title: Rust test for the Steam delete route fails every run on the Mac
area: steam
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
---

## Problem

`steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
(`-p gamelib-shell --bin gamelib-shell`) fails on macOS at `steamlaunch_dispatch.rs:2752`, at main
`54e43a9d7f`, both in the full run and alone. The first assertion expects
`{"gamelibDelete": true, "delegated": false}` for `enableSteamNativeDelete: true` and gets
`{"gamelibDelete": false, "delegated": false}`, the closed reply.

Found during the 92.2 re-verification. No 92.2 commit touches this file or `gamelib-steamlaunch`.

## Not established

Whether the product route or only the test is wrong, and on which OSes. The test's install path is
`/usr/share/steam/...`, a Linux path, so a platform-dependent root resolution is one guess to check.

## Resolution (2026-12-23)

One of four todos for the same failing test. The test was wrong, not the route: it planted a Linux system library path. `b8a6dca2f5`
gives it its own Steam library in a temporary home. In `Rust test` run 51280648831 (`7856dbca72`) it passes on macOS, Ubuntu and
Windows, including the case where an unset `enableSteamNativeDelete` follows `enableSteamNativeInstall`.
