---
created: 2026-12-17
title: Three gamelib-shell tests left red by phase 97.3
area: testing
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/legendary_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/engine_dispatch.rs
---

## Problem

`cargo test --bin gamelib-shell` has three reds that were already red before phase 92.3 (at `81f4cbb6f4`). All three were caused by 97.3 changes whose tests were not updated. Found during the 92.3 wave-2 regression check on 2026-12-17.

1. `legendary_dispatch::tests::legendary_dispatch_the_mirror_is_fed_by_the_shells_real_sidecar_sink_and_the_ready_line_resends` (legendary_dispatch.rs:2042). It looks for `.with_ui(Arc::clone(&ui))` in `engine_dispatch.rs`, which `275bfc4166` (97.3-16) removed.
2. `steambridge_dispatch::tests::steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload` (:4548). `6d0795de6b` (97.3-11) dropped `facts` from `SteambridgeBottleStopArgs`. The test still sends it, so the call answers `bad-args` where the test expects `not-ready`.
3. `steambridge_dispatch::tests::steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops` (:2898). `steambridge_bridge_bottle_settings` (`73459a6cc1`) and `steambridge_dialog_displayed` (`907b58b063`) are in the contract but missing from the crate's `OPS` list.

## Solution

For each one, decide whether the test or the code is wrong, then fix it. For item 1, check that the UI wiring the test guarded still exists in another form. For item 3, add the channels to `OPS` if the crate really serves them.

## Also seen (Phase 93, wave 2 gate, 2026-12-17)

A fourth shell bin test is red on main: `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (steamlaunch_dispatch.rs:2721, `gamelibDelete` false where the test expects true). Plan 93-08 saw the same four fail on `fbd06dfdc0`. Cause not investigated.

## Resolution (2026-12-23)

The three reds are gone with the code they tested: the first went with the Node process in `f497e6691c` (98.5-01), the second
with its channel in `120f3b2282` (97.3), the third with the wire in `10926c4a6d` (98.5-10). The fourth, the Steam delete-route
test, was given its own Steam library by `b8a6dca2f5` (2026-12-19); it passes when run alone on macOS
(`steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`), and was not run on Linux.
