---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct-launch early-exit boundary: an exit at 14999 ms asks for Steam, 15000 ms does not"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (the early-exit check)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-05. Ruling: the inclusive boundary is intended; nothing to change."
---

## Problem

An exit at 14999 ms pushes `direct-launch-needs-steam`; exits at 15000 and 15001 ms do not. The notice comes after the `done` frame. Recorded as a fact; the Rust keeps it (D-18).

Source: 90.2-03 quirk 13 (a fact, not a defect); cases `dl--launch-exit-at-14999-ms-needs-steam-notice`, `-15000-ms-no-notice`, `-15001-ms-no-notice`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Nothing is broken. Decide whether the boundary is the intended one; if not, move it in Rust and re-record the boundary cases. If it is, close this todo with that ruling.
