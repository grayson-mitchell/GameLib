---
created: 2026-11-29T00:00:00.000Z
title: 'Stem-less shortcut files (.desktop, .lnk, .app) written before quick 261129-cn1 are no longer seen or removed'
area: shortcuts
files:
  - src-tauri/crates/gamelib-shortcuts/src/paths.rs
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/crates/gamelib-shortcuts/src/exists.rs
severity: minor
platform: any
ready: code
---

## Problem

Before quick 261129-cn1, a game whose title sanitizes to nothing (`CON`, `NUL.txt`, `...`, only removed characters)
had its shortcuts written as `<Desktop>/.desktop`, `<home>/.local/share/applications/.desktop`, `<Desktop>\.lnk`,
`<AppData>\Microsoft\Windows\Start Menu\Programs\.lnk` or `<home>/Desktop/.app` and `<home>/Applications/.app`. Those
games now name their files by the app name, so a stem-less file the old code left on disk is no longer looked up:
`shortcuts_exist` does not count it and `shortcuts_remove` does not delete it. It stays as a stale entry that Remove does
not clear. This was accepted in the fix (it is safer than guessing an owner: one such file may be the shared shortcut of
two games), and it only affects a user who had such a game and added its shortcut before the fix.

## Direction

Let remove also consider the legacy stem-less path, but only when `proof` attributes its content to this game's app name
(the `.desktop` `Exec=` line, the bundle's `run.sh` URL, the `.lnk`'s UTF-16LE launch URL), because a stem-less file may
hold another game's shortcut and deleting it would be the original defect. Do not make `shortcuts_exist` count it. A
file the proof cannot attribute to this game stays where it is.
