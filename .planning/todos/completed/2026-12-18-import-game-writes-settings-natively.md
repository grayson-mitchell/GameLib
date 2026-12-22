---
created: 2026-12-18
title: The native importGame (98.2) writes its own settings, and the sidecar settings_write_config wire goes with it
area: settings
severity: medium
platform: any
ready: code
files:
  - src/backend/sidecar/installFlowRegistration.ts
  - src-tauri/src/settings_native.rs
  - src-tauri/src/rust_dispatch.rs
---

## Problem

Phase 98.1 made every settings write Rust's. One TypeScript caller is left that still asks for one over the
sidecar wire: `importGame` in `installFlowRegistration.ts` sends `RUST_SETTINGS_WRITE_CONFIG`
(`settings_write_config`, answered by `settings_native::apply_write_config`) with the engine or Wine keys the
import chose. `importGame` is still sidecar-served until 98.2.

## What 98.2 must do when it ports importGame

- Write the engine or Wine keys through `settings_write::write_game_config`, in process. Send only the keys the
  import sets (D-981-01: the writer merges them into what the game has stored, so inherited global values are
  never copied into `GamesConfig/<app>.json`). The engine settings for an `engineOverride` are computed by
  `importEngineSettings` today (Phase 61 D-17), from the runner and app name, never from the renderer.
- Keep the failure arm: a settings write that does not happen is logged and answered as an error, and the game
  stays imported.
- Retire `RUST_SETTINGS_WRITE_CONFIG` (constant, zod tuple, dispatch arm, generated variant) and
  `settings_native::apply_write_config` once that TypeScript caller is gone. The rustInvoke orphan census fails
  until the wire is either retired or listed with an owner.

## Also for 98.2

- The native `launch` must await `settings_native::settings_barrier` before it reads any setting. That half has
  its own todo, `2026-12-18-native-launch-waits-on-the-settings-slice.md`.
- Assumption A4 of the 98.1 research stays an assumption until 98.2 to 98.4 delete the TypeScript settings
  readers: the sidecar mirror applies a Rust `changed` event before the next TypeScript read that depends on
  it. If it does not, the cost is one stale read in the interim. 98.1 did not prove it in the running app.

## Resolution (98.2-12 and 98.2-13)

The import writes its keys through `write_game_config` in process and keeps the failure arm (98.2-12). The
`settings_write_config` wire and `apply_write_config` are retired (98.2-13). The launch barrier has its own todo.

Closed by 98.2-12, commit `88b92bdf45` (the import writes through `write_game_config`), and 98.2-13, commit
`864074f422` (the wires are retired).
