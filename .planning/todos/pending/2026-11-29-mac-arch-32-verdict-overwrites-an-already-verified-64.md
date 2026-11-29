---
created: 2026-11-29T18:00:00.000Z
title: "A 32 Mach-O verdict overwrites an entry already verified as 64 because the handler does not re-run the check-needed gate"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
found_by: '89-01 recorded it (`poll_events--macArchVerdict-32-already-verified`); 89-21 filed it.'
---

## Problem

The poll's `macArchVerdict` event applies its verdict without asking `macArchCheckNeeded` again, so a `32` verdict for an entry whose `steam_metadata` already says `mac_arch: '64'` and `mac_arch_verified: true` replaces it. Only a race between two probes reaches this, because the check-needed gate runs before the probe starts.

## Copied, not fixed (D-20)

`Owner::apply_mac_arch_verdict` applies the verdict unconditionally, as the golden records.

## Fix

Re-evaluate `mac_arch_check_needed` inside the verdict op (under the same lock) and refuse a verdict for a verified entry. Record a golden case first.
