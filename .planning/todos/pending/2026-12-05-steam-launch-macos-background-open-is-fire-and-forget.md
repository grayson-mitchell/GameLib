---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch on macOS answers true whatever the background open does"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the steam://rungameid open)
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs (the open -g Helper spawn)
severity: minor
platform: any
ready: code
---

## Problem

The TS `openDetached` returned nothing, so the launch answered `true` whatever the spawn did; a spawn error was only logged. The Rust `open -g` Helper spawn keeps the answer (D-18).

Source: 90.2-02 quirk 5; the `launch--mac-native-rungameid*` cases. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Answer false (or an error the renderer shows) when the `open -g` spawn itself fails, and add a golden case for it.
