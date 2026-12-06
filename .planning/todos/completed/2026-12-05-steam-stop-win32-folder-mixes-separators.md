---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop and watch join the win32 install folder with a forward slash"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-steamlaunch/src/procscan.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
severity: minor
platform: any
ready: code
status: "CLOSED 2026-12-06 as accepted trivia: the logged win32 install folder mixes separators; Windows path APIs and the CIM match accept it. Reopen if it ever causes a real problem."
---

## Problem

On a posix host the TS `path.join` gave `C:\Steam/steamapps/common/Oracle Game` in the outcome and the log. The Rust joins with `/` on every platform to keep the replay host-independent (90.2-11); Windows path APIs and the separator-agnostic CIM match accept it, but the logged path is mixed (D-18).

Source: 90.2-03 quirk 5 (90.2-02's note too); the `stop--win32-*` cases. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Join with the platform separator on Windows (keeping the replay host-independent by normalising in the test), and re-record the win32 cases. Needs the Windows CI leg to prove.
