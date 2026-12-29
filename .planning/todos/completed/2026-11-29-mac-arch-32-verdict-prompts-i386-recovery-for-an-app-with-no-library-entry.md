---
created: 2026-11-29T18:00:00.000Z
title: "A 32-bit Mac arch verdict raises the i386 recovery prompt and the known-fix report for an app with no library entry"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/src/steamlib_dispatch.rs
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
found_by: '89-01 (`poll_events--macArchVerdict-32-no-library-entry`, `edge-10-macArchVerdict-32`) and 89-06 (`mac_arch--verdict-32-absent-library-entry`) recorded it; 89-21 filed it.'
resolved: 2026-12-29
resolution: "Quick 261229-c3h. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

A `32` Mach-O verdict starts `promptI386Recovery` and sends the known-fix `add` report whether or not the library holds the app, or the app is installed. The prompt is not gated on an install, so an app the library does not hold (a race with a Refresh, or an uninstall that landed first) can raise a reinstall dialog for a game that is not there.

## Copied, not fixed (D-20)

`Owner::apply_mac_arch_verdict` does the same: the library push is skipped and logged once per app, and the known-fix report and the `steamMacArchVerdict` frame still go out. The prompt itself is TS (`macArch.ts`, D-04) and stays until Phase 90.

## Fix

Gate the prompt in the listener or the owner on the app being a held, installed entry; do the same for the known-fix `add`. Needs a golden case that asserts no frame for an absent entry.

## Checked (2026-12-24): partly fixed, no longer blocked

Quick 261204-5kw stopped the usual cause: an `installed` event for an app with no library entry asks for no Mach-O check. The race is
still there. `Owner::apply_mac_arch_verdict` sends the known-fix report and the frame when the entry left between the check and the
verdict, and `offer_32_bit` (`steamlib_dispatch.rs`) offers on the frame without looking at the library. Gate both on a held,
installed entry. The prompt is Rust now, so Phase 90 no longer holds this.
