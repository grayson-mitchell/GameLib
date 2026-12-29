---
created: 2026-12-25
title: The Scripts card is offered for a Steam game, but the after-exit script never runs
area: steam
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src/frontend/screens/Settings/components/AfterLaunchScriptPath.tsx
---

## Operator decision (2026-12-27)

Show the Scripts card, and run the scripts, when GameLib launches the Steam game itself (Launch without Steam, bridge). Hide the card when Steam is handed the launch. Decide by who launches, not by the OS. Saved paths are kept while the card is hidden. Goes with `2026-12-27-launch-without-steam-is-macos-only.md`.

## Problem

99-20 Sitting L, item 69, on 0.16.0 (Linux). ADOM (Steam, 333300) had "After exit" set and saved in its `GamesConfig` file.
GameLib saw the game start and end, but the script did not run and nothing was logged. The same script ran for a sideloaded entry.
`gamelib-steamlaunch` has no reference to the script settings; only the launch funnel (`gamelib-launch`) runs them. Seen on Linux;
the code is shared, so other systems are expected to behave the same (not checked). "Before launch" was not tested.

Related, same session: GameLib showed the old Steam play time after the game closed and the right one only after a manual Refresh.

## Next

Decide: run the scripts for games started through Steam (the watch knows when the game ends), or hide the card for them.

## Outcome (2026-12-29)

Fixed in quick 261229-txd (`8f84b6b666`) as decided. The scripts run for a bridged game and for a launch without Steam, and the card is hidden
when Steam is handed the launch. Covered by tests, not tried live. On Linux the card is hidden for ADOM until Launch without Steam works
there. The old play time has its own todo: `2026-12-29-steam-play-time-is-old-until-a-manual-refresh.md`.
