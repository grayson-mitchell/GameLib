---
created: 2026-12-13T00:00:00.000Z
title: "Bottled Play hides the GameLib window when the tile turns to 'Waiting for Steam'"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/bottled/raise.rs
  - src-tauri/crates/gamelib-steambridge/src/bottled/launch.rs
severity: minor
platform: macos
ready: live-gate
---

## Problem

Seen by the operator on 2026-12-13 during 96.4-17 Task 3 (the live check of the bottled
leftover-wineserver fix), Play on XCOM: Enemy Unknown (200510) through the `GameLibSteam` bottle:

> clicked play, stayed on 'launching' for a few seconds, then gamelib window disappeared behind
> windows (it does this when changing to 'waiting for steam' that is a bug to resolve. the waiting
> for steam lasts for 5+ seconds then game launches.

The operator says it happens every time the tile moves to "Waiting for Steam", not just this run.
GameLib drops behind other windows 5+ seconds before anything from the game is on screen, so
during that time neither GameLib nor the game is in front.

## Lead

The bottled raise step can hide the app (`ScriptRaiser::hide_app` in `bottled/raise.rs`; the
golden case `raise-misses-and-hides`). The hide seems to fire when the raise step starts or misses,
not once a game or Steam window can be raised. Check when `hide_app` is called against the
"Waiting for Steam" frame. The expected behavior is that GameLib stays in front (or the Steam
window is raised) until the game's window can be raised.

## Done when

A bottled Play keeps GameLib visible through "Waiting for Steam" until a game or Steam window is
raised in front. Checked live on this Mac.

## Update 2026-12-29 (quick 261229-v7o, 3fb4acaf25)

Fixed in code; only the live check is left. The hide was the raise loop's ~18 s give-up, next to the 20 s start of
"Waiting for Steam". The loop no longer hides GameLib. Restart `pnpm tauri:dev`, exit bottled Steam, press Play on XCOM
(200510): GameLib stays visible through "Waiting for Steam", then the game comes to the front.

## Closed 2026-12-30: live check passed

The operator played XCOM (200510) through bottled Steam and answered "pass". The log of that run: launcher started
06:47:03, `[bottle-waiting] cause=self-update` 06:47:23, game started 06:47:25, `raised (XCOMLauncher.exe)` 06:47:27, and no
app hide. The late raise of a Steam window was not exercised: the game started first.
