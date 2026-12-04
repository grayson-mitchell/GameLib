---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch: a joiner adopts a non-restart value from the flight it joined and never launches"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the joiner's answer)
severity: minor
platform: any
ready: code
---

## Problem

If the flight a Play joined settles with a value other than the restart marker, that value becomes the Play's answer and its own launch never runs. Unreachable today (Restart Steam always settles `STEAM_RESTART_FLIGHT_VALUE`), but nothing pins it shut. The Rust keeps it (D-18).

Source: 90.2-02 quirk 3; case `launch--restart-flight-settles-a-boolean`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Make a joiner of a restart-tagged flight relaunch on any settle, or assert the value shape; re-record the case.
