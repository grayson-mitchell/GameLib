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
