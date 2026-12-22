---
created: 2026-12-22T00:00:00Z
title: Verify is refused by Steam for a native Steam game that GameLib installed (WazHack)
area: steam
severity: minor
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steaminstall/src/helper.rs
---

## Problem

Phase 98.5 live gate, item 32, launch 9: Verify on WazHack (264160, installed by GameLib, manifest StateFlags 4, Mac Steam running)
logged `Steam InstallApp helper for 264160: StartValidatingApp refused` and `Steam refused to verify WazHack`; the operator saw
"error repairing". Verify on Civilization V worked. The route is the ported helper `requestSteamValidateApp`
(`gamelib-steaminstall/src/helper.rs`), the same helper as before the cutover. Why Steam refused is not known.

## Fix direction

Compare the manifest of a game Steam installed (Civilization V) with the one GameLib wrote for WazHack, looking for a field Steam
needs before it accepts a validate request (an owner, an `InstalledDepots` entry, a StateFlags value). Prove the difference with a
log line before changing what the installer writes.

Source: the `test: 32` gap entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
