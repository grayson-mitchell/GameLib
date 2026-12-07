---
created: 2026-12-05T12:00:00.000Z
title: "Steam Play signed out of Mac Steam sends done with no steam-starting before it"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (play_gate)
severity: minor
platform: any
ready: code
---

## Problem

A signed-out Play opens Steam and sends `done` with no `steam-starting` first, so the card jumps straight to idle. The Rust keeps it (D-18).

Source: 90.2-04 quirk 9; case `adoption--play-signed-out-opens-steam`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Send `steam-starting` before the open, as the restart path does; re-record the case.
