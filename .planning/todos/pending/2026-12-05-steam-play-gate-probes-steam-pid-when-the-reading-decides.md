---
created: 2026-12-05T12:00:00.000Z
title: "Steam Play gate probes the Steam pid even when the adoption reading already decides"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (play_gate)
severity: minor
platform: any
ready: code
---

## Problem

The `pgrep` spawn is in every gated Play, and a malformed reading is treated like a rejected one. The Rust keeps both (D-18).

Source: 90.2-04 quirk 10; case `adoption--play-read-fails-steam-rewrote-acf-clears`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Probe only when the reading leaves the decision open, and tell a malformed reading apart in the log; re-record the case.
