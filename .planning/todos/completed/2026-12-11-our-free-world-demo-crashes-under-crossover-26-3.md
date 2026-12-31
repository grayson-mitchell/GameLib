---
created: 2026-12-11T08:31:00.000Z
title: "Our Free World Demo (the Epic capture title N1) crashes before its title screen under CrossOver 26.3"
area: legendary
files:
  - .planning/phases/91-epic-legendary-runner/91-HUMAN-UAT.md (named input N1, item 3)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/CAPTURE_TITLE.json (the capture title)
severity: minor
platform: macos
ready: live-gate
---

## Problem

Seen in the 91.2-26 gate's item 3 re-run (signed v0.15.5, launch 4, 2026-12-11), the first time N1 Our Free World Demo
(`a65a0afe57db4cd1ae1d3f38e5c536a2`, a Windows Godot build) was ever launched in GameLib. Both launches, after Verify and after
Move, ran GameLib's whole launch path (`engine=crossover build=26.3.0.39832 reason=cx-healthy`, legendary launch, the game's
`winewrapper.exe` and `Our Free World Demo.exe` processes) and the game printed `Godot Engine v4.7.1.stable…`, then
`wine: Unhandled page fault on read access to 0000000000000000 … starting debugger...`. The operator saw a fatal error and no
title screen, and GameLib found no window to raise. The crash is inside the game, after its engine started, and identical in
both launches, so it is a title-compatibility matter, not a GameLib port defect.

## What to decide

1. A per-game compatibility note: does the demo run under Wine-Staging (the pinned fallback engine), or with a Godot renderer
   flag (for example `--rendering-driver opengl3` or a d3d12/vulkan choice) as launch options? Record the outcome per the
   "test every Windows game" rule (verified, or a known fix or debug path).
2. Whether N1 stays a sound capture title for gates that score a launch. It installs, verifies, moves and imports well, but a
   launch check on it can only prove the launch path, never a running game. A later gate that needs a running Windows Epic
   title should name one that reaches its title screen, or the native N2.

## Resolved 2026-12-30: known fix, live check passed (operator, macOS)

1. Godot's OpenGL startup crashes in CrossOver's nvapi64. A bundled Epic known fix now disables nvapi64 for this exe only, and a
   launch through GameLib reaches the welcome screen on CrossOver 26.3. Wine-Staging was not needed and not tried. Record:
   `.planning/debug/resolved/our-free-world-demo-crashes.md`.
2. N1 stays a sound capture title, and with this fix a launch check on it can prove a running game on macOS.
