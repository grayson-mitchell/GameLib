---
created: 2026-12-03T22:00:00.000Z
title: "Steam DRM-mode relaunch in one boot: the runner-change gate before endBottleSession may skip the wineserver stop (same shape as the Gothic Remake relaunch bug)"
area: steam
files:
  - src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts (the `getRunner(appId)?.runner.runnerDir !== runner.runnerDir` gate, ~line 470, around endBottleSession)
  - src/backend/storeManagers/steam/gameBridgeLaunch.ts (the DRM branch runs prepareDrmBottleForCrossover, not selectLaunchEngine)
  - src/backend/storeManagers/steam/gameLaunchOverlay.ts (prepareTcpOverlay: the fixed non-DRM site, for comparison)
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts (the silent 'launcher exited before any game process matched' stop, ~line 620)
severity: medium
platform: macos
ready: live-gate
---

## Problem

Debug session `gothic-remake-relaunch-after-qu` (fix `a947febd2`) found that on the non-DRM Steam bridge path a
relaunch after an in-game Quit failed silently until GameLib restarted. The engine pre-flight's stock
`wine --demo-status` probe boots the bottle's wineserver without the launch's sync env; a game client started with
WINEMSYNC=1 (the macOS default) that meets that server exits 1 at once. `prepareTcpOverlay` stopped that server only
when the overlay runner changed, which is true for launch 1 of a boot and false afterwards (the registry entry outlives
the game). The fix stops the stock wineserver on every CrossOver launch there.

Three related gaps were left alone on purpose. None is reproduced.

### 1. DRM-mode relaunch (the one this todo is named for)

`drmLaunchSetup.ts` has the same shape: `endBottleSession(...)` runs only inside
`if (getRunner(appId)?.runner.runnerDir !== runner.runnerDir)`, and `registerRunner` sits inside the same branch. After
the first DRM launch of a boot the registered runner matches, so the stop is skipped on a relaunch. Whether that bites
depends on whether anything boots a non-msync wineserver in the DRM bottle before the client spawns. The DRM branch of
`gameBridgeLaunch.ts` does not call `selectLaunchEngine`; it runs its own CrossOver check
(`prepareDrmBottleForCrossover`), and I did not read whether that boots a stock wineserver. The 56-01 note in the code
says the stop exists so a stock wineserver does not meet the first clone launch (D-11), which is a runner-change
reason, not the probe reason.

Check first: launch a DRM-mode title, quit it in-game, press Play again in the same boot, and look in
`~/Library/Logs/GameLib/gamelib.log` for the `endPerGameBridgeBottleSessionWith: wineserver -k` line (or the DRM
equivalent) before the second launch's wine spawn, and for `launcher exited before any game process matched`. If the
relaunch works, close this item and record why; if it fails, the fix is the same as `a947febd2`: stop the stock
wineserver unconditionally, keep the previous-runner stop conditional.

### 2. Built-in-engine (fallback) launches after a probe

The fix skips the stop when the selection is a fallback (Wine-Staging) engine, and a unit test pins that no CrossOver
session end happens there. The probe still runs first, so its CrossOver wineserver lingers about 3 s while a Staging
client starts. Not checked whether a Staging client is hurt by that (a different wine build normally refuses a foreign
wineserver rather than joining it). Needs one live relaunch on a Staging-engine title.

### 3. The failure is silent to the user

When the game's client exits before any process matches, `bottleProcessMonitor` logs one info line, sends the terminal
`done`, and the Play button flips Launching -> Play with no message. The operator had no way to tell this from "nothing
happened" and found the cause only from the logs. A notification such as "<game> exited before it started; see the
log" would have made this a one-minute report. Before adding it, check which legitimate paths also take this branch
(a launcher that hands off and exits) so it does not fire on a healthy launch. Code-ready on its own, any platform.
