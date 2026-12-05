---
created: 2026-12-06T10:50:00.000Z
title: "A missing before-launch script blocks the launch with only a vague error"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
severity: medium
platform: any
ready: code
found_by: "debug session gamelib-window-stays-in-front live check, 2026-12-06: Caravan SandWitch (nile) would not launch"
---

## Problem

Caravan SandWitch's game config (`GamesConfig/<appName>.json`) still carried `beforeLaunchScriptPath` and
`afterLaunchScriptPath` pointing at an earlier Claude session's scratchpad (`/private/tmp/claude-501/.../uat-before.sh`),
which had since been cleaned up. Every Play failed: `funnel/run.rs:672` returns `launch:script:before-failed` when the
before script cannot be started, and the user sees only "launch failed". The real cause,
`spawn ...uat-before.sh: No such file or directory (os error 2)`, is only in the per-game `launch.log`.

Three launches failed in a row before the cause was found by reading the logs.

## Idea

Distinguish "the script file does not exist" from "the script ran and failed". For a missing file, either tell the user
plainly (name the setting and the path, point at the game's settings) or skip the script with a warning in the launch
log; decide which. A script that exists but exits non-zero keeps blocking, as today. Keep the engine-release /
`end_before_launch` path from quick 261128-dt8 intact. Optionally also flag a missing script path in the game settings
dialog.
