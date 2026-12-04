---
created: 2026-12-04T18:30:00.000Z
title: "The native getSteamOptInDlc reads a second copy of the bottle-eligibility verdict until 90.2 ports the real one"
area: steam
files:
  - src-tauri/src/steaminstall_dispatch.rs (is_native_from_metadata, registered_copy_is_native)
  - src/backend/storeManagers/steam/gameEligibility.ts (isBottleEligible, isBottleEligibleFromPlatforms, isForcedWindowsViaBottle)
severity: minor
platform: any
ready: code
---

## Problem

`getSteamOptInDlc` went native in 90.1-20. For a Steam-registered copy, the TS `resolveCopy` picked the depot OS from
`game.isNative()`, which is `!isBottleEligible(game)` (`gameEligibility.ts`). That verdict is TypeScript and is ported
in 90.2. The plan treated the opt-in read as having no TS-only input, but this one exists.

Passing nothing (`isNative` absent, read as native) would have answered the host depot OS for two kinds of registered
copy where the TS answered `windows`:

- a confirmed 32-bit Mac build (`mac_arch: '32'`);
- a forced-Windows install committed to the Steam bottle (`forcedWindowsViaBottle: true`).

So the shell reads the same three facts from the steamlib owner's `steam_metadata` entry (`is_native_from_metadata`,
which `steaminstall_dispatch_registered_copy_is_native_follows_the_bottle_eligibility_verdict` tests). Until 90.2 there
are two copies of the rule: TS `isBottleEligible` and this Rust read. If one changes and the other does not, the
opt-in DLC list for a registered copy shows the wrong OS's depots.

## Fix

When 90.2 ports the bottle-eligibility verdict to Rust, make `registered_copy_is_native` call that port and delete
`is_native_from_metadata` and its test. Until then, a change to `isBottleEligible` must also change this function.

## Resolution (90.2-15, 2026-12-05)

Resolved by plan 90.2-15: `is_native_from_metadata` is deleted and `registered_copy_is_native` calls
`gamelib_steamlaunch::route::is_native`, the single Rust copy of the bottle-eligibility rule. Its test cases moved to
route.rs (`route_is_native_follows_the_bottle_eligibility_verdict`). The TS copy (`isBottleEligible`) retires in 90.2-25.
