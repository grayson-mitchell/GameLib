---
created: 2026-11-29T22:00:00.000Z
title: "loadFile throws instead of skipping a title whose metadata lacks metadata, categories or releaseInfo"
area: legendary
files:
  - src/backend/storeManagers/legendary/library.ts:562-746 (loadFile)
  - src-tauri/crates/gamelib-legendary/src/disk/metadata.rs (load_file answers Thrown, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--metadata-key-missing-throws.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--categories-missing-throws.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--release-info-missing-throws.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/library--loadfile--dlc-main-game-without-release-info-throws.json
severity: medium
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-19: `metadata::load_file` logs `Failed to parse metadata for <app>: unexpected-shape` and skips a title whose metadata has no `metadata` object, no `categories` list or no `releaseInfo` list (or a DLC whose base game has none), so `getGameInfo` answers nothing and `refresh` loads the titles after it. Named delta: `load-file-throws-on-metadata-missing-keys` in golden/library/deltas.json and golden/library_runner/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-08 library golden (D-20, copied by 91-12). Only an unparsable file is caught. A file that parses but
has no `metadata`, no `categories` or no `releaseInfo` (or a DLC whose base game has no `releaseInfo`) makes `loadFile`
throw: out of `getGameInfo` it reaches the caller, and inside `refresh` it aborts the whole `loadAll` loop, so every
title after it is missing from the library until the file is repaired. Rust answers `legendary_game_info:failed`.

## Solution

Not part of the port. Treat a missing key like an unparsable file: log it and skip that title.
