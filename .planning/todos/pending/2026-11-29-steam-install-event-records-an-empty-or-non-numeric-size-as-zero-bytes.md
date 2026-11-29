---
created: 2026-11-29T18:00:00.000Z
title: "An install event with an empty or non-numeric SizeOnDisk records the install size as 0 B, the same as a real empty install"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
found_by: '89-01 recorded it (`poll_events--edge-02-installed-4200-char-path-empty-size-null-buildid`, `edge-03-installed-non-numeric-size-64-char-buildid`); 89-21 filed it.'
---

## Problem

The poll handler coerces an empty or non-numeric `SizeOnDisk` to a size of `0 B`, which is indistinguishable from a real empty install. The Refresh-side diff (`refreshInstallState`) throws on the same input instead (a separate todo) and the uninstall tick does nothing, so three sites disagree about one manifest value.

## Copied, not fixed (D-20)

The owner copies the coercion for the install event; the reconcile coerces too (delta `reconcile-coerces-a-non-numeric-size`).

## Fix

Decide one rule for an unreadable size (an absent `install_size`, or a marker) and apply it at all three sites, with one golden each.
