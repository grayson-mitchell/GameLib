---
created: 2026-12-08T04:20:47.000Z
title: "The app's Rust legendary context never loads the library, so install and update progress finds no game info"
area: legendary
files:
  - src-tauri/src/legendary_dispatch.rs (install)
  - src-tauri/crates/gamelib-legendary/src/library.rs (init)
  - src-tauri/crates/gamelib-legendary/src/game/mod.rs (game_view)
severity: medium
platform: any
ready: code
---

## Problem

`legendary_dispatch::install()` builds the one `LegendaryCtx` and stores it, and no production code in
`src-tauri/src` runs `library::init` or the `legendary_library_init` op (`legendary_refresh`, which also reloads
it, has no app channel). So `all_games` stays empty for the app's lifetime.

Evidence: the same empty library in the CLI, seen live on Windows on 2026-12-08 (Phase 91 UAT test 5), showed
`Requested game <app> was not found in library` on every `legendary_install` progress tick with an empty
progress title. Quick task 261208-ntb fixed it for the CLI only.

Unverified: whether any app path beyond the progress log (update, uninstall, anything that reads `game_view`'s
`is_installed` or `install_path`) misbehaves because of it.

## Suggested fix

Run the library load on the installed context in `install()`. It is disk-only and bounded (a folder listing and
two small JSON files), so it fits the Rust boot-bound rule. Add a shell test that a seeded profile's title is
found after `install()`.

## Related

`2026-12-02-legendary-eos-overlay-has-no-game-info-so-every-progress-line-logs-an-error.md`: different cause (the
overlay is not a library title).
