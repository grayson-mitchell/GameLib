---
created: 2026-12-13T12:00:00.000Z
title: "ProdSettingsSource::global_settings reads config.json defaultSettings, not the TS merged getSettings()"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/head/prod.rs (ProdSettingsSource::global_settings, :751-770)
  - src-tauri/crates/gamelib-engine/src/config.rs (global_settings)
severity: medium
platform: any
ready: live-gate
---

## Problem

The head composes a bridge bottle's settings from `global_settings()`. The production fill reads `config.json`'s
`defaultSettings` over the default wine (`gamelib_engine::config::global_settings`), while the TypeScript head read the
merged `getSettings()` (defaults, then the user's global settings, then whatever else the TS layers on). Any setting the
merge adds on top of `defaultSettings` is absent from a Rust-composed launch. The replay goldens cannot see this: their
global settings are the recording's `fallbackSettings`. Found by 97-09 and 97-10; dark until 97.3.

## Fix

97.3's live gate must compare a real profile's composed bridge settings, Rust against the TypeScript, before the cutover
flips Play, and make `global_settings` read the same merge if they differ.

## Closed

Closed by 97.3-03: `ProdSettingsSource::global_settings` reads `global_settings_merged`. The live comparison against the operator's real profile is UAT item 9 (97.3-20), run with the two report tests of 97.3-03.
