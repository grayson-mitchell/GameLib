---
created: 2026-12-05T12:00:00.000Z
title: "Steam pending-adoption: a malformed stored record reads not pending but is never cleared"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the status read)
severity: minor
platform: any
ready: code
---

## Problem

A malformed record reads "not pending" and stays in the store for every later read. The Rust keeps it (D-18).

Source: 90.2-04 quirk 5; case `adoption--status-malformed-record`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Clear a record that fails to parse when it is read (it can never become valid), and re-record the case.

## Resolution 2026-12-21: fixed in 90.5-05

`read_pending` now clears a stored value that does not parse on its first read (info log naming the app id); `adoption--status-malformed-record` re-recorded (D-04) with its delta line.
