---
created: 2026-12-05T12:00:00.000Z
title: "Steam Restart now at the 1026 waiting edge sends no status frames"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the waiting-edge restart)
severity: minor
platform: any
ready: human
status: "FOLDED 2026-12-06 into item 12 of 81-HUMAN-UAT.md (the 1026 waiting edge, blocked). The silent card is observed there; no code change until it is seen."
---

## Problem

The emits are suppressed by design (the install poll owns the status), so the card shows nothing while Steam restarts at the edge. Phase 81's 1026 waiting-edge UAT item is still deferred. The Rust keeps it (D-18).

Source: 90.2-04 quirk 13; cases `adoption--restart-waiting-edge-*`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide in the 1026 UAT whether the edge needs a status of its own.
