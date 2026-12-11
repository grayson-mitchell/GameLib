---
created: 2026-12-11T09:30:00.000Z
title: "One game page runs `legendary info` for the same title two to four times at once"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/library.rs:1180 (the extra-info path that runs `legendary info`)
severity: minor
platform: any
ready: code
---

## Problem

Seen in the 91.2-26 live gate on the signed v0.15.5 build (2026-12-11). `Getting more details with 'legendary info'` and
`Running command: legendary info <app> --json --platform <p>` appear 2x for N4's page (`Rosemallow` at 20:45:13) and 3x to 4x for
SOMA (`Emu` at 20:48:58 to 20:49:00), all within a second. Each is a separate legendary process and network call.

## Fix

Coalesce concurrent extra-info requests for the same app name into one run (single-flight), and check which renderer callers
ask more than once per page open.
