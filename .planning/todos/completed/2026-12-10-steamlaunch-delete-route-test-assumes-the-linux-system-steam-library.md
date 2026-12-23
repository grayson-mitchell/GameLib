---
created: 2026-12-10T20:00:00.000Z
title: "steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record fails on macOS: it plants a Linux /usr/share/steam install path"
area: steam
files:
  - src-tauri/src/steamlaunch_dispatch.rs (the test, ~line 2300-2330; `native_copy` sets `fake.install_path` to /usr/share/steam/steamapps/common/Dota)
  - src-tauri/crates/gamelib-steaminstall/src/location.rs (`steam_libraries` adds SYSTEM_STEAM_LIBRARY only under cfg!(target_os = "linux") and only when the directory exists)
severity: minor
platform: macos
ready: code
---

## Problem

`cargo test --bin gamelib-shell` has one failing test on macOS:
`steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
(`steamlaunch_dispatch.rs:2318`, `left: gamelibDelete false, right: gamelibDelete true`).

The test's `native_copy` fake puts the library entry's install path at `/usr/share/steam/steamapps/common/Dota`
and expects the delete route to resolve it native, "in the system Steam library". `location::steam_libraries`
adds `/usr/share/steam` on Linux only, and only when that directory exists, so on macOS (and on a Linux host
without the distro package) the path is outside every root and the route answers closed.

Pre-existing, found by 96-13 and confirmed by 96-26: `git log fd168a544..HEAD` over
`src-tauri/src/steamlaunch_dispatch.rs` and `src-tauri/crates/gamelib-steaminstall` and
`src-tauri/crates/gamelib-steamlaunch` is empty, so no phase-96 commit touched the test or the code it reads.

## Fix

Give the test a library root that resolves on every host (a root the fake lists, not the Linux system path), or
gate the system-library arm with `#[cfg(target_os = "linux")]` and add a host-neutral twin for the rest of the
route's reads (the setting, the pending record).

## Resolution (2026-12-23)

One of four todos for the same failing test. The test was wrong, not the route: it planted a Linux system library path. `b8a6dca2f5`
gives it its own Steam library in a temporary home. In `Rust test` run 51280648831 (`7856dbca72`) it passes on macOS, Ubuntu and
Windows, including the case where an unset `enableSteamNativeDelete` follows `enableSteamNativeInstall`.
