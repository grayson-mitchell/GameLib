---
created: 2026-12-30
title: "A launch script path pasted with a leading space is saved as is, and an after script that cannot start tells the user nothing"
area: settings
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Settings/components/AfterLaunchScriptPath.tsx
  - src/frontend/screens/Settings/components/BeforeLaunchScriptPath.tsx
  - src-tauri/crates/gamelib-launch/src/runner/script.rs
  - src-tauri/crates/gamelib-launch/src/funnel/steam_scripts.rs
---

## Problem

Seen in the live check of quick 261230-tdo, 2026-12-30. The After exit script of All Will Fall (2706020) was saved with a space before
the `/`. The path is then not absolute, so the missing-file check in `run_script_for_game` is skipped and the spawn fails with "No such
file or directory". `gamelib.log` says only `the after script could not run`; the reason is in the game's `launch.log`. The app showed
nothing. An owed after script is claimed before it runs, so that run is lost.

## Fix direction

Trim the path when it is saved. Tell the user when an after script cannot start, as a missing before script already does.
