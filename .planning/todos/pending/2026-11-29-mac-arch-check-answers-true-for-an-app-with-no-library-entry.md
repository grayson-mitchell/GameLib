---
created: 2026-11-29T18:00:00.000Z
title: "An install event for an app with no library entry changes nothing and still answers that a Mach-O check is needed"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/src/mac_arch.rs
found_by: '89-01 recorded it (`poll_events--installed-native-no-entry`); 89-21 filed it.'
---

## Problem

`installed` for a native app the library does not hold writes nothing but the ack still carries `macArchCheck: true`, so the poll may run a Mach-O probe for an app the owner cannot record a verdict on.

## Copied, not fixed (D-20)

`impl StateSink for Owner` computes `mac_arch_check` from `mac_arch_check_needed` after the install op, whether or not the entry exists.

## Fix

Answer `false` when the install op found no entry. Record a golden case first.
