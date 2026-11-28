---
created: 2026-11-28T07:59:03.000Z
title: "The quit dialog could name the running game when exactly one is running"
area: ui
files:
  - src/backend/quitHandler.ts
  - src-tauri/crates/gamelib-launch/src/lib.rs
  - src-tauri/crates/gamelib-launch/src/game/registry.rs
  - src/backend/i18nFallback.ts
severity: minor
platform: any
ready: code
found_by: "Deferred from quick 261128-r53, 2026-11-28: naming the game was the source todo's Idea, not its Problem"
---

## Problem

The quit dialog now says `A game is running. Quitting GameLib closes it. Quit anyway?`, but not which game. With two or
more games running, "closes it" is singular. The source todo is
`.planning/todos/completed/2026-11-28-quit-dialog-says-pending-operations-not-that-a-game-is-running.md`.

## Idea

What planning found:

- The Rust registry answers only a boolean today (`launch_games_running`).
- `Registry::games()` in `gamelib-launch` already lists the runs as `{ runner, key, ... }`, and the key is the app name
  at every launch site. No op exposes that list yet, so it needs a bounded registry-read channel answering
  `[{ runner, key }]` only.
- The title comes from the library managers. The runner `wine` maps to `sideload`.
- `tOrFallback` does not interpolate today and is shared with `protocol.ts`, so a named sentence needs a values path
  with `escapeValue: false` (the dialog is native text).
- Two or more runs could read "Several games are running. Quitting GameLib closes them."

## Constraints to keep

- `isGameRunning` stays the only gate for opening the dialog.
- A failed or malformed list read falls back to the unnamed sentence and never hides the dialog.
- `cancelId: 0` stays, so No, Esc and a transport failure still kill nothing.
