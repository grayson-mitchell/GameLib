---
created: 2026-12-25
title: Verify (Verify and Repair) ends without any message, even when it found and repaired a damaged file
area: ui
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-legendary/src/game/repair.rs
resolved: '2026-12-27, quick 261227-hqh: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

99-20 Sitting W, item 46, Trash Goblin (Epic) on 0.16.0. Verify ran `legendary repair` 11:14 to 11:19. It found
`File does not match hash: "TrashGoblin_Data/resources.assets.resS"`, downloaded it again and ended `Finished repairing`. On the
page the button pulsed for about 4.5 minutes and stopped. No message said that it was done, nor that a file was repaired. The
catalogue already has "Repaired damaged files" (`gamelib.json`).

## Fix

Show the outcome when Verify ends: all files fine, N repaired, or failed. Check whether the same holds for GOG.

## Also seen

The damaged file was in a fresh install that had ended `Finished installing` with no error. C: was full (0 bytes) for a few
minutes while that install was writing, which is the likely cause. Worth checking whether a full disk during a legendary
install can end as success.
