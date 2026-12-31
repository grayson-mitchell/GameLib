---
created: 2026-12-22T00:00:00Z
title: Verify is refused by Steam for a native Steam game that GameLib installed (WazHack)
area: steam
severity: minor
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs
  - src-tauri/crates/gamelib-app/src/repair.rs
---

## Problem

Phase 98.5 live gate, item 32, launch 9: Verify on WazHack (264160, installed by GameLib, manifest StateFlags 4, Mac Steam running)
logged `Steam InstallApp helper for 264160: StartValidatingApp refused` and `Steam refused to verify WazHack`; the operator saw
"error repairing". Verify on Civilization V worked. The route is the ported helper `requestSteamValidateApp`
(`gamelib-steaminstall/src/helper.rs`), the same helper as before the cutover. Why Steam refused is not known.

## Cause

Not the manifest. Steam had not loaded the install, so it refused to validate a game it did not have:

- 2026-12-22 06:39:43: Steam's content_log says `AppID 264160 state changed : Uninstalled`.
- 08:36:30: GameLib installed it again and logged `recorded pending Steam adoption for 264160 (Steam pid 8345)`.
- 09:01:16: launch 9 booted with `1 pending adoptions watched`. The refusal came at 11:05:27.
- Steam next loaded its install folders on 2026-12-23 at 10:02:38.

Spike 091 had the same call accepted for WazHack twice while Steam had it installed. Play and Uninstall read the pending
record; Verify did not.

## Fixed 2026-12-30 (quick 261230-t3f)

Verify reads the pending record first. While the running Steam has not loaded the install, it does not ask Steam and says
"Steam hasn't picked up this game yet. Choose Restart Steam now on the game's page, then verify again.", or to sign in when
Steam is signed out. Verify never restarts Steam by itself.

## Live check: passed 2026-12-30 (operator, macOS)

The steps, with a build that has the fix, Mac Steam open and signed in, and "steamExperimentalInstallApp" off (with it on, Steam may take
the install at once and nothing is pending):

1. Uninstall WazHack, install it from GameLib. The game page shows "Restart Steam now"; without it the check proves nothing.
2. Verify: the new message appears, not "Error Repairing".
3. Press Restart Steam now, wait for Steam, Verify again: it finishes.

The operator reported a pass. Closed.

Source: the `test: 32` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
