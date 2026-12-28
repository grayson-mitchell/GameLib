---
created: 2026-12-25
title: A GOG game's Windows shortcut takes its icon from the exe even when the exe has none and goggame-<id>.ico is there
area: shortcuts
severity: minor
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-shortcuts/src/icons.rs
  - src-tauri/src/shortcuts_native.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3i. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

99-20 Sitting W, item 36. Balrum's desktop and Start menu shortcuts show the generic program icon. Their IconLocation is
`…\Balrum\Balrum.exe,0`; `Balrum.exe` holds no icon (ExtractIconEx count 0), while the folder has `goggame-1769415595.ico`.
Bloody Hell, whose exe has an icon, shows its own.

`icons.rs` documents the order "a GOG game: `<install>/goggame-<id>.ico` first", so the Windows shortcut path does not go through
it, or overrides it with the executable.

## Fix

Use `gog_local_icon` on Windows too (or fall back to it when the exe has no icon resource). Test: a GOG install with an iconless
exe and a `goggame-<id>.ico` gets the .ico as IconLocation.
