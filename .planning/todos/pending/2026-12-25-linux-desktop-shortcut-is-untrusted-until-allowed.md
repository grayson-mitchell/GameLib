---
created: 2026-12-25
title: A desktop shortcut made by GameLib on Linux is refused as untrusted until the user allows it by hand
area: shortcuts
severity: minor
platform: linux
ready: live-gate
files:
  - src-tauri/crates/gamelib-shortcuts/src/linux.rs
---

## Problem

99-20 Sitting L, item 80, on 0.16.0 (Pop!_OS, GNOME, X11, the `ding` desktop icons extension). The desktop shortcut of a sideloaded
game showed its picture, but the desktop refused to start it as untrusted until the user right-clicked and allowed launching. After
that it started the game. The file is executable (0775); it has no `metadata::trusted` attribute.

## Next

GNOME's desktop icons want the attribute as well: `gio set <file> metadata::trusted true`. Decide whether GameLib should set it for
the file it just wrote (a system program, so not with the AppImage's environment) or say in the notice how to allow it.
