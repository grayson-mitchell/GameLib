---
created: 2026-12-08T09:00:00.000Z
title: "steamlaunch_dispatch delete-route test is red on the Linux and macOS CI legs"
area: steam
files:
  - src-tauri/src/steamlaunch_dispatch.rs (tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record, assertion at :2318)
severity: medium
platform: any
ready: code
---

## Problem

`Rust test` run 47939292203 at `755b3eed4`, leg `cargo-test (ubuntu-latest)`, Tauri shell crate:
`steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` panicked at
`src/steamlaunch_dispatch.rs:2318:9`. The assertion expects `{"delegated": false, "gamelibDelete": true}` and gets
`gamelibDelete: false`. The previous full run, 47800056377 at `3d00a1603`, failed the same test on both the Linux and
the macOS legs, so it is not Linux-only (the plan named Linux; the evidence says any unix CI leg). Found while
re-baselining CI at the start of 91.1 (91.1-01); not caused by any 91.1 file.

## Solution

Owner: the phase that last touched `steamlaunch_dispatch.rs` (90.2-34, `ea5998180`). Diagnose from the assertion at
:2318: the test name says the route reads the root, the setting and the record, so start with which of the three
differs on a CI runner (no Steam install, no user profile). 91.1-24's CI proof lists this as a pre-existing red and does not fix it.

## Resolution (2026-12-23)

One of four todos for the same failing test. The test was wrong, not the route: it planted a Linux system library path. `b8a6dca2f5`
gives it its own Steam library in a temporary home. In `Rust test` run 51280648831 (`7856dbca72`) it passes on macOS, Ubuntu and
Windows, including the case where an unset `enableSteamNativeDelete` follows `enableSteamNativeInstall`.
