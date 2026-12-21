---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct launch keeps a relative PICS workingdir in the verdict but drops it at launch"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (the launch cwd)
severity: minor
platform: any
ready: code
---

## Problem

The TS resolved a relative `workingdir` against GameLib's own cwd (never inside the install), so the run's cwd fell back to the binary's folder. The Rust keeps the binary's folder (D-18).

Source: 90.2-03 quirk 9 (kept by 90.2-12); cases `dl--pics-macos-entry-args-split-and-workingdir`, `dl--launch-pics-args-and-workingdir`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Resolve a relative `workingdir` against the install folder, check containment, and use it; re-record both cases.

## Resolution 2026-12-21: fixed in 90.5-07

`run_folder` in `direct.rs` joins a relative PICS `workingdir` onto the install folder (backslashes read as `/`) and uses it when `macho::relative_inside` keeps it inside the install and it is an existing directory; an escaping or missing folder falls back to the binary's folder, and an absolute folder inside the install is used as before. Four unit tests pin it. `dl--launch-pics-args-and-workingdir` was re-recorded (cwd is now the `Contents` folder, with a delta line); `dl--pics-macos-entry-args-split-and-workingdir` is a verdict-only case and did not change.
