---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch notifies every joining press, not once per flight"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the joiner notification)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-06 as accepted. A notice per extra press is reasonable feedback; the only cost is a few toasts when the button is mashed."
---

## Problem

Three presses produce two `notification_show` calls; two presses during a restart are both notified and their re-entry after the restart is silent. The Rust Play op keeps it (D-18).

Source: 90.2-02 quirk 2; cases `launch--three-presses-one-launch`, `launch--restart-flight-two-presses-launch-once`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether one "already launching" notice per flight is wanted; if so, track it on the flight and re-record both cases.
