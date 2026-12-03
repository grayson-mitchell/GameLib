---
created: 2026-12-04T11:30:00.000Z
title: "Steam update prompt reads the bridge ACF twice on every Play"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update.rs (update_prompt_plan, detect_updates)
severity: minor
platform: any
ready: code
---

## Problem

Every Play on a bridge game reads the same appmanifest twice. `update_prompt_plan` first reads it for its own bit-4
check (`steampoll_acf_read_update`, source `bridge`), then `detect_updates` reads it again for detection
(`steampoll_acf_read_update_from_dir`). The read is local and cheap, but it is two poll round trips where one would
do, and the two reads can disagree if Steam writes the manifest between them.

The TypeScript `gateBridgeLaunchOnUpdate` did the same (`update_detect--prompt-*`, recorded by the 90.1-07 oracle).
90.1-14 copied it as recorded (D-18).

## Fix

Let `detect_updates` take the fields the prompt already read for that app, so the pass skips the second read. Then
re-record the prompt cases.
