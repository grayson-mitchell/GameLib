---
created: 2026-12-11T09:30:00.000Z
title: "Cancelling an Epic install with delete leaves legendary's tmp/<appName>.resume until a later cleanup"
area: legendary
files:
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (cancel and delete of an in-flight install)
severity: minor
platform: any
ready: code
---

## Problem

Seen in the 91.2-26 live gate (signed v0.15.5, 2026-12-11). After N4's install (The Outer Worlds: Spacer's Choice Edition,
`cb3bf7ba89574a66ae3b795e039d4dbc`) was cancelled with its files deleted at 20:48:40, the install folder was gone but
`legendaryConfig/legendary/tmp/cb3bf7ba89574a66ae3b795e039d4dbc.resume` was left behind. It was gone by session end (21:09,
after a later `legendary cleanup`). A later install of the same title in between would have tried to resume against deleted
files.

## Fix

When a cancel deletes the files, delete the title's resume file in the same step.
