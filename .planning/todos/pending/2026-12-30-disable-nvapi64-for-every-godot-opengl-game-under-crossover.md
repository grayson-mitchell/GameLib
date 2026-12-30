---
created: 2026-12-30T08:40:00.000Z
title: Detect Godot games and disable nvapi64 for them under CrossOver, instead of one known fix per title
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/prepare/wine_finish.rs
  - src-tauri/crates/gamelib-knownfix/src/registry.rs
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
  - public/fixes/a65a0afe57db4cd1ae1d3f38e5c536a2-epic.profile.json
severity: medium
platform: macos
ready: live-gate
---

## Problem

A Godot 4 game that starts with the OpenGL (Compatibility) renderer crashes in CrossOver's nvapi64 before its window opens: a jump
to address 0 right after the `Godot Engine v4...` line. Two titles so far, each fixed by hand with the same per-exe
`AppDefaults\<exe>\DllOverrides` nvapi64="" override:

- Overlooting 3410180, Steam bridge (`BRIDGE_BOTTLE_DLL_OVERRIDES`, 53-19)
- Our Free World Demo, Epic (bundled known fix, `.planning/debug/resolved/our-free-world-demo-crashes.md`)

Other such games probably crash the same way until someone adds a fix for each. That is an inference from two titles.

## Proposed change

Before a CrossOver launch, detect a Godot exe and write the same per-exe override, on both the Steam bridge and the shared Wine
launch path (Epic, GOG, Amazon, sideload). The precedent is the bridge's GameMaker default (`detect_gamemaker_d3d11_runner`).

- Signal: the demo's exe holds the strings `Godot Engine` and `nvapi_QueryInterface`. Check them against Overlooting and against
  non-Godot games. The second string alone is not Godot-specific.
- Bound the exe scan as the GameMaker probe does (chunked, size cap), and do not repeat it on every launch.
- A known fix or a user's own nvapi64 override wins over the default.
- Godot games on Vulkan or D3D12 do not appear to need it (the demo did not crash with Vulkan). Decide whether to override them
  too; the renderer may not be readable from outside the game.
- Wine-Staging, the fallback engine, was not tested. Decide whether the default is CrossOver only.

Once it works, remove the two per-title entries.

## Done when

With both per-title entries removed and the override cleared from each bottle, Our Free World Demo reaches its welcome screen and
Overlooting still starts, both launched from GameLib. A non-Godot game's bottle gets no override.
