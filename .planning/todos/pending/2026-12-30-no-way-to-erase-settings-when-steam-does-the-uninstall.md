---
created: 2026-12-30
title: "Uninstalling through Steam's own window never offers to erase the game's GameLib settings"
area: steam
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
  - src/frontend/screens/Library/components/GameCard/index.tsx
  - src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts
---

## Problem

Seen in the live check of quick 261230-tdo, 2026-12-30, macOS, with "Delete Steam games directly in GameLib" off. Uninstall goes
straight to Steam's window: GameLib's box, and with it "Erase settings and remove log", is skipped on purpose (D-05), and both callers
send `uninstall(appName, runner, false, false)`. So the settings always stay. Machinarium (40700) was uninstalled this way at 12:33:09
and its `GamesConfig/40700.json` was still there. The user is not told and cannot choose.

The cleanup built in `fbd4a1fe7e` works where the box is shown: Conquest of Elysium 3 (211900), removed by Steam through UninstallApp
with the setting on, lost its settings file once the game was gone. From this route it is never asked for.

## Decided 2026-12-30

Show GameLib's box first, with the settings tick, then hand over to Steam. The extra confirmation is accepted.
