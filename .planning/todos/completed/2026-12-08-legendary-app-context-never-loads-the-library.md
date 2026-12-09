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
status: "RESOLVED 2026-12-09, fixed by 91.1 and closed under 91.2 D-54: b7cf37cf4 (91.1-15) added boot() in src-tauri/src/legendary_dispatch.rs, which runs legendary_library::init_and_sweep_bounded at startup, and 184e8b723 (91.1-26) bounds the legendary_library_init op. The suggested shell test was not checked for; see ## Resolution."
resolves_phase: "91.1"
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

## Resolution

Closed 2026-12-09 as already fixed by 91.1 (91.2 D-54, operator). This todo was filed 2026-12-08 at 17:21 (+1300).
Commit `b7cf37cf4` (91.1-15, 22:12 the same day) added `boot()` in `src-tauri/src/legendary_dispatch.rs` (about lines
211-229): `install()` starts one bounded `legendary-boot-init` task, which arms the `installed.json` watcher and then
runs `legendary_library::init_and_sweep_bounded`, so the app's own `LegendaryCtx` loads the library at startup.
Commit `184e8b723` (91.1-26) runs the `legendary_library_init` op under the same bound (`LIBRARY_INIT_TIMEOUT`).

Not checked: the suggested fix's shell test (a seeded profile's title is found after `install()`) was not checked for,
so whether 91.1 added one is unknown.
