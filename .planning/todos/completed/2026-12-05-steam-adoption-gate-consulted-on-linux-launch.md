---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch consults the Mac Steam adoption gate on the Linux launch path"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (launch_route)
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (play_gate)
severity: minor
platform: any
ready: human
---

## Problem

The adoption gate exists for Mac Steam, but the Linux launch path calls it too; whatever it does off Mac happens inside it. 90.2-02 quirk 4 is the same on the full Play path for Windows and Linux. The Rust port keeps it (D-18).

Source: 90.2-01 quirk 8; case `route--launch-native-off-mac`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

**Merged 2026-12-06:** this todo also covers the full Play path on Windows (route quirk 8 extended; the todo `launch-adoption-gate-consulted-on-windows-and-linux` is closed into this one). One fix: gate the adoption check on macOS in the Play op.

## Fix

Skip the adoption gate off macOS in the Play op, and re-record the off-Mac launch cases (this one, `launch--windows-native-launch-dialog`, `launch--linux-native-rungameid`).

## Re-check 2026-12-08 (90.4-04): not in this phase

Not redundant. `adoption_tail` writes records on every OS and the gate acts on them (case `adoption--play-linux-restart-launched` restarts Steam on Linux for a record), so skipping the gate off macOS is a behaviour change. With no record the gate is one in-memory store read. Left pending as a decision: ready is now human.

## Resolution 2026-12-21: closed in 90.5-05, no code (D-01)

Decided 2026-12-21 (90.5 D-01): the pending-adoption record and restart-on-Play stay on macOS, Windows and Linux. Re-checked in 90.5-05: `adoption_tail` still writes records on every OS and the gate acts on them (`adoption--play-linux-restart-launched`); with no record the gate is one in-memory read.
