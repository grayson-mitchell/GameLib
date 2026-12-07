---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch: a claim that lands after the decide wait still sends launching"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the win32 claim decision)
severity: minor
platform: any
ready: code
---

## Problem

By the time the late claim lands, `launchingDecided` has resolved and the launch IPC has returned, so the `launching` frame arrives after Play answered. The Rust keeps it (D-18).

Source: 90.2-02 quirk 8; case `watch--win32-claim-lands-after-decide-wait`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Drop a `launching` decided after the wait has answered, or make the renderer tolerate it explicitly; re-record the case.
