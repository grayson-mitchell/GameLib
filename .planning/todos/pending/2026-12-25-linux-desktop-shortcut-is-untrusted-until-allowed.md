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

## Fixed in code (2026-12-27)

The operator chose marking over a notice. After GameLib writes the Desktop copy, `linux::mark_trusted` runs
`gio set <file> metadata::trusted true` through the context's `SpecRunner` (a helper, 5 s limit, without the AppImage's environment).
Only a file GameLib has just written is marked, never one it refused to overwrite, and never the menu entry. A failure is logged
without a path, and the shortcut still counts as written. The `ding` extension reads this attribute and listens for its change
(read in its source).

Shortcuts made by an older GameLib stay untrusted until they are added again or allowed by hand.

A real build still has to prove it: add a desktop shortcut for a game that has none, then double-click it without "Allow Launching".
