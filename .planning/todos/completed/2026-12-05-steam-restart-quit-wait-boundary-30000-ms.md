---
created: 2026-12-05T12:00:00.000Z
title: "Steam Restart now quit-wait boundary: Steam gone at 30000 ms relaunches, at 30001 ms times out"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the quit wait)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-05. Ruling: the inclusive boundary is intended; nothing to change."
---

## Problem

The probe after the sleep that reaches 30 000 ms still runs, so the bound is inclusive. Recorded as a fact; the Rust races the same wait against the shutdown token (D-18).

Source: 90.2-04 quirk 3 (a fact, not a defect); cases `adoption--restart-quit-wait-29999-relaunches`, `-30000-relaunches`, `-30001-times-out`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Nothing is broken. Decide whether the boundary is the intended one; if not, move it in Rust and re-record the boundary cases. If it is, close this todo with that ruling.
