---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct-launch verdict reads the ACF before it checks the host"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (direct_launch_verdict)
severity: minor
platform: any
ready: code
---

## Problem

A Linux host still sends `steampoll_acf_read_update` and then answers `host-unsupported`. A wasted read. The Rust keeps the order (D-18).

Source: 90.2-03 quirk 7 (kept by 90.2-12); case `dl--host-unsupported-linux`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Check the host first, and re-record the case.
