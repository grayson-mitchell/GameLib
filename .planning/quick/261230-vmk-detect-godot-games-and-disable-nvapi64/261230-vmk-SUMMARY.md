---
phase: quick-261230-vmk
plan: 01
subsystem: known fixes
tags: [godot, crossover, nvapi]
requires: []
provides:
  - "gamelib_knownfix::godot: whether a launch's exe needs nvapi64 disabled, and the non-Steam writer"
affects: [Play on Epic, GOG, Amazon, sideload and Steam bridge games under CrossOver]
requirements: [QUICK-261230-vmk]
completed: 2026-12-30
status: complete
---

# Quick 261230-vmk: Godot games get nvapi64 disabled under CrossOver Summary

Worked inline from the todo, without a separate PLAN. Before a CrossOver launch GameLib scans the program it is about to start,
and disables nvapi64 for that exe when it is a Godot game.

## Decisions

- Signal: `Godot Engine` and `nvapi_QueryInterface`, both in the first 512 MiB. Of 887 Windows programs on the operator's Mac
  only the demo held both; ten others held the second alone.
- Every Godot exe gets it, whatever its renderer: the renderer cannot be read from outside, and a Vulkan or D3D12 game does not
  run the code that needs the DLL (from the Godot source as remembered and the one Vulkan arm, not measured further).
- CrossOver only. Wine-Staging was not measured.
- A value already in `user.reg` (for the exe or for every program) and the game's own profile win. A bottle that has a value is
  not scanned; other answers are kept in memory by path, size and modified time.
- The hook sits in each runner right before the run, where the program is final (alternative exe, `targetExe`, known fix, GOG play
  task, Amazon `fuel.json`), so no step interface and no recorded golden changed.

## Measured

Debug build: 0.39 s for the demo (206 MB), 0.60 s for Squirrel with a Gun (122 MB, Unreal, no match), under 0.1 ms on a repeat.

## Tests

knownfix, legendary, gog, nile, sideload and steambridge: 3457 passed, 0 failed. Clippy clean, fmt clean, the shell checks.
`lintTranslations.test.ts` fails 2 tests here and on `main` alike.

## Live

Our Free World Demo passed on 2026-12-30 22:17 (operator, macOS, dev build), with its per-title profile deleted and its bottle's
override cleared first.

## Owed

- Overlooting 3410180, not installed on this Mac. Its `BRIDGE_BOTTLE_DLL_OVERRIDES` entry stays until that passes; the todo is
  narrowed to this.
