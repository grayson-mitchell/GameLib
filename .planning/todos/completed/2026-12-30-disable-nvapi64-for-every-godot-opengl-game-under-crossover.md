---
created: 2026-12-30T08:40:00.000Z
title: "Overlooting 3410180: check the Godot nvapi64 default live, then remove its per-title override"
area: launch
files:
  - src-tauri/crates/gamelib-knownfix/src/godot.rs
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
severity: minor
platform: macos
ready: live-gate
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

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

## Status 2026-12-30: detection shipped, one check left

Built in quick 261230-vmk (`gamelib_knownfix::godot`), on all five launch paths. Our Free World Demo passed live with its per-title
profile deleted and its override cleared (22:17, operator, macOS): GameLib logged the detection, wrote the override and raised the
window. Every Godot exe gets the override whatever its renderer; CrossOver only.

Left, and it needs Overlooting installed (it is not on this Mac):

1. Install and launch Overlooting from GameLib. `gamelib.log` must hold `Steam 3410180: Godot game under CrossOver, disabling
   nvapi64 for its exe`, and the game must start.
2. Then delete `BRIDGE_BOTTLE_DLL_OVERRIDES`, `apply_dll_overrides` and their recorded cases, and launch it once more with the
   override cleared from its bottle.
