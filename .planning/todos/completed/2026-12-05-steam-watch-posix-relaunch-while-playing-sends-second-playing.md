---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch on posix sends a second playing frame on a relaunch while playing"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the relaunch reassert)
severity: minor
platform: any
ready: code
---

## Problem

A relaunch while the game is already playing re-sends `playing`. Harmless to the renderer today, but a duplicate frame. The Rust keeps it (D-18).

Source: 90.2-02 quirk 9; case `watch--posix-relaunch-while-playing-reasserts`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Suppress a `playing` that does not change the status, and re-record the case.

## Resolution 2026-12-08: closed in 90.4-04, no code

Kept: the second `playing` frame is load-bearing, not redundant. GamePage's play-click latch is released only by a `launching`, `playing`, `done` or `error` frame (`releasesPlayClickedForFrame` / `releasesPlayClicked` in `src/frontend/screens/Game/GamePage/playClickedLatch.ts`), and a relaunch while playing has no other frame to release it. Suppressing it could leave the Play button latched. One assumption stays unverified (research A1): that Play is pressable while the card shows playing. The golden `watch--posix-relaunch-while-playing-reasserts` stays as recorded.
