---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop counts an EPERM liveness probe as alive, then reports stopped when its SIGKILL fails"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-proc/src/kill_tree.rs (terminate_stamped_pids)
severity: medium
platform: any
ready: code
---

## Problem

A pid whose liveness probe answers EPERM waits out the whole grace as alive; its SIGKILL then fails with EPERM, yet the outcome is `stopped` with `killed: []` and `done` is sent. The Rust keeps the outcome (D-18); its stamped kill answers EPERM as `NotOurs`.

Source: 90.2-03 quirk 2; case `stop--posix-eperm-probe-counts-alive-then-kill-fails`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Report a pid the kill could not reach as `failed` (not `stopped`), and re-record the case.
