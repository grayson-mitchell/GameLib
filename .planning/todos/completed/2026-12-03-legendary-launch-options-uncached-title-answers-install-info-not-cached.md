---
created: 2026-12-03T03:28:39.000Z
title: "legendary_launch_options answers install-info-not-cached for a title with no cached install info, where the TS runs legendary info"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/library.rs (launch_options, reads only the cached install info)
  - src-tauri/crates/gamelib-legendary/src/lib.rs (the legendary_launch_options arm that answers the fixed install-info-not-cached error)
  - src/backend/storeManagers/legendary/library.ts:985-1010 (getLaunchOptions, awaits getInstallInfo)
severity: medium
platform: any
ready: code
---

## Problem

91-12 recorded this when it ported `getLaunchOptions`, and the 91-13, 91-14, 91-16, 91-17 and 91-18 SUMMARYs carried it as open. 91-VERIFICATION.md (caution a) asked for it to be handed to 91.1 planning, because until now it lived only in those SUMMARYs.

The TS `getLaunchOptions` (`library.ts:985-1010`) awaits `getInstallInfo`, which runs `legendary info <app> --json` when the install-info cache misses. The Rust `launch_options` (`library.rs`) reads only the cached install info, and the `legendary_launch_options` arm in `lib.rs` answers `legendary_launch_options:install-info-not-cached` for an uncached title. 91-13 added `get_install_info` (the runner path) but did not wire it here, because doing so changes a case that golden_library pins and was outside that plan's files.

Today the op is in `CLI_ONLY_OPS`, so the app does not reach it and nothing live breaks. But if 91.1 cuts the `getLaunchOptions` channel over to Rust (D-22) without this fix, launch options break for every title whose install info is not cached.

## Solution

In the 91.1 plan that ports the launch flow, call 91-13's `get_install_info` on a cache miss, as the TS does. Re-record or amend the golden_library case in the same step, adding a named `deltas.json` entry only if the behaviour differs from the TS. Then close this todo.

## Resolution

Fixed in Rust by 91.1-13, commit bc7e3f95b. `legendary_launch_options` is async and takes the runner host; a cache miss runs `getInstallInfo` (`legendary info`) as the TS does, and the fixed `install-info-not-cached` answer is gone. Pinned by `library_runner--getlaunchoptions--uncached-runs-info` in `golden_library_runner.rs` (no delta needed: the answer equals the TS's). The op now takes `[{ appName }, host]`, so the shell's host-append list must include `legendary_launch_options` when 91.1-16 routes it (the CLI's list already does). The TS is not fixed (it is deleted in 91.2), so the fix is live when 91.2 cuts the channel over.
