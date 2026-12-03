---
created: 2026-12-03T18:46:31.000Z
title: "A known-fix '32' seed writes over a Mach-O verdict that landed after the TS read the metadata"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src/backend/storeManagers/steam/macArchKnownFix.ts
found_by: 'quick 261204-9na planning'
---

## Problem

The TS computes `saysMac32` from its own metadata read: `knownFixSaysMac32` (`macArchKnownFix.ts`) returns false when
the entry is already `mac_arch_verified`. It then calls the seed op, and `seed_known_fix(app_id, true)` (`mac_arch.rs`,
the `says_mac32` branch) checks only whether the app is already seeded (`mac_arch: '32'` with
`mac_arch_source: 'known-fix'`), never `mac_arch_verified`. So a Mach-O verdict that lands between the TS read and the
op is overwritten with `mac_arch: '32'` and `mac_arch_source: 'known-fix'`, `mac_arch_verified: true` is kept, and
`'32'` is propagated to the library entry. The check gate then never asks again, because the arch reads as verified.

Quick 261204-9na closed the verdict-side race (`apply_mac_arch_verdict` refuses a verdict for a settled arch under
`Inner::mac_arch_op`), but the seed op does not take that lock and does not re-check.

## Fix

Refuse `says_mac32` in the Rust op when the metadata is verified, re-read under `mac_arch_op`, so the seed and a
verdict cannot interleave. Record a golden case first.
