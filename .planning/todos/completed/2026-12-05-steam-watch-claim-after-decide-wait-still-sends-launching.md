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

## Resolution 2026-12-21: fixed in 90.5-07

`decide_launching` in `watch.rs` now sends nothing once the clock is at or past `origin + decide_wait`, so a claim that lands after Play's wait has answered no longer sends a late `launching` frame. The golden `watch--win32-claim-lands-after-decide-wait` was re-recorded (second tick emits nothing, the cancel answers `shown: false`) with a delta line in `launch_watch/deltas.json`, and the unit test `a_claim_landing_after_the_decide_wait_sends_no_launching` pins both sides of the deadline.
