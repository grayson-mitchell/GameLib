---
created: 2026-12-05T12:00:00.000Z
title: "Steam install tail unwatches and pushes adoption status when there is no record to clear"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (adoption_tail)
severity: minor
platform: any
ready: code
---

## Problem

InstallApp ok, an already-adopted reading and no Steam pid each send `steampoll_adoption_unwatch` and a status push even with no record. Redundant poll calls and frames. The Rust keeps them (D-18).

Source: 90.2-04 quirk 6; cases `adoption--install-tail-installapp-ok-no-record`, `-already-adopted-no-record`, `-no-steam-pid-clears`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Skip the unwatch and the push when no record exists; re-record the three cases.
