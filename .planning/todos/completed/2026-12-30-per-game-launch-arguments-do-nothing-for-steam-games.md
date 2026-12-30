---
created: 2026-12-30
title: "The per-game launch arguments setting does nothing for Steam games"
area: steamlaunch
severity: medium
platform: any
ready: code
files:
  - src/frontend/screens/Settings/components/LauncherArgs.tsx
  - src-tauri/crates/gamelib-steambridge/src/head/known_fixes.rs
  - src-tauri/crates/gamelib-steambridge/src/head/run.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
---

## Problem

`launcherArgs` is stored per game and listed among the title's own keys (`bottled/facts.rs`), but no Steam launch route reads it.
What the user types has no effect. Found by reading the code on 2026-12-30 (quick 261230-dbx), not by a live run.

## Notes

- Bridge and "Launch without Steam" build their own command line, so the arguments can be appended there. Order today on the
  bridge: exe, Steam's arguments, known-fix arguments.
- A native launch goes through `steam://rungameid/{appId}`, which carries no arguments. Decide what the field does there, or hide
  it.

## Progress

2026-12-30, quick 261230-vqa (`f761092832`): fixed. The arguments come last on every Steam route: the bridge (normal, DRM mode and
without Steam), Launch without Steam on macOS, Windows and Linux, and bottled Steam. User decision for a launch through the Steam app:
send them in the link (`steam://run/<id>//<args>/`). Arguments that do not split refuse the Play with a notification. Not run live; see
`2026-12-30-live-check-of-launch-arguments-for-steam-games.md`.
