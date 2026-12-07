---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct launch sends done with no playing when the spawn never started"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (the launch)
severity: minor
platform: any
ready: code
---

## Problem

A spawn that never started still sends `done`, with no `playing` before it, then the `direct-launch-failed` notice. The Rust keeps it (D-18).

Source: 90.2-03 quirk 10; case `dl--launch-spawn-error-failed-notice`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Send no status frame for a spawn that never started (only the notice), and re-record the case.
