---
created: 2026-12-31
title: "Sync the Auto-Cloud saves of bridged games"
area: steambridge
severity: medium
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steambridge/src/auto_cloud/mod.rs
  - src-tauri/crates/gamelib-steambridge/src/helper/cloud_sync.rs
---

## Status

Done 2026-12-31 in quick 261231-ia7 (8a92d04951), live check passed on macOS with All Will Fall. Its summary holds the decisions, the
evidence and what was not tried, and corrects the game list below (The Planet Crafter cannot sync this way).

## Problem

Steam syncs some games by folder (Auto-Cloud). A bridged game keeps those saves in its bottle, where Steam does not look. Since quick
261231-f3g the game page says so; nothing copies the saves.

## Known

- The rules are in Steam's app info, `ufs.savefiles` (root, path, pattern, platforms) and `ufs.rootoverrides`. An anonymous read
  returned them.
- Of the 31 apps with a bridge folder on this Mac on 2026-12-31, 20 have a rule for Windows. By their rules:
  - `gameinstall` root, in Steam's own `steamapps/common/<game>`: Portal (400), Low Magic Age (576770), The Binding of Isaac
    (113200, only `serial.txt`), and one of Gothic 1 Remake's (1297900) two rules.
  - a Mac folder named by an override or a Mac rule: Vampire's Fall (1167950), The Planet Crafter (1284190), XCOM (200510), All Will
    Fall (2706020).
  - the other 12 name only Windows or Linux folders, so Mac Steam probably has nowhere to put them. Inferred from the rules, not
    tried. They would need another way to reach the cloud.

## To settle first

- Copy in before launch and out after exit, or link the folders. Not tried. Portal is the test case; back its saves up first.
- The first sync when both sides hold saves. GameLib does not settle conflicts by itself (user decision, 2026-12-30).
- `{64BitSteamID}` in a path, and games that use both kinds of cloud, as Portal does.

## Do not lose saves

- Do not delete a folder Steam has synced: its exit sync may read the missing files as a removal and delete them from the cloud.
- Spike 099 used `SynchronizeApp` flag 0 only. Flag 2 (`AutoCloud_Launch`) lets the exit sync look for removed files, so an empty
  folder could count as a removal.

Evidence: `.planning/spikes/099-steam-cloud-launch-download/README.md`. Earlier work:
`.planning/todos/completed/2026-12-31-bridged-games-do-not-sync-auto-cloud-saves.md`.

## Done when

A bridged Auto-Cloud game loads a save made on another machine, and a save made in it reaches that machine.
