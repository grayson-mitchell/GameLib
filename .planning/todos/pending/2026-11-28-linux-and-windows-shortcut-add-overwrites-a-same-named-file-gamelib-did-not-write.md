---
created: 2026-11-28T00:00:00.000Z
title: 'Linux and Windows shortcut add overwrites a same-named file GameLib did not write'
area: shortcuts
severity: medium
platform: any
ready: code
found_by: 'Quick 261128-t0m, which made the macOS add refuse an unproven same-named bundle; the Linux and Windows writers were out of scope.'
files:
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
  - src-tauri/crates/gamelib-shortcuts/src/windows/lnk.rs
  - src-tauri/crates/gamelib-shortcuts/src/add.rs
---

## Problem

`write_desktop_file` opens with `create(true).truncate(true)`, so it overwrites a foreign same-named `.desktop` file and
writes through a symlink at that path. The Windows `.lnk` writer saves over an existing `.lnk` through PowerShell. A
same-named shortcut another launcher made is replaced without any proof that GameLib wrote it.

## What fixing it would change

Refuse an existing item that `is_gamelib_desktop_file` or `is_gamelib_lnk` (both in `proof.rs`) cannot prove, as macOS
now does after quick 261128-t0m, and report it in `AddOutcome.refused`. The change is a delta against the TypeScript
and needs a recorded delta.
