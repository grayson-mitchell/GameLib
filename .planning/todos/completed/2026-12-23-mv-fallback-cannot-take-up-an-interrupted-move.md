---
created: 2026-12-23T00:00:00.000Z
title: "The `mv -f` fallback cannot take up an interrupted move and records the wrong folder"
area: library
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
severity: minor
platform: any
ready: code
---

## Problem

98.2 review follow-up (from `deferred-items.md`; see also the note at 98.2-REVIEW.md line 105). Running an interrupted
move again goes on into what it left, except on the `mv -f` fallback. That fallback moves the source inside an existing
destination folder (`<dst>/<name>`) but records `<dst>` as the install path, so a repeat after an interruption does not
resume and the recorded path can be wrong.

## Solution

Make the fallback resume like the rsync and robocopy paths, and record the folder the files actually landed in. Add a
test that interrupts a fallback move and repeats it. Check which platforms reach the fallback first (it may only be
reached where rsync is absent).
