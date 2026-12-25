---
created: 2026-12-25
title: The Scripts card is offered for a Steam game, but the after-exit script never runs
area: steam
severity: medium
platform: any
ready: human
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src/frontend/screens/Settings/components/AfterLaunchScriptPath.tsx
---

## Problem

99-20 Sitting L, item 69, on 0.16.0 (Linux). ADOM (Steam, 333300) had "After exit" set and saved in its `GamesConfig` file.
GameLib saw the game start and end, but the script did not run and nothing was logged. The same script ran for a sideloaded entry.
`gamelib-steamlaunch` has no reference to the script settings; only the launch funnel (`gamelib-launch`) runs them. Seen on Linux;
the code is shared, so other systems are expected to behave the same (not checked). "Before launch" was not tested.

Related, same session: GameLib showed the old Steam play time after the game closed and the right one only after a manual Refresh.

## Next

Decide: run the scripts for games started through Steam (the watch knows when the game ends), or hide the card for them.
