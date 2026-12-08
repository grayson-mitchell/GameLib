---
created: 2026-11-29T21:00:00.000Z
title: "The legendary download subcommand gets no app name in its argv"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:925-960 (the commandToArgsArray switch has no case 'download')
  - src/backend/storeManagers/legendary/commands/install.ts (InstallCommand allows subcommand 'download')
  - src-tauri/crates/gamelib-legendary/src/command.rs (LegendaryCommand::plain, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/argv--download-has-no-positional.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-06 argv golden (D-20, copied by 91-11). `InstallCommand` allows `subcommand: 'download'`, but the
builder's `switch` lists `install`, `update`, `info`, `sync-saves`, `uninstall`, `repair`, `move`, `eos-overlay`,
`import` and `launch`, so no app name is pushed (`['download', '-y']`). No call site uses `download`.

## Solution

Not part of the port. Remove `'download'` from the command type, or give it a `case` that pushes the app name.

## Resolution

Fixed in Rust by 91.1-13, commit dd945ef14. `LegendaryCommand::download(app)` pushes the app name like `install`. Delta `legendary-argv-download-subcommand-has-no-positional`. The TS is not fixed (it is deleted in 91.2), so the fix is live when 91.2 cuts the channel over.
