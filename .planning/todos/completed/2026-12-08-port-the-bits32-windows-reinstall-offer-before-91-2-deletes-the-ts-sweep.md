---
created: 2026-12-08T00:00:00.000Z
title: "Port the Mac arch 32-bit 'install the Windows version' offer to Rust before 91.2 deletes the TS sweep"
area: legendary
files:
  - src/backend/macArch/recovery.ts (offerWindowsReinstall, scheduleMacArchSweep)
  - src-tauri/crates/gamelib-legendary/src/library.rs (init_and_sweep returns the applied verdicts)
  - src-tauri/src/legendary_dispatch.rs (boot drops those verdicts)
severity: medium
platform: macos
ready: code
---

## Problem

91.1-14 ported `applyLegendaryMacArch` and the sweep to Rust, but not the `Bits32` offer (`offerWindowsReinstall`). 91.1-15's boot drops the verdicts `init_and_sweep` returns. Today the TS sweep still runs and still makes the offer. Once 91.2 deletes the TS library, a 32-bit Mac-native Epic game will no longer be offered its Windows version.

## Solution

In 91.2, before the TS sweep is deleted, act on the `Bits32` verdicts from the Rust boot sweep (or the `legendary_apply_mac_arch` op) and make the same offer. Also delete `installedJsonWatcher.ts` in 91.2 (91.1-15's Rust watcher replaces it; until then a change may refresh twice).

Also for the 91.2 cut-over (from 91.1-18): Rust uninstall now resolves and refreshes for a never-loaded title where the TS caller rejected, so the TS caller's post-steps (shortcut removal, `uninstall-post-steps-run-in-ts`) must run for that case too.

## Resolution

Closed by 91.2-08, Task 1 commit `4407baad6`. `apply_mac_arch` in `gamelib-legendary` (the Rust boot sweep and the `legendary_apply_mac_arch` op both go through it) sends one shell-only `legendaryMacArchVerdict` frame when a title settles on a 32-bit verdict it did not already carry. The sidecar's `registerLegendaryMacArchVerdictListener` queues `offerWindowsReinstall(deps, 'legendary', appName, title)` on the shared Mac arch prompt chain. A 64-bit or inconclusive answer, and a title whose 32-bit verdict was already recorded, send no frame.

The TS sweep in `legendary/library.ts` becomes unreachable in 91.2-11 and is deleted in 91.2-14. Until then a 32-bit title can be offered twice in one boot, accepted for the window because no release is built in between. The other two items this todo listed travel with their own plans: the Rust watcher replacing `installedJsonWatcher.ts` (switched off in the stub wave, deleted with the TS sweep), and the stub's `uninstall` keeping the TS post-steps for a never-loaded title (delta key `uninstall-post-steps-run-in-ts`).
