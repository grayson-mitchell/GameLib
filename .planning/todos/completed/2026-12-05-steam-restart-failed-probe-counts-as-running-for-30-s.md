---
created: 2026-12-05T12:00:00.000Z
title: "Steam Restart now treats a failing process probe as Steam still running for the whole 30 s wait"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the quit wait)
severity: minor
platform: any
ready: code
---

## Problem

The restart sends `steam-starting`, makes 60 failing probes and answers `quit-timeout` at 30 000 ms: a probe that cannot run is read as Steam still up. The Rust keeps it (D-18).

Source: 90.2-04 quirk 2; case `adoption--restart-steam-never-quits-probe-fails`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Fail fast with a distinct refusal after a few consecutive probe failures; re-record the case.

## Resolution 2026-12-21: fixed in 90.5-05

The quit wait now counts every failed probe, whether the helper could not run or ran and failed, toward `RESTART_PROBE_FAILURE_LIMIT` (3). The wait ends with the existing `ProbeFailed` answer (the renderer's `adopt-restart-quit-timeout` notice; no new kind or copy). `adoption--restart-steam-never-quits-probe-fails` re-recorded (D-04): the quit wait ends after 3 probes, not 60; `restart_probe.rs` rewritten to the new rule.
