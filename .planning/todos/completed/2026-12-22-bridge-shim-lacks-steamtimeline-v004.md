---
created: 2026-12-22T00:00:00Z
title: The Steam bridge shim has no SteamTimeline v004, so All Will Fall throws at SteamClient.Init
area: steambridge
severity: major
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
---

## Problem

Phase 98.5 live gate, item 7, launch 3, All Will Fall (2706020): `gamelib.log` shows the bridge HELLO and `GINIT ok=1`, but the
game's `Player.log` throws `EntryPointNotFoundException: SteamAPI_SteamTimeline_v004` inside `SteamClient.Init`. The shim carries
only SteamTimeline V001, so the export the game asks for does not exist. The operator saw the game run and stop. Confidence is
high that the export is missing and low that it is the whole reason the game stopped.

## Fix direction

Add an `isteamtimeline004` manifest to the shim tables (the v004 interface version the game's Steamworks wrapper binds), rebuild
the shim, and re-run the game under the bridge. Check the game's `Player.log` for the next missing entry point before calling it
fixed. This is the same class of gap as the x86 shim coverage backlog item (ROADMAP Phase 999.2).

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-GATE-FINDINGS.md` and the `test: 7` gap
entries in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).

## Code landed (2026-12-23, quick 261223-vkt); live check owed

The x64 shim serves `STEAMTIMELINE_INTERFACE_V004` and exports `SteamAPI_SteamTimeline_v004`. It was the only client interface
accessor missing out of the 1024 Steam names in the game's `Facepunch.Steamworks.Win64.dll`. Close this when All Will Fall (2706020),
launched from GameLib after `pnpm tauri:dev` is restarted, gives all three: a bridge HELLO in `gamelib.log`; a `Player.log` with no
`EntryPointNotFoundException` and no `SteamClient.Init` exception; and a game that runs past where it stopped on 2026-12-22.

## Resolution (2026-12-24): live check passed

All Will Fall was launched from GameLib at 05:38 on 2026-12-24 with the new shim (748544 bytes) in its bottle.

- `gamelib.log`: `HELLO shim attached appid=2706020`, then `GINIT ret=0 ok=1 session=1`, then real `SteamFriends017`, `SteamUser023`
  and `STEAMUSERSTATS_INTERFACE_VERSION013` calls.
- `Player.log`: no exception of any kind, and it prints the Steam account name, so `SteamClient.Init` completed.
- The game reached its main menu scenario, ran for 169 s and shut down normally.

Seen in the same run and not part of this todo: the game's Workshop queries hit `STEAMUGC_INTERFACE_VERSION020` stubs, so it logs
"We have fetched 0 items".
