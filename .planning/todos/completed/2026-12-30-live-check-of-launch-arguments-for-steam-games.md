---
created: 2026-12-30
title: "Live check of the per-game launch arguments for Steam games"
area: steamlaunch
severity: medium
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/user_args.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261230-vqa sends the per-game launch arguments to Steam games on every route. It was tested with stand-ins only. How the Steam
app treats `steam://run/<id>//<args>/` is assumed, not observed: that it passes the arguments on, and that it may ask the user first.

## Checks

Restart `pnpm tauri:dev` first. Use a game that shows an argument's effect, such as `-windowed`.

1. macOS, a Mac game through the Steam app. Expect: Steam comes to the front; note whether it asks to allow the arguments and whether
   it asks every time. After allowing, the game starts with them and GameLib shows Playing.
2. The same, but wait more than 90 s before allowing, then once more and refuse. Note what GameLib shows; its watch gives up at 90 s.
3. An argument with a space in quotes, through the Steam app. Expect: it arrives as one word.
4. Clear the field and press Play. Expect: as before, with Steam not brought to the front.
5. macOS, a bridged game, and any game with Launch without Steam on. Expect: the arguments take effect, with no question.
6. Type an unclosed quote and press Play. Expect: a notification, and the Play button comes back.
7. Windows and Linux, a game through the Steam app: as 1.
