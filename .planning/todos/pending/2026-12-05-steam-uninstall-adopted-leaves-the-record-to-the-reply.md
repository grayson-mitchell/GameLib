---
created: 2026-12-05T12:00:00.000Z
title: "Steam uninstall of an adopted game clears the pending record only because the reply asks"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (uninstall_native)
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
severity: minor
platform: any
ready: human
---

## Problem

When the reading says adopted, the uninstall delegates and clears the record only because the reply carries `clearPendingAdoption: true`; an adopted record with any other reply survives the uninstall. The Rust keeps it (D-18).

Source: 90.2-04 quirk 11; case `adoption--uninstall-adopted-delegates`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether an adopted reading should clear the record itself; if so, change and re-record the case.
