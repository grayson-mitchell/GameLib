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

## Resolution 2026-12-21: fixed in 90.5-06

Still real at the start of the plan (the Detached arm answered its default output before any spawn result, and `open_in_background` only warned on stderr). The production Detached arm now waits `DETACHED_START_WAIT` (2 s) for the spawn result: a spawn error answers the spawn-failed shape, a non-zero exit answers its code, and a helper still running at the bound answers started. `open_in_background` answers a bool through `background_open_started`, and a failed open sends the done frame, answers false and starts no watch. Pinned by the `a_detached_helper_*` and `a_background_open_*` unit tests and the new case `launch--mac-native-rungameid-open-fails`.
