---
created: 2026-12-03T22:00:00.000Z
title: "Steam bridge relaunch after a probe: all three gaps resolved 2026-12-06 (DRM-mode stop, built-in-engine fallback stop, silent fast exit notified)"
area: steam
status: "RESOLVED 2026-12-06. Item 1 fixed in b0f4e08ee (debug steam-drm-relaunch-same-boot), item 2 fixed in 7806116fd (debug steam-fallback-engine-relaunch), item 3 in quick 261206-cqj (ace985bfd, 75819723a)."
files:
  - src/backend/storeManagers/steam/bridge/overlay/launchOverlay.ts (prepareTcpOverlay, moved here from gameLaunchOverlay.ts by 90.2-16: the stock stop, now `probeStartedStockServer`; item 2, FIXED in 7806116fd; listed for reference only)
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts (the silent 'launcher exited before any game process matched' stop, ~line 620; item 3, RESOLVED in quick 261206-cqj; listed for reference only)
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts (item 3 fix: reportExitedBeforeStartIfDue, called from the monitor's onStopped; reference only)
  - src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts (item 1, FIXED in b0f4e08ee; listed for reference only)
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

Three related gaps were left alone on purpose. All three are resolved (2026-12-06): items 1 and 3 earlier that day, item 2
by debug session `steam-fallback-engine-relaunch`. Items 1 and 2 were reproduced or measured only partly (see each).

### 1. DRM-mode relaunch: RESOLVED 2026-12-06

Debug session `steam-drm-relaunch-same-boot` (`.planning/debug/resolved/steam-drm-relaunch-same-boot.md`), fix commit
`b0f4e08ee`. The suspicion held: `drmLaunchSetup.ts` ran `endBottleSession` and `registerRunner` only inside
`if (getRunner(appId)?.runner.runnerDir !== runner.runnerDir)`, and the DRM branch of `gameBridgeLaunch.ts` runs the same
Rust `wine --demo-status` probe on every launch (`preflightCrossover`), which boots the bottle's stock wineserver
without the launch's sync env. The registry entry outlives the game, so the stop ran only on launch 1 of a boot. The fix
stops the stock wineserver on every DRM launch (new `endStockBottleSession` dep, undefined bin dir) and keeps the
previous-runner stop conditional, as in `a947febd2`.

Live-confirmed 2026-12-06 on Grim Dawn (219990): the same-boot relaunch logged the stop line before `drm setup ready`,
matched `grim dawn.exe`, and never logged `launcher exited before any game process matched`. Caveat: there was no
pre-fix live repro, so that the relaunch failed before the fix rests on the code reading plus the Gothic Remake twin.

### 2. Built-in-engine (fallback) launches after a probe: RESOLVED 2026-12-06

Debug session `steam-fallback-engine-relaunch` (`.planning/debug/resolved/steam-fallback-engine-relaunch.md`), fix commit
`7806116fd`. The item as first written assumed an engine OVERRIDE to the built-in engine put the probe's CrossOver
wineserver in front of the Staging client. That is false: `decide_launch_engine` returns before any probe for a `pinned:`
or `wine-manager:` override, so there is no probe and no CrossOver server. The real case is an AUTOMATIC fallback, where the
pre-flight said `cx-expired`, `cx-broken` or `cx-inconclusive` and the engine is the built-in one because of that verdict.
There the stock `wine --demo-status` probe re-runs on every launch and boots the bottle's CrossOver wineserver, which lingers
about 3.2 s after the probe wrapper exits (about 1.2 s past GameLib's runner returning). The Staging client in the same
prefix then exits 1 within 0.05 s with `wine client error:0: version mismatch 1809/965` (CrossOver server 965, Staging 1809):
a different wine build DOES refuse a foreign server, and the refusal IS a fast exit, the "launcher exited before any game
process matched" shape. Launch 1 of a fallback is covered by the engine switch's `kill_previous` (marker crossover ->
pinned); a relaunch has the marker already on the pin, so nothing stopped the server, and the `!fallbackEngine` skip in
`prepareTcpOverlay` added none. Reproduced by hand with the real CrossOver 26.3 probe and the pinned Staging 11.20 client on
an APFS clone of a real bottle (rc 1 at 0/1/2/3.5 s after the probe, rc 0 at 5 s and 7 s, and rc 0 after the stock
`wineserver -k`).

The fix stops the stock wineserver whenever the probe ran on this launch and the launch is not on CrossOver
(`probeStartedStockServer` in `launchOverlay.ts`: every CrossOver launch, plus a built-in engine whose reason is not
`override` or `cx-missing`), the same call as `a947febd2`. New `launchOverlay.stockStop.test.ts` (13 cases), RED at HEAD
(6 failed) and GREEN with the fix; it also restores coverage of the CrossOver stop, whose `a947febd2` tests were deleted
with `games.test.ts` by 90.2-25 (`ec3deff1f`).

Live no-regression check passed 2026-12-06 on All Will Fall (2706020, override `pinned:wine-staging-11.20`): three same-boot
launches (`reason=override`, each matched and started, gone after 48 s, 40 s, 50 s), no probe, no stock stop, no
`launcher exited`, no `didn't start`. Caveat: the automatic-fallback (probe) path the fix targets is NOT live-verified, since
it needs CrossOver expired or broken, which cannot be arranged without damaging the setup. It rests on the hand experiment
(version mismatch 1809/965), the code reading and the RED/GREEN unit tests.

The Rust non-Steam twin (`prepare_left_server_warm`, a legendary/nile/GOG automatic-fallback relaunch) was left alone and is
filed as `2026-12-06-rust-non-steam-automatic-fallback-relaunch-meets-the-probes-crossover-wineserver.md`.

### 3. The failure is silent to the user: RESOLVED 2026-12-06

Quick `261206-cqj` (commits `ace985bfd` and `75819723a`). A bridge launch whose wine process exits on its own before the
process monitor ever matched a game process now shows `Game didn't start` / "<title> exited before it started. Check the
launch log (Settings > Logs).", through the launch deadline's `showEngineDialog` surface (OS notification plus an in-app
MESSAGE dialog, tag `exited-before-start`). The gate, `reportExitedBeforeStartIfDue` in `gameBridgeWineLaunch.ts`: the
monitor's stop reason is `launcher-exited-before-match`, the exit is the launch's own (its launch record was still
current), the launch deadline did not fire, the direct-launch needs-Steam notice was not pushed, and the wrapper's exit
code is not 0 (an undefined code, from a signal, counts as abnormal). It stays silent, each pinned by a test in
`bridgeExitedBeforeStart.test.ts` and `bottleProcessMonitor.test.ts`, on: the game ran and quit (`game-gone`), the monitor
giving up on ps (`ps-unavailable`), user Stop, a superseding launch, a wine spawn rejection, the launch deadline, a
launcher that exited 0, a launcher that handed off to a process inside the install root (recorded as a match), and a
launch without Steam that already has its own notice. Caveat: not live-checked. The Gothic and Grim Dawn causes are
fixed, so no current fast-exit repro exists and the evidence is unit and source level only. A launcher that hands off
outside the install root and exits non-zero would still show the notice.

Original report, kept for history:

When the game's client exits before any process matches, `bottleProcessMonitor` logs one info line, sends the terminal
`done`, and the Play button flips Launching -> Play with no message. The operator had no way to tell this from "nothing
happened" and found the cause only from the logs. A notification such as "<game> exited before it started; see the
log" would have made this a one-minute report. Before adding it, check which legitimate paths also take this branch
(a launcher that hands off and exits) so it does not fire on a healthy launch. Code-ready on its own, any platform.
