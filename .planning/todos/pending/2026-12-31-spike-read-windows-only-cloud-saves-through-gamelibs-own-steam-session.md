---
created: 2026-12-31
title: "Spike: read a bridged game's Windows-only cloud saves through GameLib's own Steam session"
area: steambridge
severity: medium
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamcm
  - src-tauri/crates/gamelib-steambridge/src/auto_cloud/mod.rs
---

## Problem

Quick 261231-ia7 syncs a bridged game's Auto-Cloud saves through the Mac Steam client. That works only when one save rule has a place
on both Windows and the Mac. The Planet Crafter (1284190) has one rule per system, and Mac Steam's cache marks its three cloud files
`platformstosync2` = 1 (Windows only), so Mac Steam skips them. Of the 20 bridged games with a Windows rule on 2026-12-31, 12 name
only Windows or Linux folders, so they have the same gap (inferred from the rules, not tried).

## Question

Can GameLib's own signed-in CM session (gamelib-steamcm, on steam-vent) list and download these files without the Mac client?

## Spike

1. **Read only.** List The Planet Crafter's cloud files through Steam's cloud service, and download the three files to a scratch folder.
   Compare size and sha1 with the client's `remotecache.vdf`. No upload, no delete, and nothing written to the game or Steam's folders.
2. Check that the calls do not disturb a running Mac Steam (the session is opened on demand only).
3. Only if 1 passes, write down what an upload needs (batch, change number, conflicts, platform mark) and its risk. GameLib would then
   own the uploads, so a mistake could lose a save. Do not try one in this spike.

The compare, copy, backup and ask steps of `auto_cloud` can be reused.

## Other route, less likely

Make Mac Steam treat the app as its Windows version. The log line behind the idea ("from 'windows'") shows at an app's first ever sync,
so it may only be a default.

## Done when

A spike README says whether the files can be read this way, with evidence, and whether building on it is worth the upload risk.
